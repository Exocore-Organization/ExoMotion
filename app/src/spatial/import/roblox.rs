//! Static Roblox geometry. CFrame is already in world space, including within
//! nested Models. Never execute scripts, dereference Content URLs or use asset
//! names as paths. Only meshes explicitly picked alongside the scene are read.
use super::{extension, read, Model, Point, MAX_BYTES, MAX_TRIANGLES};
use crate::spatial::{studio::MAX_PARTS, Part};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
mod binary;
mod geometry;
#[cfg(test)]
mod tests;
mod xml;

const INVALID: &str = "Invalid or truncated Roblox file";
const LIMIT: &str = "Roblox scene too large. Save a smaller selection as a model.";
const MAX_ITEMS: usize = 16_384;
const MESH: u32 = 100;
const EMPTY: u32 = 101;
type Result<T> = std::result::Result<T, String>;
type Matrix = [Point; 3];
const IDENTITY: Matrix = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

struct Item {
    class: String,
    name: String,
    parent: Option<usize>,
    size: Point,
    pos: Point,
    rotation: Matrix,
    rgb: Option<[u8; 3]>,
    brick: Option<[u8; 3]>,
    shape: u32,
    mesh_type: u32,
    mesh_scale: Point,
    mesh_offset: Point,
    vertical: bool,
    transparency: f32,
}
impl Item {
    fn new(class: &str) -> Result<Self> {
        if class.len() > 128 {
            return Err(INVALID.into());
        }
        let shape = match class {
            "Part" | "SpawnLocation" | "Seat" | "VehicleSeat" | "TrussPart" | "PartInstance"
            | "SkateboardPlatform" => 1,
            "WedgePart" => 3,
            "CornerWedgePart" => 4,
            "MeshPart" | "UnionOperation" | "PartOperation" | "IntersectOperation" => MESH,
            _ => EMPTY,
        };
        Ok(Self {
            class: class.into(),
            name: class.into(),
            parent: None,
            size: [4., 1., 2.],
            pos: [0.; 3],
            rotation: IDENTITY,
            rgb: None,
            brick: None,
            shape,
            mesh_type: 0,
            mesh_scale: [1.; 3],
            mesh_offset: [0.; 3],
            vertical: false,
            transparency: 0.,
        })
    }
    fn set_brick(&mut self, v: u32) {
        self.brick = u16::try_from(v)
            .ok()
            .and_then(rbx_types::BrickColor::from_number)
            .map(|b| {
                let c = b.to_color3uint8();
                [c.r, c.g, c.b]
            });
    }
    fn set_name(&mut self, s: &str) {
        self.name = s.chars().filter(|c| !c.is_control()).take(80).collect();
    }
    fn modifier(&self) -> bool {
        matches!(
            self.class.as_str(),
            "SpecialMesh" | "CylinderMesh" | "BlockMesh" | "FileMesh"
        )
    }
    fn point(&self, mut unit: Point) -> Point {
        if self.vertical {
            unit.swap(0, 1);
        }
        let local: Point = std::array::from_fn(|i| {
            unit[i] * self.size[i] * self.mesh_scale[i] + self.mesh_offset[i]
        });
        let [x, y, z]: Point = std::array::from_fn(|i| {
            self.pos[i] + (0..3).map(|j| self.rotation[i][j] * local[j]).sum::<f32>()
        });
        [x, -y, z]
    }
}
fn color(c: Point) -> [u8; 3] {
    c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
}

pub(super) fn load(bytes: &[u8], path: &Path, files: &[PathBuf]) -> Result<Model> {
    let items = if bytes.starts_with(b"<roblox!") {
        binary::decode(bytes)?
    } else {
        xml::decode(bytes)?
    };
    let mut meshes = HashMap::new();
    let mut remaining = MAX_BYTES - bytes.len();
    let mut spare = MAX_TRIANGLES;
    for file in files.iter().filter(|p| p.as_path() != path) {
        let name = file.file_stem().and_then(|n| n.to_str()).ok_or(INVALID)?;
        let data = read(file, remaining)?;
        remaining -= data.len();
        let mut mesh = Model::default();
        match extension(file).as_str() {
            "obj" => mesh.ufbx(&data, true, &[])?,
            "glb" => mesh.gltf(&data, None, &[])?,
            _ => return Err("For MeshParts select only matching OBJ or GLB files".into()),
        }
        spare = spare.checked_sub(mesh.faces.len()).ok_or(LIMIT)?;
        if meshes.insert(name, geometry::unit_mesh(mesh)?).is_some() {
            return Err("Duplicate Roblox mesh name".into());
        }
    }
    assemble(items, &meshes)
}

