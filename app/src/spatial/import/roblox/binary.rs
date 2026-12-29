//! Read only geometry columns (https://dom.rojo.space/binary.html). Bound
//! decompression before allocating, and skip scripts and shared asset blobs.
use super::*;
use std::{borrow::Cow, io::Read};
const HEADER: &[u8] = b"<roblox!\x89\xff\r\n\x1a\n\x00\x00";
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        self.0.split_off(..n).ok_or_else(|| INVALID.into())
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<&'a str> {
        let len = self.word()? as usize;
        std::str::from_utf8(self.take(len)?).map_err(|_| INVALID.into())
    }
    // Values in a column are interleaved by byte, most significant byte first.
    fn column(&mut self, n: usize) -> Result<impl Iterator<Item = u32> + 'a> {
        let bytes = self.take(n.checked_mul(4).ok_or(LIMIT)?)?;
        Ok((0..n).map(move |i| u32::from_be_bytes(std::array::from_fn(|b| bytes[n * b + i]))))
    }
    fn refs(&mut self, n: usize) -> Result<Vec<i32>> {
        let mut last = 0i32;
        self.column(n)?
            .map(|v| {
                let delta = (v >> 1) as i32 ^ -((v & 1) as i32);
                last = last.checked_add(delta).ok_or(INVALID)?;
                Ok(last)
            })
            .collect()
    }
    fn rotation(&mut self) -> Result<Matrix> {
        let id = self.byte()?;
        if id == 0 {
            let mut m = IDENTITY;
            for v in m.iter_mut().flatten() {
                *v = f32::from_bits(self.word()?);
            }
            return Ok(m);
        }
        let m = rbx_types::Matrix3::from_basic_rotation_id(id).map_err(|_| INVALID)?;
        Ok([m.x, m.y, m.z].map(|v| [v.x, v.y, v.z]))
    }
    fn chunk(&mut self, packed: usize, n: usize) -> Result<Cow<'a, [u8]>> {
        if packed == 0 {
            return Ok(Cow::Borrowed(self.take(n)?));
        }
        let src = self.take(packed)?;
        let mut buf = Vec::new();
        buf.try_reserve_exact(n).map_err(|_| LIMIT)?;
        buf.resize(n, 0u8);
        if src.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
            let mut reader = zstd::stream::read::Decoder::with_buffer(src).map_err(|_| INVALID)?;
            reader.window_log_max(23).map_err(|_| LIMIT)?;
            reader.read_exact(&mut buf).map_err(|_| INVALID)?;
            if reader.read(&mut [0]).map_err(|_| INVALID)? != 0 {
                return Err(INVALID.into());
            }
        } else if lz4_flex::block::decompress_into(src, &mut buf).map_err(|_| INVALID)? != n {
            return Err(INVALID.into());
        }
        Ok(Cow::Owned(buf))
    }
}

fn float(v: u32) -> f32 {
    f32::from_bits(v.rotate_right(1))
}
fn property(r: &mut Reader<'_>, items: &mut [Item]) -> Result<()> {
    let key = r.string()?;
    let Some(first) = items.first() else {
        return Ok(());
    };
    if key == "SmoothGrid" && first.class == "Terrain" && r.byte()? == 1 {
        for item in items {
            let size = r.word()? as usize;
            let data = r.take(size)?;
            if data.starts_with(&[1]) {
                item.terrain = Some(Box::new(terrain::decode(data)?));
            }
        }
        return Ok(());
    }
    if key != "Name" && first.shape == EMPTY && !first.modifier() {
        return Ok(());
    }
    if r.0.is_empty() {
        return Ok(());
    }
    let kind = r.byte()?;
    let n = items.len();
    match (key, kind) {
        ("Name", 1) => {
            for item in items {
                item.set_name(r.string()?);
            }
        }
        ("MeshType", 18) if first.modifier() => {
            for (p, v) in items.iter_mut().zip(r.column(n)?) {
                p.mesh_type = v;
            }
        }
        ("Scale" | "Offset", 14) if first.modifier() => {
            let cols = r.column(n)?.zip(r.column(n)?).zip(r.column(n)?);
            for (p, ((x, y), z)) in items.iter_mut().zip(cols) {
                let v = [x, y, z].map(float);
                if key == "Scale" {
                    p.mesh_scale = v;
                } else {
                    p.mesh_offset = v;
                }
            }
        }
        ("Transparency", 4) => {
            for (p, v) in items.iter_mut().zip(r.column(n)?) {
                p.transparency = float(v);
            }
        }
        ("BrickColor" | "brickColor", 11) => {
            for (p, v) in items.iter_mut().zip(r.column(n)?) {
                p.set_brick(v);
            }
        }
        ("Color3uint8" | "Color", 26) => {
            let values = r.take(3 * n)?;
            for (i, p) in items.iter_mut().enumerate() {
                p.rgb = Some(std::array::from_fn(|b| values[n * b + i]));
            }
        }
        ("shape" | "Shape", 18) if first.class == "Part" => {
            for (p, v) in items.iter_mut().zip(r.column(n)?) {
                p.shape = v;
            }
        }
        ("CFrame" | "CoordinateFrame", 16) | ("Color", 12) | ("size" | "Size", 14) => {
            if kind == 16 {
                for item in items.iter_mut() {
                    item.rotation = r.rotation()?;
                }
            }
            let cols = r.column(n)?.zip(r.column(n)?).zip(r.column(n)?);
            for (item, ((x, y), z)) in items.iter_mut().zip(cols) {
                let v = [x, y, z].map(float);
                match kind {
                    16 => item.pos = v,
                    12 => item.rgb = Some(color(v)),
                    _ => item.size = v,
                }
            }
        }
        ("CFrame" | "size" | "Size" | "Shape" | "shape" | "Name", _) => {
            return Err(format!("Unsupported Roblox property encoding for {key}"))
        }
        _ => return Ok(()),
    }
    if !r.0.is_empty() {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8]) -> Result<Vec<Item>> {
    stream(bytes)
}

