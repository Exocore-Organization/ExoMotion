//! Static Roblox geometry. CFrame is already in world space, including within
//! nested Models. Never execute scripts, dereference Content URLs or use asset
//! names as paths. Only meshes explicitly picked alongside the scene are read.
use super::{extension, read, Model, Point, MAX_BYTES};
use crate::spatial::MAX_TRIANGLES;
use crate::spatial::{studio::MAX_PARTS, Part};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
mod binary;
mod geometry;
mod terrain;
#[cfg(test)]
mod tests;
mod xml;

const INVALID: &str = "Invalid or truncated Roblox file";
const LIMIT: &str = "Roblox geometry exceeds the available import budget.";
const MAX_ITEMS: usize = 262_144;
const HEAD: u32 = 5;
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
    terrain: Option<Box<terrain::Surface>>,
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
            terrain: None,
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

pub(super) fn supported(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "rbxl" | "rbxlx" | "rbxm" | "rbxmx" | "rblx"
    )
}

fn read_items(input: impl std::io::Read) -> Result<Vec<Item>> {
    use std::io::{BufRead, BufReader, Read};
    let mut reader = BufReader::new(input);
    if reader
        .fill_buf()
        .map_err(|_| INVALID)?
        .starts_with(b"<roblox!")
    {
        binary::stream(reader)
    } else {
        let mut bytes = Vec::new();
        reader
            .take((64 << 20) + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| INVALID)?;
        if bytes.len() > 64 << 20 {
            return Err("Roblox XML exceeds 64 MiB. Save as binary RBXL or RBXM.".into());
        }
        xml::decode(&bytes)
    }
}

