//! Import only geometry and base colors. Never follow external resource paths
//! supplied by a model. Android companions must be in the picker selection.
mod blend;
mod roblox;
#[cfg(test)]
use super::MAX_TRIANGLES;
use super::{Model, Point};
use std::path::{Path, PathBuf};
pub(crate) const MODEL_BYTES: usize = 64 << 20;
pub(crate) const MAX_BYTES: usize = 16 * 1024 * 1024;
// Standalone glTF uses the large-scene mesh store, not the old small
// model/Roblox companion limit. Never exceed the shared archive decoder cap.
pub(crate) const GLTF_BYTES: usize = MODEL_BYTES;
pub(crate) const GLTF_TRIANGLES: usize = super::MAX_SCENE_FACES;
pub(crate) const STANDARD_BYTES: usize = MODEL_BYTES;
pub(crate) const STANDARD_TRIANGLES: usize = super::MAX_SCENE_FACES;
const GLTF_VISUAL_ONLY: &[&str] = &[
    "KHR_materials_specular",
    "KHR_materials_volume",
    "KHR_materials_variants",
    "KHR_materials_clearcoat",
    "KHR_materials_sheen",
    "KHR_materials_iridescence",
    "KHR_materials_anisotropy",
    "KHR_materials_dispersion",
    "KHR_materials_diffuse_transmission",
];
// Estimate simultaneous decoded mesh construction, optional scratch indices,
// packed geometry and caches conservatively before reserving the large arrays.
fn gltf_memory(bytes: usize, triangles: usize, vertices: usize, indices: usize) -> usize {
    bytes
        .saturating_add(triangles.saturating_mul(144))
        .saturating_add(vertices.saturating_mul(32))
        .saturating_add(indices.saturating_mul(4))
}
fn limit(stage: &str, actual: usize, maximum: usize) -> String {
    format!("{stage} limit exceeded: {actual} (limit {maximum}). Reduce or split the model before retrying.")
}