// Never allocate a buffer for the whole place. Shared asset chunks can be
// much larger than the part data, so discard them with a fixed-size reader.
pub(super) fn stream(mut file: impl Read) -> Result<Vec<Item>> {
    let mut header = [0u8; 32];
    file.read_exact(&mut header).map_err(|_| INVALID)?;
    let mut f = Reader(header.strip_prefix(HEADER).ok_or(INVALID)?);
    let classes = f.word()? as usize;
    let total = f.word()? as usize;
    if total > MAX_ITEMS || classes > 2048 {
        return Err(format!("Roblox place has {total} instances in {classes} classes. Import up to {MAX_ITEMS} instances and 2048 classes."));
    }
    let mut items = Vec::new();
    let mut ids = HashMap::new();
    let mut ranges = HashMap::new();
    let mut linked = false;
    let mut buf = Vec::new();
    let mut budget = 1024u64 << 20;
    for _ in 0..65536 {
        let mut info = [0u8; 16];
        file.read_exact(&mut info).map_err(|_| INVALID)?;
        let mut f = Reader(&info);
        let tag = f.take(4)?;
        let packed = f.word()? as usize;
        let len = f.word()? as usize;
        let stored = if packed == 0 { len } else { packed };
        if !matches!(tag, b"INST" | b"PROP" | b"PRNT" | b"END\0") {
            let skipped =
                std::io::copy(&mut file.by_ref().take(stored as u64), &mut std::io::sink())
                    .map_err(|_| INVALID)?;
            if skipped != stored as u64 {
                return Err(INVALID.into());
            }
            continue;
        }
        budget = budget
            .checked_sub(len as u64)
            .ok_or("Roblox property data exceeds the decode budget")?;
        if len.max(stored) > 64 << 20 {
            return Err("A single Roblox property chunk exceeds 64 MiB".into());
        }
        buf.clear();
        buf.try_reserve_exact(stored).map_err(|_| LIMIT)?;
        buf.resize(stored, 0u8);
        file.read_exact(&mut buf).map_err(|_| INVALID)?;
        let raw = Reader(&buf).chunk(packed, len)?;
        let mut r = Reader(&raw);
        match tag {
            b"INST" if !linked => {
                let id = r.word()?;
                let class = r.string()?;
                let service = r.byte()?;
                let n = r.word()? as usize;
                if n > total - items.len() || ranges.len() >= classes || service > 1 {
                    return Err(INVALID.into());
                }
                let start = items.len();
                for referent in r.refs(n)? {
                    if referent < 0 || ids.insert(referent, items.len()).is_some() {
                        return Err(INVALID.into());
                    }
                    items.push(Item::new(class)?);
                }
                if service == 1 {
                    r.take(n)?;
                }
                if ranges.insert(id, start..items.len()).is_some() {
                    return Err(INVALID.into());
                }
            }
            b"PROP" => {
                let range = ranges.get(&r.word()?).ok_or(INVALID)?;
                property(&mut r, &mut items[range.clone()])?;
            }
            b"PRNT" if !linked => {
                if r.byte()? != 0 || r.word()? as usize != total || items.len() != total {
                    return Err(INVALID.into());
                }
                let mut seen = vec![false; total];
                for (id, parent) in r.refs(total)?.into_iter().zip(r.refs(total)?) {
                    let i = *ids.get(&id).ok_or(INVALID)?;
                    if seen[i] {
                        return Err(INVALID.into());
                    }
                    seen[i] = true;
                    if parent != -1 {
                        items[i].parent = Some(*ids.get(&parent).ok_or(INVALID)?);
                    }
                }
                linked = true;
            }
            b"END\0" if linked && ranges.len() == classes && r.0 == b"</roblox>" => {
                // Reading EOF also checks CRC for a ZIP entry.
                if file.read(&mut [0]).map_err(|_| INVALID)? != 0 {
                    return Err(INVALID.into());
                }
                return Ok(items);
            }
            _ => return Err(INVALID.into()),
        }
    }
    Err(LIMIT.into())
}
