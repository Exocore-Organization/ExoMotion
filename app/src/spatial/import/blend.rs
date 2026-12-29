//! Bounded static mesh reader. SDNA describes the writer's layout, including
//! pointer width. Old addresses are keys only. Never load scripts or libraries.
use super::{Model, Point, STANDARD_TRIANGLES};
use crate::spatial::Part;
use std::{collections::HashMap, io::Read};

type Bytes<'a> = &'a [u8];
fn take<'a>(s: &mut Bytes<'a>, n: usize) -> Option<Bytes<'a>> {
    let (head, tail) = s.split_at_checked(n)?;
    *s = tail;
    Some(head)
}
fn short(b: &[u8]) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(..2)?.try_into().ok()?) as usize)
}
fn int(b: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize)
}
fn vec3(b: &[u8]) -> Option<Point> {
    let mut v = [0.; 3];
    for (x, bytes) in v.iter_mut().zip(b.get(..12)?.as_chunks::<4>().0) {
        *x = f32::from_le_bytes(*bytes);
    }
    Some(v)
}
fn string(b: &[u8]) -> Option<&str> {
    std::str::from_utf8(b.split(|&c| c == 0).next()?).ok()
}
fn tag(b: &mut &[u8], key: &[u8]) -> Option<()> {
    take(b, b.len() % 4)?;
    (take(b, key.len())? == key).then_some(())
}
fn strings<'a>(b: &mut Bytes<'a>, key: &[u8]) -> Option<Vec<&'a str>> {
    tag(b, key)?;
    let n = int(take(b, 4)?)?;
    if n > 32768 {
        return None;
    }
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        let name = string(b.get(..b.len().min(512))?)?;
        take(b, name.len() + 1)?;
        v.push(name);
    }
    Some(v)
}
struct File<'a> {
    width: usize,
    blocks: HashMap<Bytes<'a>, Bytes<'a>>,
    fields: HashMap<(&'a str, &'a str), usize>,
    sizes: HashMap<&'a str, usize>,
}
impl<'a> File<'a> {
    fn schema(&mut self, mut b: Bytes<'a>) -> Option<()> {
        if take(&mut b, 4)? != b"SDNA" {
            return None;
        }
        let names = strings(&mut b, b"NAME")?;
        let types = strings(&mut b, b"TYPE")?;
        tag(&mut b, b"TLEN")?;
        for &t in &types {
            self.sizes.insert(t, short(take(&mut b, 2)?)?);
        }
        tag(&mut b, b"STRC")?;
        let count = int(take(&mut b, 4)?)?;
        if count > types.len() {
            return None;
        }
        let mut left = 100_000usize;
        for _ in 0..count {
            let &ty = types.get(short(take(&mut b, 2)?)?)?;
            let n = short(take(&mut b, 2)?)?;
            left = left.checked_sub(n)?;
            if !matches!(
                ty,
                "Object"
                    | "Mesh"
                    | "ID"
                    | "Material"
                    | "CustomData"
                    | "CustomDataLayer"
                    | "MVert"
                    | "MPoly"
                    | "MLoop"
            ) {
                take(&mut b, n * 4)?;
                continue;
            }
            let mut offset = 0usize;
            for _ in 0..n {
                let &kind = types.get(short(take(&mut b, 2)?)?)?;
                let &name = names.get(short(take(&mut b, 2)?)?)?;
                let mut dims = name.split('[');
                self.fields
                    .insert((ty, dims.next()?.trim_start_matches('*')), offset);
                let mut size = if name.starts_with('*') || name.starts_with("(*") {
                    self.width
                } else {
                    *self.sizes.get(kind)?
                };
                for d in dims {
                    size = size.checked_mul(d.strip_suffix(']')?.parse().ok()?)?;
                }
                offset = offset.checked_add(size)?;
            }
        }
        Some(())
    }
    fn field<'b>(&self, b: Bytes<'b>, ty: &str, key: &str) -> Option<Bytes<'b>> {
        b.get(*self.fields.get(&(ty, key))?..)
    }
    fn ptr(&self, b: &[u8]) -> Option<Bytes<'a>> {
        self.blocks.get(b.get(..self.width)?).copied()
    }
    fn attr(&self, mesh: &[u8], domain: &str, key: &str) -> Option<Bytes<'a>> {
        let data = self.field(mesh, "Mesh", domain)?;
        let layers = self.ptr(self.field(data, "CustomData", "layers")?)?;
        let stride = *self.sizes.get("CustomDataLayer")?;
        if stride == 0 {
            return None;
        }
        for layer in layers.chunks_exact(stride).take(256) {
            let field = self.field(layer, "CustomDataLayer", "name")?;
            if string(&field[..field.len().min(68)])? == key {
                return self.ptr(self.field(layer, "CustomDataLayer", "data")?);
            }
        }
        None
    }
    fn object(&self, ob: &[u8], model: &mut Model) -> Option<()> {
        let o = |key| self.field(ob, "Object", key);
        if short(o("type")?)? != 1 {
            return Some(());
        }
        if model.parts.len() >= 256 || o("rotmode").and_then(short).is_some_and(|v| v != 1) {
            return None;
        }
        for key in ["parent", "modifiers"] {
            if o(key)?.get(..self.width)?.iter().any(|&x| x != 0) {
                return None;
            }
        }
        let mesh = self.ptr(o("data")?)?;
        let m = |key| self.field(mesh, "Mesh", key);
        let field = self.field(ob, "ID", "name")?;
        let name = string(field.get(2..field.len().min(66))?)?;
        let mut part = Part::new(model.faces.len(), name);
        part.angles = vec3(o("rot")?)?.map(f32::to_degrees);
        part.offset = vec3(o("loc")?)?;
        part.scale = vec3(o("size")?)?;
        let verts = m("totvert").and_then(int)?;
        if verts > STANDARD_TRIANGLES * 3 {
            return None;
        }
        let (positions, stride) = if let Some(p) = self.attr(mesh, "vdata", "position") {
            (p, 12)
        } else {
            (self.ptr(m("mvert")?)?, *self.sizes.get("MVert")?)
        };
        let point = |i: usize| {
            if i >= verts {
                return None;
            }
            let [x, y, z] = part.point(vec3(positions.get(i.checked_mul(stride)?..)?)?);
            Some([x, -z, -y])
        };
        let offsets = m("poly_offset_indices").and_then(|b| self.ptr(b));
        let corners = self.attr(mesh, "ldata", ".corner_vert");
        let indices = self.attr(mesh, "pdata", "material_index");
        let materials = m("mat").and_then(|b| self.ptr(b));
        let count = m("totpoly").or_else(|| m("totface")).and_then(int)?;
        if count > STANDARD_TRIANGLES - model.faces.len() {
            return None;
        }
        if count == 0 {
            return Some(());
        }
        super::memory_guard(
            super::gltf_memory(0, model.faces.len().checked_add(count)?, verts, 0),
            exomotion_health::Memory::sample().available,
        )
        .ok()?;
        model.faces.try_reserve(count).ok()?;
        model.parts.push(Part::new(model.faces.len(), name));
        for f in 0..count {
            let (data, n, step, slot) = if let (Some(offsets), Some(corners)) = (offsets, corners) {
                let start = int(offsets.get(f * 4..)?)?;
                let end = int(offsets.get(f * 4 + 4..)?)?;
                (
                    corners.get(start.checked_mul(4)?..)?,
                    end.checked_sub(start)?,
                    4,
                    indices.and_then(|b| int(b.get(f * 4..)?)).unwrap_or(0),
                )
            } else if let Some(polys) = m("mpoly").and_then(|b| self.ptr(b)) {
                let poly = polys.get(f.checked_mul(*self.sizes.get("MPoly")?)?..)?;
                let step = *self.sizes.get("MLoop")?;
                let start = int(poly)?.checked_mul(step)?;
                (
                    self.ptr(m("mloop")?)?.get(start..)?,
                    int(poly.get(4..)?)?,
                    step,
                    short(poly.get(8..)?)?,
                )
            } else {
                let face = self
                    .ptr(m("mface")?)?
                    .get(f.checked_mul(*self.sizes.get("MFace")?)?..)?;
                (face, if int(face.get(12..)?)? == 0 { 3 } else { 4 }, 4, 0)
            };
            if !(3..=256).contains(&n) || model.faces.len() + n - 2 > STANDARD_TRIANGLES {
                return None;
            }
            let rgb = materials
                .and_then(|slots| {
                    let material = self.ptr(slots.get(slot.checked_mul(self.width)?..)?)?;
                    vec3(self.field(material, "Material", "r")?).map(super::color)
                })
                .unwrap_or([186, 199, 219]);
            let mut polygon = Vec::with_capacity(n);
            for i in 0..n {
                polygon.push(point(int(data.get(i.checked_mul(step)?..)?)?)?);
            }
            // Fan triangulation is valid for convex faces. Require triangulation
            // in the source for concave n-gons rather than filling across gaps.
            let mut normal = [0.; 3];
            for i in 0..n {
                let a = polygon[i];
                let b = polygon[(i + 1) % n];
                let c = polygon[(i + 2) % n];
                let axis: Point = std::array::from_fn(|j| {
                    let (u, v) = ((j + 1) % 3, (j + 2) % 3);
                    (b[u] - a[u]) * (c[v] - a[v]) - (b[v] - a[v]) * (c[u] - a[u])
                });
                if axis.iter().zip(normal).map(|(x, y)| x * y).sum::<f32>() < 0. {
                    return None;
                }
                if normal == [0.; 3] {
                    normal = axis;
                }
            }
            for i in 1..n - 1 {
                if model.faces.len() == model.faces.capacity() {
                    super::memory_guard(
                        super::gltf_memory(0, model.faces.len().checked_add(1)?, verts, 0),
                        exomotion_health::Memory::sample().available,
                    )
                    .ok()?;
                    model.faces.try_reserve(1).ok()?;
                }
                model
                    .faces
                    .push(([polygon[0], polygon[i], polygon[i + 1]], rgb));
            }
        }
        Some(())
    }
}
fn parse(mut b: &[u8]) -> Option<Model> {
    let header = take(&mut b, 12)?;
    if !header.starts_with(b"BLENDER") || header[8] != b'v' {
        return None;
    }
    let width = match header[7] {
        b'-' => 8,
        b'_' => 4,
        _ => return None,
    };
    let mut file = File {
        width,
        blocks: HashMap::new(),
        fields: HashMap::new(),
        sizes: HashMap::new(),
    };
    let mut objects = vec![];
    for _ in 0..65536 {
        let h = take(&mut b, 16 + width)?;
        let data = take(&mut b, int(&h[4..])?)?;
        if &h[..4] == b"DNA1" {
            file.schema(data)?;
            let mut model = Model::default();
            for ob in objects {
                file.object(ob, &mut model)?;
            }
            return (!model.faces.is_empty()).then_some(model);
        }
        if &h[..2] == b"OB" {
            if objects.len() >= 4096 {
                return None;
            }
            objects.push(data);
        }
        let address = &h[8..8 + width];
        if address.iter().any(|&v| v != 0) {
            file.blocks.insert(address, data);
        }
    }
    None
}
pub(super) fn load(bytes: &[u8]) -> Result<Model, String> {
    const LIMIT: u64 = 32 << 20;
    let mut plain = Vec::new();
    let data = if bytes.starts_with(b"BLENDER") {
        bytes
    } else {
        let decode = || -> std::io::Result<Box<dyn Read + '_>> {
            if bytes.starts_with(&[31, 139]) {
                return Ok(Box::new(flate2::read::MultiGzDecoder::new(bytes)));
            }
            let mut d = zstd::stream::read::Decoder::new(bytes)?;
            d.window_log_max(24)?;
            Ok(Box::new(d))
        };
        decode()
            .and_then(|r| r.take(LIMIT + 1).read_to_end(&mut plain))
            .map_err(|_| "Invalid compressed Blender file")?;
        if plain.len() as u64 > LIMIT {
            return Err("Unpacked Blender scene exceeds 32 MiB".into());
        }
        &plain
    };
    parse(data).ok_or_else(||"Unsupported .blend scene. Apply transforms and modifiers, triangulate static meshes or export as GLB.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_inputs_are_errors() {
        for bytes in [
            b"BLENDER-v403".as_slice(),
            b"BLENDER_v248OB",
            b"bad",
            b"\x1f\x8b",
        ] {
            assert!(load(bytes).is_err());
        }
    }
    #[test]
    #[ignore = "Set EXO_MODELS to the sample directory"]
    fn mobile_blend_reader() {
        let dir = std::path::PathBuf::from(std::env::var_os("EXO_MODELS").unwrap());
        for (name, parts, faces) in [
            ("Matched-ExoBot/ExoBot.blend", 10, 440),
            ("Assimp/BLEND/box.blend", 1, 12),
            ("Assimp/BLEND/4Cubes4Mats_248.blend", 4, 48),
        ] {
            let bytes = std::fs::read(dir.join(name)).unwrap();
            let mut m = load(&bytes).unwrap_or_else(|e| panic!("{name} {e}"));
            m.normalize().unwrap();
            m.centers().unwrap();
            eprintln!("{name} {} parts {} triangles", m.parts.len(), m.faces.len());
            assert_eq!((m.parts.len(), m.faces.len()), (parts, faces));
            if parts == 10 {
                assert_eq!(m.parts[3].name, "Head");
                let colors = m
                    .faces
                    .iter()
                    .map(|f| f.1)
                    .collect::<std::collections::HashSet<_>>();
                assert_eq!(colors.len(), 4);
                let other = super::super::load(&[dir.join("Matched-ExoBot/ExoBot.glb")])
                    .unwrap()
                    .1;
                let pose = [-17., 36., 25.];
                let (a, b) = (m.render(pose, 256), other.render(pose, 256));
                let mismatches = a
                    .pixels()
                    .iter()
                    .zip(b.pixels().iter())
                    .filter(|(x, y)| x.a() != y.a())
                    .count();
                assert!(mismatches < 20, "{mismatches} different silhouette pixels");
            }
        }
    }
}