pub(super) fn load(path: &Path, files: &[PathBuf]) -> Result<Model> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(INVALID.into());
    }
    let input = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let items = if extension(path) == "zip" {
        // Decode exactly one model directly. Never unpack filenames to disk.
        let mut archive = zip::ZipArchive::new(input).map_err(|e| e.to_string())?;
        let mut index = None;
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i).map_err(|e| e.to_string())?;
            if entry.enclosed_name().is_some_and(supported)
                && !entry.is_dir()
                && index.replace(i).is_some()
            {
                return Err("Choose a ZIP containing only one Roblox world or model".into());
            }
        }
        let entry = archive
            .by_index(index.ok_or("No Roblox place or model in ZIP")?)
            .map_err(|e| e.to_string())?;
        read_items(entry)?
    } else {
        read_items(input)?
    };
    let mut meshes = HashMap::new();
    let mut remaining = MAX_BYTES;
    let mut spare = MAX_TRIANGLES;
    for file in files.iter().filter(|p| p.as_path() != path) {
        let name = file.file_stem().and_then(|n| n.to_str()).ok_or(INVALID)?;
        let data = read(file, remaining)?;
        remaining -= data.len();
        let mut mesh = Model::default();
        match extension(file).as_str() {
            "obj" => mesh.ufbx_bounded(&data, true, &[], spare)?,
            "glb" => mesh.gltf_bounded(&data, None, &[], spare, MAX_BYTES)?,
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
                0 => HEAD,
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
        if item.shape > HEAD && !(item.shape == MESH && meshes.contains_key(item.name.as_str())) {
            skipped += 1;
            continue;
        }
        if !item.size.iter().all(|v| v.is_finite() && *v > 0.) || !item.transparency.is_finite() {
            return Err("Invalid size or transparency in Roblox part".into());
        }
        partial |= item.transparency > 0.;
        visible.push((group, idx));
    }
    let terrain = items
        .iter_mut()
        .find(|p| p.class == "Terrain" && (workspace.is_none() || p.parent == workspace))
        .and_then(|p| p.terrain.take());
    if visible.is_empty() && terrain.is_none() {
        let msg = if skipped > 0 {
            "No local geometry. Select matching MeshPartName.obj or .glb files with the Roblox file."
        } else {
            "No visible supported parts in this Roblox scene"
        };
        return Err(msg.into());
    }
    // Build each unit primitive once. Pick the highest curved detail that
    // fits the working set, retaining every supported part of the map.
    let mut units: [Vec<[Point; 3]>; 6] = Default::default();
    let mut curved_detail = 16;
    let count = visible.len();
    for sides in [16, 12, 8, 6, 4] {
        for (shape, unit) in units.iter_mut().enumerate() {
            unit.clear();
            geometry::primitive(shape as u32, sides, |tri| {
                unit.push(tri);
                Ok(())
            })?;
        }
        let triangles = visible.iter().try_fold(0usize, |total, &(_, idx)| {
            let item = &items[idx];
            let n = if item.shape == MESH {
                meshes[item.name.as_str()].len()
            } else {
                units[item.shape as usize].len()
            };
            total.checked_add(n).ok_or(LIMIT)
        })?;
        if triangles <= 360_000 || sides == 4 {
            if triangles > crate::spatial::MAX_SCENE_FACES {
                return Err(format!("World needs {triangles} triangles after simplification. Import regions of up to one million triangles."));
            }
            let bytes = triangles * std::mem::size_of::<crate::spatial::Face>();
            if exomotion_health::Memory::sample()
                .available
                .is_some_and(|free| free < bytes as u64 * 4)
            {
                return Err("Not enough free RAM to edit this world safely".into());
            }
            model
                .faces
                .try_reserve_exact(triangles)
                .map_err(|_| LIMIT)?;
            curved_detail = sides;
            break;
        }
    }
    let capacity = MAX_PARTS - usize::from(terrain.is_some());
    let grouped = visible.len() > capacity;
    if grouped {
        visible.sort_unstable();
    }
    // Keep model boundaries when possible. Batch neighboring models together
    // for dense maps, leaving spare tracks for objects added in the studio.
    let groups = 1 + visible
        .windows(2)
        .filter(|pair| pair[0].0 != pair[1].0)
        .count();
    let per_track = if groups > capacity {
        groups.div_ceil(MAX_PARTS / 2)
    } else {
        1
    };
    let mut group_index = 0usize;
    let mut last = None;
    for (group, id) in visible {
        let item = &items[id];
        if !grouped || model.parts.is_empty() || group != last {
            if group_index % per_track == 0 {
                let name = if per_track > 1 {
                    format!("World · {}", model.parts.len() + 1)
                } else if grouped {
                    group
                        .map_or("Workspace", |j| items[j].name.as_str())
                        .to_owned()
                } else {
                    item.name.clone()
                };
                model.parts.push(Part::new(model.faces.len(), &name));
            }
            last = group;
            group_index += 1;
        }
        let rgb = item.rgb.or(item.brick).unwrap_or([163, 162, 165]);
        let source = if item.shape == MESH {
            &meshes[item.name.as_str()]
        } else {
            &units[item.shape as usize]
        };
        model
            .faces
            .extend(source.iter().map(|tri| (tri.map(|p| item.point(p)), rgb)));
    }
    let mut notes = vec![format!("Roblox · {count} static parts")];
    if curved_detail < 16 && items.iter().any(|p| matches!(p.shape, 0 | 2)) {
        notes.push(format!("Curves · {curved_detail} sides"));
    }
    if grouped {
        notes.push(format!("Batched into {} tracks", model.parts.len()));
    }
    if skipped > 0 {
        notes.push(format!("{skipped} unsupported or missing meshes skipped"));
    }
    if partial {
        notes.push("Glass shown opaque".into());
    }
    if let Some(grid) = terrain {
        if grid.append(&mut model)? {
            notes.push("Terrain surface".into());
        } else {
            notes.push("No terrain surface".into());
        }
    } else if items.iter().any(|p| p.class == "Terrain") {
        notes.push("Unsupported terrain excluded".into());
    }
    model.import_note = notes.join(" · ");
    Ok(model)
}
