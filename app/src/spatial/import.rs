//! Import only geometry and base colors. Never follow external resource paths
//! supplied by a model. Android companions must be in the picker selection.
mod blend;
mod roblox;
use super::{Model, Point, MAX_TRIANGLES};
use std::path::{Path, PathBuf};
pub(super) const MODEL_BYTES: usize = 64 << 20;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const TOO_BIG: &str = "Choose a model under 16 MiB and 20,000 triangles";

fn read(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > max as u64 {
        return Err(format!(
            "This file exceeds its {} MiB budget or is not a regular file",
            max >> 20
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > max {
        return Err(format!(
            "This file exceeds its {} MiB budget or is not a regular file",
            max >> 20
        ));
    }
    Ok(bytes)
}
fn companion(path: &Path, files: &[PathBuf], ext: &str) -> PathBuf {
    let p = path.with_extension(ext);
    files
        .iter()
        .find(|f| f.file_name() == p.file_name())
        .cloned()
        .unwrap_or(p)
}
pub(crate) fn load(files: &[PathBuf]) -> Result<(String, Model), String> {
    let is_roblox = |path: &Path| roblox::supported(path) || extension(path) == "zip";
    let roblox = files.iter().any(|p| is_roblox(p));
    let mut main = files.iter().filter(|p| {
        if roblox {
            is_roblox(p)
        } else {
            !matches!(extension(p).as_str(), "bin" | "mtl")
        }
    });
    let path = main.next().ok_or("Select one 3D model")?;
    if main.next().is_some() {
        return Err("Select one primary 3D file with its optional companions".into());
    }
    let ext = extension(path);
    if ext == "exomodel" {
        let bytes = read(path, MODEL_BYTES)?;
        return Ok((
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            super::studio::kit::decode(&bytes)?,
        ));
    }
    let bytes = if roblox {
        Vec::new()
    } else {
        read(path, MAX_BYTES)?
    };
    let mut model = Model::default();
    match ext.as_str() {
        _ if roblox => model = roblox::load(path, files)?,
        "fbx" | "obj" => {
            let mtl = companion(path, files, "mtl");
            let data = if ext == "obj" && mtl.exists() {
                read(&mtl, 1024 * 1024)?
            } else {
                Vec::new()
            };
            model.ufbx(&bytes, ext == "obj", &data)?;
        }
        "gltf" | "glb" => model.gltf(&bytes, Some(path), files)?,
        "blend" => {
            #[cfg(target_os = "android")]
            {
                model = blend::load(&bytes)?;
            }
            #[cfg(not(target_os = "android"))]
            if let Err(reason) = model.convert_blend(&bytes) {
                model = blend::load(&bytes).map_err(|e| format!("{reason}. {e}"))?;
            }
        }
        _ => return Err("Select BLEND, OBJ, FBX, GLB, glTF or a Roblox place/model".into()),
    }
    model.normalize()?;
    model.centers()?;
    model.faces.prepare().map_err(|e| e.to_string())?;
    Ok((
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        model,
    ))
}
fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn color(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| (v.clamp(0., 1.).powf(1. / 2.2) * 255.) as u8)
}
impl Model {
    pub(super) fn normalize(&mut self) -> Result<(Point, f32), String> {
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for (face, _) in self.faces.iter() {
            for v in face {
                for i in 0..3 {
                    if !v[i].is_finite() {
                        return Err("Invalid vertex".into());
                    }
                    min[i] = min[i].min(v[i]);
                    max[i] = max[i].max(v[i]);
                }
            }
        }
        let center: Point = std::array::from_fn(|i| (min[i] + max[i]) * 0.5);
        let radius = self
            .faces
            .iter()
            .flat_map(|(f, _)| f)
            .map(|p| (0..3).map(|i| (p[i] - center[i]).powi(2)).sum::<f32>())
            .fold(0., f32::max)
            .sqrt();
        if !radius.is_finite() || radius <= 0. {
            return Err("No usable mesh geometry".into());
        }
        for (face, _) in self.faces.iter_mut() {
            for v in face {
                for i in 0..3 {
                    v[i] = (v[i] - center[i]) / radius * 0.44;
                }
            }
        }
        Ok((center, radius / 0.44))
    }
    pub(super) fn ufbx(&mut self, bytes: &[u8], obj: bool, mtl: &[u8]) -> Result<(), String> {
        use ufbx::CoordinateAxis::*;
        let limit = || ufbx::AllocatorOpts {
            memory_limit: 48 << 20,
            ..Default::default()
        };
        let opts = ufbx::LoadOpts {
            file_format: if obj {
                ufbx::FileFormat::Obj
            } else {
                ufbx::FileFormat::Fbx
            },
            target_axes: ufbx::CoordinateAxes {
                right: PositiveX,
                up: PositiveY,
                front: PositiveZ,
            },
            obj_mtl_data: mtl.into(),
            temp_allocator: limit(),
            result_allocator: limit(),
            ignore_animation: true,
            ignore_embedded: true,
            load_external_files: false,
            node_depth_limit: 64,
            ..Default::default()
        };
        let scene = ufbx::load_memory(bytes, opts).map_err(|_| "Invalid or oversized OBJ / FBX")?;
        let mut indices = Vec::new();
        for node in &scene.nodes {
            let Some(mesh) = &node.mesh else {
                continue;
            };
            if mesh.num_triangles > MAX_TRIANGLES - self.faces.len() {
                return Err(TOO_BIG.into());
            }
            if mesh.num_triangles > 0 {
                self.parts.push(super::Part::new(
                    self.faces.len(),
                    node.element.name.as_ref(),
                ));
            }
            for (i, &face) in mesh.faces.iter().enumerate() {
                if face.num_indices > 2048 {
                    return Err("Triangulate large faces before import".into());
                }
                let count = ufbx::triangulate_face_vec(&mut indices, mesh, face) as usize;
                let index = mesh.face_material.get(i).copied().unwrap_or(0) as usize;
                let rgb = node.materials.get(index).map_or([186, 199, 219], |m| {
                    let map = if m.pbr.base_color.has_value {
                        &m.pbr.base_color
                    } else {
                        &m.fbx.diffuse_color
                    };
                    let c = map.value_vec4;
                    color([c.x as f32, c.y as f32, c.z as f32])
                });
                for t in indices[..count * 3].as_chunks::<3>().0 {
                    let tri = std::array::from_fn(|j| {
                        let p = ufbx::transform_position(
                            &node.geometry_to_world,
                            mesh.vertex_position[t[j] as usize],
                        );
                        [p.x as f32, -p.y as f32, p.z as f32]
                    });
                    self.faces.push((tri, rgb));
                }
            }
        }
        Ok(())
    }
    fn gltf(
        &mut self,
        bytes: &[u8],
        source: Option<&Path>,
        files: &[PathBuf],
    ) -> Result<(), String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let mut file = gltf::Gltf::from_slice(bytes).map_err(|e| format!("Invalid glTF: {e}"))?;
        let mut buffers = Vec::new();
        let mut remaining = MAX_BYTES;
        for buf in file.document.buffers() {
            if buf.length() > remaining || buffers.len() >= 16 {
                return Err(TOO_BIG.into());
            }
            let data = match buf.source() {
                gltf::buffer::Source::Bin => file.blob.take().ok_or("Missing GLB binary")?,
                gltf::buffer::Source::Uri(uri) if uri.starts_with("data:") => {
                    let (_, body) = uri
                        .split_once(";base64,")
                        .ok_or("Invalid embedded buffer")?;
                    STANDARD.decode(body).map_err(|_| "Invalid base64")?
                }
                gltf::buffer::Source::Uri(uri) => {
                    let ext = Path::new(uri);
                    if extension(ext) != "bin"
                        || uri.contains(['/', '\\', ':'])
                        || ext.file_name().and_then(|s| s.to_str()) != Some(uri)
                    {
                        return Err("Invalid binary sidecar".into());
                    }
                    let path = source
                        .ok_or("Unexpected external buffer")?
                        .with_file_name(uri);
                    let companion = files
                        .iter()
                        .find(|p| p.file_name() == path.file_name())
                        .unwrap_or(&path);
                    read(companion, remaining)
                        .map_err(|_| "Select the matching .bin together with the .gltf")?
                }
            };
            if data.len() < buf.length() || data.len() > remaining {
                return Err("Invalid glTF buffer length".into());
            }
            remaining -= data.len();
            buffers.push(data);
        }
        // Reject bad offsets before glTF's typed iterators do arithmetic
        // with untrusted counts and strides (especially on ARMv7).
        for view in file.views() {
            if view.offset().saturating_add(view.length()) > buffers[view.buffer().index()].len() {
                return Err("glTF buffer view outside file".into());
            }
        }
        let validate = |a: gltf::Accessor| -> Result<(), String> {
            if a.sparse().is_some() {
                return Err("Expand sparse glTF accessors before import".into());
            }
            let view = a.view().ok_or("Missing glTF buffer view")?;
            let stride = view.stride().unwrap_or(a.size());
            if a.count() == 0
                || a.count() > MAX_TRIANGLES * 3
                || stride < a.size()
                || a.offset()
                    .saturating_add((a.count() - 1).saturating_mul(stride))
                    .saturating_add(a.size())
                    > view.length()
            {
                return Err("Invalid or oversized glTF accessor".into());
            }
            Ok(())
        };
        let scene = file
            .default_scene()
            .or_else(|| file.scenes().next())
            .ok_or("Missing scene")?;
        let mut seen = std::collections::HashSet::new();
        let identity =
            std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1. } else { 0. }));
        let mut stack: Vec<(_, [[f32; 4]; 4])> = scene.nodes().map(|n| (n, identity)).collect();
        while let Some((node, parent)) = stack.pop() {
            if !seen.insert(node.index()) || seen.len() > 4096 {
                return Err("Too many nodes or cyclic glTF".into());
            }
            let local = node.transform().matrix();
            let m: [[f32; 4]; 4] = std::array::from_fn(|c| {
                std::array::from_fn(|r| (0..4).map(|i| parent[i][r] * local[c][i]).sum())
            });
            stack.extend(node.children().map(|child| (child, m)));
            let Some(mesh) = node.mesh() else {
                continue;
            };
            self.parts.push(super::Part::new(
                self.faces.len(),
                node.name().or(mesh.name()).unwrap_or("Mesh"),
            ));
            for prim in mesh.primitives() {
                if prim.mode() != gltf::mesh::Mode::Triangles {
                    return Err("Triangulate the glTF first".into());
                }
                let [r, g, b, _] = prim.material().pbr_metallic_roughness().base_color_factor();
                let rgb = color([r, g, b]);
                use gltf::accessor::{DataType, Dimensions};
                let position = prim
                    .get(&gltf::Semantic::Positions)
                    .ok_or("Missing positions")?;
                if position.dimensions() != Dimensions::Vec3
                    || position.data_type() != DataType::F32
                {
                    return Err("glTF needs float XYZ positions".into());
                }
                validate(position)?;
                if let Some(idx) = prim.indices() {
                    if idx.dimensions() != Dimensions::Scalar
                        || !matches!(
                            idx.data_type(),
                            DataType::U8 | DataType::U16 | DataType::U32
                        )
                    {
                        return Err("glTF needs unsigned triangle indices".into());
                    }
                    validate(idx)?;
                }
                let reader = prim.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
                let pos = reader.read_positions().ok_or("Missing vertex data")?;
                if pos.len() > MAX_TRIANGLES * 3 {
                    return Err(TOO_BIG.into());
                }
                let pos: Vec<Point> = pos
                    .map(|p| {
                        std::array::from_fn(|r| {
                            let v = m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r];
                            if r == 1 {
                                -v
                            } else {
                                v
                            }
                        })
                    })
                    .collect();
                let indices: Vec<u32> = if let Some(idx) = reader.read_indices() {
                    idx.into_u32().take(3 * MAX_TRIANGLES + 1).collect()
                } else if prim.indices().is_some() {
                    return Err("Missing index data".into());
                } else {
                    (0..pos.len() as u32).collect()
                };
                if indices.len() > (MAX_TRIANGLES - self.faces.len()) * 3 {
                    return Err(TOO_BIG.into());
                }
                if !indices.len().is_multiple_of(3)
                    || indices.iter().any(|&i| i as usize >= pos.len())
                {
                    return Err("Invalid triangle indices".into());
                }
                for t in indices.as_chunks::<3>().0 {
                    self.faces
                        .push((std::array::from_fn(|i| pos[t[i] as usize]), rgb));
                }
            }
        }
        Ok(())
    }
}
#[cfg(not(target_os = "android"))]
impl Model {
    // Use Blender's built-in OBJ writer, without depending on Python glTF add-ons.
    fn convert_blend(&mut self, bytes: &[u8]) -> Result<(), String> {
        use std::{
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let file = dir.path().join("source.blend");
        let out = dir.path().join("mesh.obj");
        std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
        const CONVERT: &str = r#"
import bpy, sys
bpy.ops.wm.open_mainfile(filepath=sys.argv[-2], load_ui=False, use_scripts=False)
bpy.ops.wm.obj_export(filepath=sys.argv[-1], export_triangulated_mesh=True,
    export_uv=False, export_normals=False, export_materials=True, export_animation=False)
"#;
        let mut child = Command::new("blender")
            .current_dir(dir.path())
            .args([
                "--background",
                "--factory-startup",
                "--disable-autoexec",
                "--offline-mode",
                "--threads",
                "1",
                "--python-exit-code",
                "1",
                "--python-expr",
                CONVERT,
                "--",
            ])
            .arg(file)
            .arg(&out)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Install Blender 4.3+ on PATH to import .blend")?;
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                if !status.success() {
                    return Err("Blender could not convert the scene to static meshes".into());
                }
                let mtl = out.with_extension("mtl");
                let data = if mtl.exists() {
                    read(&mtl, 1024 * 1024)?
                } else {
                    Vec::new()
                };
                return self.ufbx(&read(&out, MAX_BYTES)?, true, &data);
            }
            if started.elapsed() > Duration::from_secs(60) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Blender conversion timed out".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