fn memory_guard(bytes: usize, available: Option<u64>) -> Result<(), String> {
    if let Some(free) = available {
        let budget = (free.saturating_sub(32 << 20) / 4).min(usize::MAX as u64) as usize;
        if bytes > budget {
            return Err(format!("Read memory bytes limit exceeded: {bytes} (limit {budget}). Available RAM {free} bytes. Close other apps or simplify the file."));
        }
    }
    Ok(())
}
fn read(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Select a regular file, not a link".into());
    }
    let size = usize::try_from(meta.len()).unwrap_or(usize::MAX);
    if size > max {
        return Err(limit("Source bytes", size, max));
    }
    if size >= 1 << 20 {
        memory_guard(size, exomotion_health::Memory::sample().available)?;
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size + 1)
        .map_err(|_| format!("Insufficient memory to read {size} bytes"))?;
    std::fs::File::open(path)
        .and_then(|f| f.take(size as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() != size {
        return Err("File changed while reading. Select it again.".into());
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
    load_with(files, false)
}
pub(crate) fn load_with(files: &[PathBuf], sandboxed: bool) -> Result<(String, Model), String> {
    if files.len() > 16 {
        return Err(limit("File count", files.len(), 16));
    }
    for (i, file) in files.iter().enumerate() {
        if files[..i].iter().any(|p| p.file_name() == file.file_name()) {
            return Err("Duplicate companion filename".into());
        }
    }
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
    let mut ext = extension(path);
    if ext.is_empty() {
        use std::io::Read;
        let mut header = [0; 16];
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err("Choose a regular model file".into());
        }
        let n = std::fs::File::open(path)
            .and_then(|mut f| f.read(&mut header))
            .map_err(|e| e.to_string())?;
        ext = match &header[..n] {
            b if b.starts_with(b"glTF") => "glb",
            b if b.starts_with(b"BLENDER") => "blend",
            b if b.starts_with(b"Kaydara FBX") => "fbx",
            b if b.trim_ascii_start().starts_with(b"{") => "gltf",
            _ => {
                return Err(
                    "Missing model extension. Rename the file with its original extension.".into(),
                )
            }
        }
        .into()
    }
    let _ = sandboxed;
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
        read(path, STANDARD_BYTES)?
    };
    let mut model = Model::default();
    match ext.as_str() {
        _ if roblox => model = roblox::load(path, files)?,
        "fbx" | "obj" => {
            let mut mtl = companion(path, files, "mtl");
            if ext == "obj" && !mtl.exists() {
                let mut selected = files.iter().filter(|f| extension(f) == "mtl");
                if let Some(first) = selected.next() {
                    if selected.next().is_some() {
                        return Err("Select one matching OBJ material file".into());
                    }
                    mtl = first.clone();
                }
            }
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
            if sandboxed {
                model = blend::load(&bytes)?;
            } else if let Err(reason) = model.convert_blend(&bytes) {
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
        self.ufbx_bounded(bytes, obj, mtl, STANDARD_TRIANGLES)
    }
    fn ufbx_bounded(
        &mut self,
        bytes: &[u8],
        obj: bool,
        mtl: &[u8],
        triangle_limit: usize,
    ) -> Result<(), String> {
        use ufbx::CoordinateAxis::*;
        let available = exomotion_health::Memory::sample().available;
        memory_guard(bytes.len().saturating_add(mtl.len()), available)?;
        // ufbx uses separate temporary and result allocators. Leave room for
        // both, the packed mesh, preview, and the rest of the application.
        let allocator_budget = available
            .map(|free| (free.saturating_sub(32 << 20) / 6).min(256 << 20) as usize)
            .unwrap_or(48 << 20);
        let allocator = || ufbx::AllocatorOpts {
            memory_limit: allocator_budget,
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
            temp_allocator: allocator(),
            result_allocator: allocator(),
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
            let total = self
                .faces
                .len()
                .checked_add(mesh.num_triangles)
                .ok_or("Triangle count overflow")?;
            if total > triangle_limit {
                return Err(limit("Triangle", total, triangle_limit));
            }
            let part_start = self.faces.len();
            if mesh.num_triangles == 0 {
                continue;
            }
            if self.parts.len() >= super::studio::MAX_PARTS {
                return Err(crate::spatial::import::limit(
                    "Object count",
                    self.parts.len() + 1,
                    super::studio::MAX_PARTS,
                ));
            }
            memory_guard(
                gltf_memory(bytes.len(), total, 0, 0),
                exomotion_health::Memory::sample().available,
            )?;
            self.faces
                .try_reserve(mesh.num_triangles)
                .map_err(|_| "Insufficient memory for OBJ / FBX triangles")?;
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
                    if self.faces.len() >= triangle_limit {
                        return Err(limit("Triangle", self.faces.len() + 1, triangle_limit));
                    }
                    self.faces.push((tri, rgb));
                }
            }
            if self.faces.len() > part_start {
                self.parts
                    .push(super::Part::new(part_start, node.element.name.as_ref()));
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
        self.gltf_bounded(bytes, source, files, GLTF_TRIANGLES, GLTF_BYTES)
    }
    fn gltf_bounded(
        &mut self,
        bytes: &[u8],
        source: Option<&Path>,
        files: &[PathBuf],
        triangle_limit: usize,
        byte_limit: usize,
    ) -> Result<(), String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use std::borrow::Cow;
        // Validate the container size before the gltf parser subtracts its
        // header. Borrow BIN from the bounded source instead of cloning it.
        let (json, mut blob) = if bytes.starts_with(b"glTF") {
            if bytes.get(8..12) != Some((bytes.len() as u32).to_le_bytes().as_slice()) {
                return Err("Invalid GLB length. Re-export or retry the complete file.".into());
            }
            let glb =
                gltf::binary::Glb::from_slice(bytes).map_err(|e| format!("Invalid GLB: {e}"))?;
            (glb.json, glb.bin)
        } else {
            (Cow::Borrowed(bytes), None)
        };
        if json.len() >= 1 << 20 {
            memory_guard(
                bytes.len().saturating_add(json.len().saturating_mul(4)),
                exomotion_health::Memory::sample().available,
            )?;
        }
        let mut root: gltf::json::Root = gltf::json::deserialize::from_slice(&json)
            .map_err(|e| format!("Invalid glTF JSON: {e}"))?;
        // Quantization changes geometry and is decoded below. Material-only
        // extensions are intentionally projected to base RGB by this renderer.
        // Do not disable validation or allowlist arbitrary geometry extensions.
        let quantized = root
            .extensions_used
            .iter()
            .any(|e| e == "KHR_mesh_quantization")
            || root
                .extensions_required
                .iter()
                .any(|e| e == "KHR_mesh_quantization");
        let omitted = root
            .extensions_used
            .iter()
            .chain(&root.extensions_required)
            .filter(|e| GLTF_VISUAL_ONLY.contains(&e.as_str()))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        root.extensions_required
            .retain(|e| e != "KHR_mesh_quantization" && !GLTF_VISUAL_ONLY.contains(&e.as_str()));
        let file = gltf::Document::from_json(root).map_err(|e| {
            let detail = e.to_string();
            if detail.contains("Unsupported extension") {
                format!("{detail}. Export an uncompressed GLB with core glTF materials and meshes.")
            } else {
                format!("Invalid glTF: {detail}")
            }
        })?;
        if let Some(ext) = file.extensions_used().find(|e| {
            matches!(
                *e,
                "KHR_draco_mesh_compression"
                    | "EXT_meshopt_compression"
                    | "KHR_meshopt_compression"
            )
        }) {
            return Err(format!(
                "Unsupported compressed geometry: {ext}. Export an uncompressed GLB."
            ));
        }
        if file.nodes().len() > 4096 {
            return Err(limit("Node count", file.nodes().len(), 4096));
        }
        let legacy = file
            .materials()
            .any(|m| m.pbr_specular_glossiness().is_some());
        let channels = if legacy {
            "diffuse/base RGB"
        } else {
            "base RGB"
        };
        self.import_note=format!("Imported geometry and {channels} only. Textures (including KHR_texture_transform, BasisU and WebP), PBR shading, opacity, authored normals, rigs and animation are omitted. Vertex colors, when supplied, are averaged per triangle.");
        if !omitted.is_empty() {
            self.import_note.push_str(&format!(
                " Omitted visual extensions: {}.",
                omitted.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        let mut buffers = Vec::new();
        let mut remaining = byte_limit;
        for buf in file.buffers() {
            if buffers.len() >= 16 {
                return Err(limit("Buffer count", file.buffers().len(), 16));
            }
            if buf.length() > remaining {
                return Err(limit(
                    "Decoded buffer bytes",
                    (byte_limit - remaining).saturating_add(buf.length()),
                    byte_limit,
                ));
            }
            if buf.length() >= 1 << 20 {
                memory_guard(
                    bytes
                        .len()
                        .saturating_add(byte_limit - remaining)
                        .saturating_add(buf.length()),
                    exomotion_health::Memory::sample().available,
                )?;
            }
            let data = match buf.source() {
                gltf::buffer::Source::Bin => blob.take().ok_or("Missing GLB binary")?,
                gltf::buffer::Source::Uri(uri) if uri.starts_with("data:") => {
                    let (_, body) = uri
                        .split_once(";base64,")
                        .ok_or("Invalid embedded buffer")?;
                    if body.len() > remaining.div_ceil(3) * 4 {
                        return Err(limit(
                            "Encoded buffer bytes",
                            body.len(),
                            remaining.div_ceil(3) * 4,
                        ));
                    }
                    Cow::Owned(STANDARD.decode(body).map_err(|_| "Invalid base64")?)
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
                    if !companion.exists() {
                        return Err(format!("Missing glTF companion {uri}. Select the matching .bin together with the .gltf"));
                    }
                    Cow::Owned(read(companion, remaining)?)
                }
            };
            if data.len() < buf.length() || data.len() > remaining {
                return Err("Invalid glTF buffer length".into());
            }
            remaining -= data.len();
            buffers.push(data);
        }
        // Validate every accessed buffer view before typed iterators perform
        // offset arithmetic, including sparse data and 32-bit Android.
        for view in file.views() {
            if view
                .offset()
                .checked_add(view.length())
                .is_none_or(|end| end > buffers[view.buffer().index()].len())
            {
                return Err("glTF buffer view outside file".into());
            }
        }
        let span = |view: gltf::buffer::View,
                    offset: usize,
                    count: usize,
                    item: usize|
         -> Result<usize, String> {
            let stride = view.stride().unwrap_or(item);
            if count == 0
                || stride < item
                || (count - 1)
                    .checked_mul(stride)
                    .and_then(|n| offset.checked_add(n))
                    .and_then(|n| n.checked_add(item))
                    .is_none_or(|end| end > view.length())
            {
                return Err("Invalid or oversized glTF accessor".into());
            }
            Ok(stride)
        };
        let validate = |a: &gltf::Accessor| -> Result<(), String> {
            if a.count() == 0 || a.count() > triangle_limit.saturating_mul(3) {
                return Err("Invalid or oversized glTF accessor".into());
            }
            if let Some(view) = a.view() {
                span(view, a.offset(), a.count(), a.size())?;
            } else if a.sparse().is_none() {
                return Err("Missing glTF buffer view".into());
            }
            if let Some(sparse) = a.sparse() {
                let count = sparse.count();
                if count == 0 || count > a.count() {
                    return Err("Invalid sparse accessor count".into());
                }
                let indices = sparse.indices();
                let view = indices.view();
                let size = indices.index_type().size();
                let stride = span(view.clone(), indices.offset(), count, size)
                    .map_err(|_| "Invalid sparse accessor indices")?;
                let values = sparse.values();
                span(values.view(), values.offset(), count, a.size())
                    .map_err(|_| "Invalid sparse accessor values")?;
                let data = buffers[view.buffer().index()].as_ref();
                let start = view.offset() + indices.offset();
                let mut previous = None;
                for i in 0..count {
                    let offset = start + i * stride;
                    let value = &data[offset..offset + size];
                    let index = match size {
                        1 => value[0] as usize,
                        2 => u16::from_le_bytes(value.try_into().unwrap()) as usize,
                        4 => u32::from_le_bytes(value.try_into().unwrap()) as usize,
                        _ => return Err("Invalid sparse index type".into()),
                    };
                    if index >= a.count() || previous.is_some_and(|p| p >= index) {
                        return Err("Invalid sparse accessor index order or range".into());
                    }
                    previous = Some(index);
                }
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
        if scene.nodes().len() > 4096 {
            return Err(limit("Scene root count", scene.nodes().len(), 4096));
        }
        let mut stack: Vec<(_, [[f32; 4]; 4])> = scene.nodes().map(|n| (n, identity)).collect();
        while let Some((node, parent)) = stack.pop() {
            if !seen.insert(node.index()) || seen.len() > 4096 {
                return Err("Too many nodes or cyclic glTF".into());
            }
            let local = node.transform().matrix();
            let m: [[f32; 4]; 4] = std::array::from_fn(|c| {
                std::array::from_fn(|r| (0..4).map(|i| parent[i][r] * local[c][i]).sum())
            });
            if stack.len() + node.children().len() > 4096 {
                return Err("Invalid glTF node hierarchy".into());
            }
            stack.extend(node.children().map(|child| (child, m)));
            let Some(mesh) = node.mesh() else {
                continue;
            };
            if self.parts.len() >= super::studio::MAX_PARTS {
                return Err(limit(
                    "Object count",
                    self.parts.len() + 1,
                    super::studio::MAX_PARTS,
                ));
            }
            let part_start = self.faces.len();
            for prim in mesh.primitives() {
                use gltf::mesh::Mode;
                let mode = prim.mode();
                if !matches!(
                    mode,
                    Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
                ) {
                    return Err("glTF points and lines are not triangle meshes".into());
                }
                let mat = prim.material();
                let [r, g, b, _] = mat
                    .pbr_specular_glossiness()
                    .map(|legacy| legacy.diffuse_factor())
                    .unwrap_or_else(|| mat.pbr_metallic_roughness().base_color_factor());
                let rgb = color([r, g, b]);
                use gltf::accessor::{DataType, Dimensions};
                let position = prim
                    .get(&gltf::Semantic::Positions)
                    .ok_or("Missing positions")?;
                if position.dimensions() != Dimensions::Vec3
                    || (position.data_type() != DataType::F32
                        && !(quantized
                            && matches!(
                                position.data_type(),
                                DataType::I8 | DataType::U8 | DataType::I16 | DataType::U16
                            )))
                {
                    return Err("glTF needs float or KHR_mesh_quantization XYZ positions".into());
                }
                let count = prim.indices().map_or(position.count(), |i| i.count());
                if count < 3 || (mode == Mode::Triangles && !count.is_multiple_of(3)) {
                    return Err("Invalid triangle index count".into());
                }
                let n = if mode == Mode::Triangles {
                    count / 3
                } else {
                    count - 2
                };
                let total = self
                    .faces
                    .len()
                    .checked_add(n)
                    .ok_or("Triangle count overflow")?;
                if total > triangle_limit {
                    return Err(limit("Triangle", total, triangle_limit));
                }
                validate(&position)?;
                if let Some(idx) = prim.indices() {
                    if idx.dimensions() != Dimensions::Scalar
                        || idx.normalized()
                        || !matches!(
                            idx.data_type(),
                            DataType::U8 | DataType::U16 | DataType::U32
                        )
                    {
                        return Err("glTF needs unsigned triangle indices".into());
                    }
                    validate(&idx)?;
                }
                memory_guard(
                    gltf_memory(
                        bytes.len().saturating_add(byte_limit - remaining),
                        total,
                        position.count(),
                        count,
                    ),
                    exomotion_health::Memory::sample().available,
                )?;
                self.faces
                    .try_reserve(n)
                    .map_err(|_| "Insufficient memory for glTF triangles")?;
                let fetch = |b: gltf::Buffer| buffers.get(b.index()).map(AsRef::as_ref);
                let normalized = position.normalized();
                let mut pos: Vec<Point> = Vec::new();
                pos.try_reserve_exact(position.count())
                    .map_err(|_| "Insufficient memory for glTF positions")?;
                let transform = |p: Point| -> Result<Point, String> {
                    let v: Point = std::array::from_fn(|r| {
                        let v = m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r];
                        if r == 1 {
                            -v
                        } else {
                            v
                        }
                    });
                    if v.iter().all(|v| v.is_finite()) {
                        Ok(v)
                    } else {
                        Err("Invalid vertex".into())
                    }
                };
                macro_rules! positions {
                    ($t:ty, $max:expr, $min:expr) => {{
                        let data = gltf::accessor::Iter::<[$t; 3]>::new(position.clone(), fetch)
                            .ok_or("Missing vertex data")?;
                        for p in data {
                            let p = p.map(|v| {
                                if normalized {
                                    ((v as f32) / $max).max($min)
                                } else {
                                    v as f32
                                }
                            });
                            pos.push(transform(p)?);
                        }
                    }};
                }
                match position.data_type() {
                    DataType::F32 => {
                        for p in gltf::accessor::Iter::<Point>::new(position.clone(), fetch)
                            .ok_or("Missing vertex data")?
                        {
                            pos.push(transform(p)?);
                        }
                    }
                    DataType::I8 => positions!(i8, 127., -1.),
                    DataType::U8 => positions!(u8, 255., 0.),
                    DataType::I16 => positions!(i16, 32767., -1.),
                    DataType::U16 => positions!(u16, 65535., 0.),
                    _ => return Err("Unsupported position component type".into()),
                }
                if pos.len() != position.count() {
                    return Err("Truncated glTF position data".into());
                }
                let reader = prim.reader(fetch);
                let vertex_colors = if let Some(c) = prim.get(&gltf::Semantic::Colors(0)) {
                    if c.count() != position.count()
                        || !matches!(c.dimensions(), Dimensions::Vec3 | Dimensions::Vec4)
                        || !(c.data_type() == DataType::F32
                            || c.normalized()
                                && matches!(c.data_type(), DataType::U8 | DataType::U16))
                    {
                        return Err("Invalid glTF vertex color accessor".into());
                    }
                    validate(&c)?;
                    let mut colors = Vec::new();
                    colors
                        .try_reserve_exact(c.count())
                        .map_err(|_| "Insufficient memory for glTF colors")?;
                    colors.extend(
                        reader
                            .read_colors(0)
                            .ok_or("Missing glTF color data")?
                            .into_rgb_f32(),
                    );
                    if colors.len() != c.count() || colors.iter().flatten().any(|v| !v.is_finite())
                    {
                        return Err("Invalid or truncated glTF color data".into());
                    }
                    Some(colors)
                } else {
                    None
                };
                let mut indices = Vec::new();
                indices
                    .try_reserve_exact(count)
                    .map_err(|_| "Insufficient memory for glTF indices")?;
                if let Some(idx) = reader.read_indices() {
                    indices.extend(idx.into_u32().take(count + 1));
                } else if prim.indices().is_some() {
                    return Err("Missing index data".into());
                } else {
                    indices.extend(0..pos.len() as u32);
                }
                if indices.len() != count || indices.iter().any(|&i| i as usize >= pos.len()) {
                    return Err("Invalid triangle indices".into());
                }
                let triangle = |i: usize| -> [u32; 3] {
                    match mode {
                        Mode::Triangles => [indices[3 * i], indices[3 * i + 1], indices[3 * i + 2]],
                        Mode::TriangleFan => [indices[0], indices[i + 1], indices[i + 2]],
                        Mode::TriangleStrip if i % 2 == 0 => {
                            [indices[i], indices[i + 1], indices[i + 2]]
                        }
                        _ => [indices[i + 1], indices[i], indices[i + 2]],
                    }
                };
                for i in 0..n {
                    let t = triangle(i);
                    // Strip/fan restart degenerates have no visible surface.
                    if mode != Mode::Triangles && (t[0] == t[1] || t[0] == t[2] || t[1] == t[2]) {
                        continue;
                    }
                    let rgb = vertex_colors.as_ref().map_or(rgb, |colors| {
                        color(std::array::from_fn(|k| {
                            [r, g, b][k] * t.iter().map(|&i| colors[i as usize][k]).sum::<f32>()
                                / 3.
                        }))
                    });
                    self.faces.push((t.map(|i| pos[i as usize]), rgb));
                }
            }
            if self.faces.len() > part_start {
                self.parts.push(super::Part::new(
                    part_start,
                    node.name().or(mesh.name()).unwrap_or("Mesh"),
                ));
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
                return self.ufbx(&read(&out, STANDARD_BYTES)?, true, &data);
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

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use serde_json::{json, Value};
    fn scene(legacy: bool) -> (Value, Vec<u8>) {
        let mut doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0,1,0,1]}}],
        "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":3,"min":[-1,-1,0],"max":[1,1,0]}],
        "bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36}]});
        if legacy {
            let ext = "KHR_materials_pbrSpecularGlossiness";
            doc["extensionsRequired"] = json!([ext]);
            doc["extensionsUsed"] = json!([ext]);
            doc["materials"][0]["extensions"][ext] = json!({"diffuseFactor":[1,0,0,1]});
        }
        (
            doc,
            [-1f32, -1., 0., 1., -1., 0., 0., 1., 0.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect(),
        )
    }
    pub(crate) fn glb(legacy: bool) -> Vec<u8> {
        let (doc, bin) = scene(legacy);
        let mut j = doc.to_string().into_bytes();
        j.resize(j.len().next_multiple_of(4), b' ');
        let mut out = b"glTF".to_vec();
        for n in [2, 28 + j.len() + bin.len(), j.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        out.extend(b"JSON");
        out.extend(j);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
        out
    }
    #[test]
    fn studio_native_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("part.glb");
        for (legacy, color) in [(false, [0, 255, 0]), (true, [255, 0, 0])] {
            std::fs::write(&path, glb(legacy)).unwrap();
            let (_, m) = load(std::slice::from_ref(&path)).unwrap();
            assert_eq!(m.faces.len(), 1);
            assert_eq!(m.faces[0].1, color);
        }
        let (mut d, buf) = scene(true);
        let side = dir.path().join("verts.bin");
        std::fs::write(&side, buf).unwrap();
        let pair = [path.clone(), side.clone()];
        let run = |doc: &Value| {
            std::fs::write(&path, doc.to_string()).unwrap();
            load_with(&pair, true)
        };
        for url in [
            "missing.bin",
            "../verts.bin",
            "https://example.org/verts.bin",
        ] {
            d["buffers"][0]["uri"] = json!(url);
            assert!(run(&d).is_err());
        }
        d["buffers"][0]["uri"] = json!("verts.bin");
        assert_eq!(run(&d).unwrap().1.faces[0].1, [255, 0, 0]);
        d["extensionsRequired"] = json!(["EXT_unknown"]);
        assert!(run(&d).err().unwrap().contains("Unsupported extension"));
        let obj = dir.path().join("a.obj");
        let mtl = dir.path().join("paint.mtl");
        std::fs::write(
            &obj,
            "mtllib paint.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl red\nf 1 2 3\n",
        )
        .unwrap();
        std::fs::write(&mtl, "newmtl red\nKd 1 0 0\n").unwrap();
        assert_eq!(load(&[obj, mtl]).unwrap().1.faces[0].1, [255, 0, 0]);
    }
    #[test]
    fn studio_invalid_containers_and_indices() {
        let mut tiny = glb(true);
        tiny[8..12].copy_from_slice(&0u32.to_le_bytes());
        assert!(Model::default()
            .gltf(&tiny, None, &[])
            .unwrap_err()
            .contains("length"));
        let (mut doc, mut bytes) = scene(false);
        bytes.extend([0, 1, 2, 0]);
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("tri.bin");
        let path = dir.path().join("tri.gltf");
        let render = |doc: &Value, bytes: &[u8]| {
            std::fs::write(&bin, bytes).unwrap();
            std::fs::write(&path, doc.to_string()).unwrap();
            load(std::slice::from_ref(&path))
        };
        doc["buffers"][0] = json!({"uri":"tri.bin","byteLength":40});
        for key in ["bufferViews", "accessors", "nodes"] {
            doc[key].as_array_mut().unwrap().push(Value::Null);
        }
        doc["bufferViews"][1] = json!({"buffer":0,"byteOffset":36,"byteLength":3});
        doc["accessors"][1] =
            json!({"bufferView":1,"componentType":5121,"type":"SCALAR","count":3});
        doc["meshes"][0]["primitives"][0]["indices"] = json!(1);
        doc["nodes"][0]["children"] = json!([1]);
        doc["nodes"][1] = json!({"mesh":0,"translation":[4,0,0]});
        let m = render(&doc, &bytes).unwrap().1;
        assert_eq!(m.faces.len(), 2);
        assert!(m.parts[1].pivot[0] > m.parts[0].pivot[0]);
        bytes[38] = 3;
        assert!(render(&doc, &bytes).err().unwrap().contains("indices"));
        bytes[38] = 2;
        doc["extensionsUsed"] = json!(["KHR_draco_mesh_compression"]);
        assert!(render(&doc, &bytes)
            .err()
            .unwrap()
            .contains("compressed geometry"));
        doc["extensionsUsed"] = json!([]);
        doc["accessors"][0]["sparse"] = json!({"count":4,"indices":{"bufferView":1,"componentType":5121},"values":{"bufferView":0}});
        assert!(render(&doc, &bytes).err().unwrap().contains("sparse"));
    }
    #[test]
    fn studio_budget_edges() {
        assert!(memory_guard(16 << 20, Some(96 << 20)).is_ok());
        assert!(memory_guard(16 << 20, Some((96 << 20) - 1)).is_err());
        let f = tempfile::NamedTempFile::new().unwrap();
        for size in [MAX_BYTES - 1, MAX_BYTES, MAX_BYTES + 1] {
            f.as_file().set_len(size as u64).unwrap();
            assert_eq!(read(f.path(), MAX_BYTES).is_ok(), size <= MAX_BYTES);
        }
        let (mut d, _) = scene(false);
        d["buffers"][0]["uri"] = json!("points.bin");
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("points.bin");
        for n in [MAX_TRIANGLES - 1, MAX_TRIANGLES, MAX_TRIANGLES + 1] {
            let bytes = (0..n)
                .flat_map(|_| [0f32, 0., 0., 1., 0., 0., 0., 1., 0.])
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>();
            std::fs::write(&bin, &bytes).unwrap();
            d["buffers"][0]["byteLength"] = json!(bytes.len());
            d["bufferViews"][0]["byteLength"] = json!(bytes.len());
            d["accessors"][0]["count"] = json!(3 * n);
            let mut m = Model::default();
            let result = m.gltf_bounded(
                d.to_string().as_bytes(),
                Some(f.path()),
                std::slice::from_ref(&bin),
                MAX_TRIANGLES,
                MAX_BYTES,
            );
            if n > MAX_TRIANGLES {
                assert!(result.unwrap_err().contains("Triangle"));
            } else {
                result.unwrap();
                assert_eq!(m.faces.len(), n);
            }
        }
    }
    fn glb_from(doc: &Value, mut bytes: Vec<u8>) -> Vec<u8> {
        let mut j = doc.to_string().into_bytes();
        j.resize(j.len().next_multiple_of(4), b' ');
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let mut out = b"glTF".to_vec();
        for n in [2, 28 + j.len() + bytes.len(), j.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        out.extend(b"JSON");
        out.extend(j);
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bytes);
        out
    }

    #[test]
    fn expanded_gltf_material_and_large_mesh_roundtrip() {
        let (mut doc, _) = scene(false);
        // Like the reported lantern model, the file requires a texture
        // transform and has much more than 20k ordinary triangles. No
        // private user asset is needed by this regression test.
        doc["extensionsRequired"] = json!(["KHR_texture_transform", "KHR_materials_clearcoat"]);
        doc["extensionsUsed"] = doc["extensionsRequired"].clone();
        doc["materials"][0]["extensions"]["KHR_materials_clearcoat"] =
            json!({"clearcoatFactor":1.0});
        let n = 80_000;
        let bytes: Vec<u8> = (0..n)
            .flat_map(|_| [-1f32, -1., 0., 1., -1., 0., 0., 1., 0.])
            .flat_map(f32::to_le_bytes)
            .collect();
        doc["buffers"][0]["byteLength"] = json!(bytes.len());
        doc["bufferViews"][0]["byteLength"] = json!(bytes.len());
        doc["accessors"][0]["count"] = json!(3 * n);
        let file = glb_from(&doc, bytes);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.glb");
        std::fs::write(&path, file).unwrap();
        let model = load(&[path]).unwrap().1;
        assert_eq!(model.faces.len(), n);
        assert_eq!(model.parts.len(), 1);
        assert!(model.import_note.contains("KHR_texture_transform"));
        assert!(model.import_note.contains("KHR_materials_clearcoat"));
        assert_eq!(model.faces[0].1, [0, 255, 0]);
        let json = serde_json::to_vec(&model).unwrap();
        let restored: Model = serde_json::from_slice(&json).unwrap();
        assert_eq!(model.faces, restored.faces);
        assert_eq!(restored.parts.len(), 1);
        assert!(memory_guard(
            gltf_memory(3 << 20, 80_000, 24_000, 240_000),
            Some(48 << 20)
        )
        .is_err());
        assert!(memory_guard(
            gltf_memory(3 << 20, 80_000, 24_000, 240_000),
            Some(256 << 20)
        )
        .is_ok());
    }

    #[test]
    fn expanded_gltf_strip_fan_quantized_and_sparse() {
        // Four unsigned 16-bit normalized vertices, forming two triangles.
        let (mut d, _) = scene(false);
        let bytes: Vec<u8> = [0u16, 0, 0, 65535, 0, 0, 65535, 65535, 0, 0, 65535, 0]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        d["extensionsRequired"] = json!(["KHR_mesh_quantization"]);
        d["extensionsUsed"] = d["extensionsRequired"].clone();
        d["accessors"][0] = json!({"bufferView":0,"componentType":5123,"normalized":true,"type":"VEC3","count":4,"min":[0,0,0],"max":[65535,65535,0]});
        d["buffers"][0]["byteLength"] = json!(bytes.len());
        d["bufferViews"][0]["byteLength"] = json!(bytes.len());
        for mode in [5, 6] {
            d["meshes"][0]["primitives"][0]["mode"] = json!(mode);
            let mut model = Model::default();
            model.gltf(&glb_from(&d, bytes.clone()), None, &[]).unwrap();
            assert_eq!(model.faces.len(), 2);
            assert_eq!(model.faces[0].0[1], [1., 0., 0.]);
            assert_eq!(model.faces[1].0[2], [0., -1., 0.]);
        }
        // Dense zero-initialized POSITION with sorted sparse overrides.
        let (mut d, verts) = scene(false);
        let mut data = vec![0, 1, 2, 0];
        data.extend(verts);
        d["buffers"][0]["byteLength"] = json!(data.len());
        d["bufferViews"] = json!([{"buffer":0,"byteOffset":0,"byteLength":3},{"buffer":0,"byteOffset":4,"byteLength":36}]);
        d["accessors"][0] = json!({"componentType":5126,"type":"VEC3","count":3,"min":[-1,-1,0],"max":[1,1,0],
            "sparse":{"count":3,"indices":{"bufferView":0,"componentType":5121},"values":{"bufferView":1}}});
        let mut model = Model::default();
        model.gltf(&glb_from(&d, data.clone()), None, &[]).unwrap();
        assert_eq!(model.faces.len(), 1);
        assert_eq!(model.faces[0].0[2], [0., -1., 0.]);
        data[1] = 0; // duplicate sparse index must be rejected
        assert!(Model::default()
            .gltf(&glb_from(&d, data), None, &[])
            .unwrap_err()
            .contains("sparse"));
    }
    #[test]
    fn expanded_obj_and_vertex_color() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.obj");
        let mut source = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
        for _ in 0..25_000 {
            source.push_str("f 1 2 3\n");
        }
        std::fs::write(&path, source).unwrap();
        assert_eq!(load(&[path]).unwrap().1.faces.len(), 25_000);
        let (mut d, mut bytes) = scene(false);
        bytes.extend([255, 0, 0, 255, 0, 0, 255, 0, 0]);
        d["buffers"][0]["byteLength"] = json!(bytes.len());
        d["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"] = json!(1);
        d["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"] = json!([1, 1, 1, 1]);
        d["bufferViews"]
            .as_array_mut()
            .unwrap()
            .push(json!({"buffer":0,"byteOffset":36,"byteLength":9}));
        d["accessors"].as_array_mut().unwrap().push(
            json!({"bufferView":1,"componentType":5121,"normalized":true,"type":"VEC3","count":3}),
        );
        let mut model = Model::default();
        model.gltf(&glb_from(&d, bytes), None, &[]).unwrap();
        assert_eq!(model.faces[0].1, [255, 0, 0]);
    }
}