fn assemble(mut items: Vec<Item>, meshes: &HashMap<&str, Vec<[Point; 3]>>) -> Result<Model> {
    let workspace = items.iter().position(|p| p.class == "Workspace");
    // SpecialMesh uses a different enum and cylinder axis from PartType.
    for i in 0..items.len() {
        let Some(j) = items[i].parent else { continue };
        if items[j].shape == EMPTY || !items[i].modifier() {
            continue;
        }
        let shape = match items[i].class.as_str() {
            "BlockMesh" => 1,
            "CylinderMesh" => 2,
            "SpecialMesh" => match items[i].mesh_type {
                2 => 3,
                3 => 0,
                4 => 2,
                6 => 1,
                11 => 4,
                _ => MESH,
            },
            _ => MESH,
        };
        items[j].vertical = shape == 2;
        items[j].shape = shape;
        items[j].mesh_scale = items[i].mesh_scale;
        items[j].mesh_offset = items[i].mesh_offset;
    }
    let mut model = Model::default();
    let mut skipped = 0;
    let mut partial = false;
    let mut visible = vec![];
    for (idx, item) in items.iter().enumerate() {
        if item.shape == EMPTY || item.transparency >= 1. {
            continue;
        }
        let mut ancestor = Some(idx);
        let mut group = None;
        let mut inside = workspace.is_none();
        for _ in 0..128 {
            let Some(j) = ancestor else { break };
            if Some(j) == workspace {
                inside = true;
            }
            if items[j].class == "Model" && group.is_none() {
                group = Some(j);
            }
            ancestor = items[j].parent;
        }
        if ancestor.is_some() {
            return Err("Invalid or deeply nested Roblox hierarchy".into());
        }
        if !inside {
            continue;
        }
        if item.shape > 4 && !(item.shape == MESH && meshes.contains_key(item.name.as_str())) {
            skipped += 1;
            continue;
        }
        if !item.size.iter().all(|v| v.is_finite() && *v > 0.) || !item.transparency.is_finite() {
            return Err("Invalid size or transparency in Roblox part".into());
        }
        partial |= item.transparency > 0.;
        visible.push((group, idx));
    }
    if visible.is_empty() {
        let msg = if skipped > 0 {
            "No local geometry. Select matching MeshPartName.obj or .glb files with the Roblox file."
        } else {
            "No visible supported parts in this Roblox scene"
        };
        return Err(msg.into());
    }
    let grouped = visible.len() > MAX_PARTS;
    if grouped {
        visible.sort_unstable();
    }
    let mut last = None;
    for (group, id) in visible {
        let item = &items[id];
        if !grouped || model.parts.is_empty() || group != last {
            if model.parts.len() >= MAX_PARTS {
                return Err(LIMIT.into());
            }
            let name = if grouped {
                group.map_or("Workspace", |j| items[j].name.as_str())
            } else {
                &item.name
            };
            model.parts.push(Part::new(model.faces.len(), name));
            last = group;
        }
        let rgb = item.rgb.or(item.brick).unwrap_or([163, 162, 165]);
        let mut add = |tri: [Point; 3]| {
            if model.faces.len() >= MAX_TRIANGLES {
                return Err(LIMIT.to_owned());
            }
            model.faces.push((tri.map(|p| item.point(p)), rgb));
            Ok(())
        };
        if item.shape == MESH {
            for &t in &meshes[item.name.as_str()] {
                add(t)?;
            }
        } else {
            geometry::primitive(item.shape, add)?;
        }
    }
    let mut notes = vec!["Roblox · Static parts".to_owned()];
    if grouped {
        notes.push("Grouped by model".into());
    }
    if skipped > 0 {
        notes.push(format!("{skipped} unsupported or missing meshes skipped"));
    }
    if partial {
        notes.push("Glass shown opaque".into());
    }
    if items.iter().any(|p| p.class == "Terrain") {
        notes.push("Terrain excluded".into());
    }
    model.import_note = notes.join(" · ");
    Ok(model)
}
