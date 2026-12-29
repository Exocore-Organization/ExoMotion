//! Surface preview for binary SmoothGrid v1. Sample X/Z columns in place
//! while reading runs, without allocating a dense 3D voxel array.
//! Format reference https://github.com/TamedTornado/RobloxToolchain/blob/master/docs/terrain-format.md
use super::*;
use std::collections::BTreeMap;

const STEP: i32 = 4;
type Cell = (i32, i32);
pub(super) struct Surface(BTreeMap<Cell, (f32, u8)>);

fn byte(data: &mut &[u8]) -> Result<u8> {
    data.split_off_first()
        .copied()
        .ok_or_else(|| INVALID.into())
}
pub(super) fn decode(mut data: &[u8]) -> Result<Surface> {
    if byte(&mut data)? != 1 {
        return Err(INVALID.into());
    }
    let exp = byte(&mut data)?;
    if !(2..=8).contains(&exp) {
        return Err(INVALID.into());
    }
    let edge = 1usize << exp;
    let volume = edge.pow(3);
    let mut max_chunks = (1usize << 28) / volume;
    let mut coord = [0i32; 3];
    let mut heights = BTreeMap::new();
    while !data.is_empty() {
        max_chunks = max_chunks.checked_sub(1).ok_or(LIMIT)?;
        let delta = data.split_off(..12).ok_or(INVALID)?;
        for (axis, pos) in coord.iter_mut().enumerate() {
            let v = i32::from_be_bytes(std::array::from_fn(|i| delta[i * 3 + axis]));
            *pos = pos
                .checked_add(v)
                .filter(|c| c.unsigned_abs() <= (1 << 19) / edge as u32)
                .ok_or(INVALID)?;
        }
        let [x, y, z] = coord.map(|c| c * edge as i32);
        let mut start = 0;
        while start < volume {
            let tag = byte(&mut data)?;
            let material = tag & 63;
            let occupancy = if tag & 64 != 0 { byte(&mut data)? } else { 255 };
            let mut end = start + 1;
            if tag & 128 != 0 {
                let count = byte(&mut data)?;
                if count == 0 {
                    byte(&mut data)?;
                }
                end += count as usize;
            }
            if end > volume {
                return Err(INVALID.into());
            }
            if material != 0 && occupancy >= 32 {
                // X runs fastest, followed by Z, then Y. Sample near the
                // center of each tile. Retain the topmost material only.
                let first = start
                    + (STEP as usize / 2 + STEP as usize - start % STEP as usize) % STEP as usize;
                for index in (first..end).step_by(STEP as usize) {
                    let dz = (index / edge % edge) as i32;
                    if dz % STEP != STEP / 2 {
                        continue;
                    }
                    let cell = (x + (index % edge) as i32, z + dz);
                    let top = (y + (index / (edge * edge)) as i32) as f32
                        + (occupancy as f32 + 1.) / 256.;
                    let old = heights.entry(cell).or_insert((top, material));
                    if top > old.0 {
                        *old = (top, material);
                    }
                    if heights.len() > 100_000 {
                        return Err(LIMIT.into());
                    }
                }
            }
            start = end;
        }
    }
    Ok(Surface(heights))
}
fn color(slot: u8) -> [u8; 3] {
    match slot {
        1 => [53, 151, 192],
        2 | 19 => [103, 156, 73],
        6 => [224, 197, 143],
        8 => [115, 116, 116],
        9 | 18 => [158, 210, 226],
        10 => [232, 239, 246],
        11 => [186, 144, 97],
        12 | 14 => [131, 98, 67],
        13 | 16 => [65, 68, 73],
        _ => [142, 139, 130],
    }
}
impl Surface {
    pub(super) fn append(self, model: &mut Model) -> Result<bool> {
        let start = model.faces.len();
        if model.parts.len() >= MAX_PARTS
            || start + 2 * self.0.len() > crate::spatial::MAX_SCENE_FACES
        {
            return Err(LIMIT.into());
        }
        model
            .faces
            .try_reserve_exact(2 * self.0.len())
            .map_err(|_| LIMIT)?;
        let point =
            |x: i32, y: f32, z: i32| [(x as f32 + 0.5) * 4., -y * 4., (z as f32 + 0.5) * 4.];
        for (&(x, z), &(y, mat)) in &self.0 {
            let (Some(&(b, _)), Some(&(c, _)), Some(&(d, _))) = (
                self.0.get(&(x + STEP, z)),
                self.0.get(&(x, z + STEP)),
                self.0.get(&(x + STEP, z + STEP)),
            ) else {
                continue;
            };
            let a = point(x, y, z);
            let b = point(x + STEP, b, z);
            let c = point(x, c, z + STEP);
            let d = point(x + STEP, d, z + STEP);
            model.faces.push(([a, b, c], color(mat)));
            model.faces.push(([c, b, d], color(mat)));
        }
        if model.faces.len() == start {
            return Ok(false);
        }
        model.parts.push(Part::new(start, "Terrain"));
        Ok(true)
    }
}

#[test]
fn signed_chunk_and_surface_material() {
    let mut grid = vec![1, 3];
    grid.extend([255, 0, 0].repeat(4));
    grid.extend([130, 63, 128, 255, 128, 191]);
    let mut m = Model::default();
    assert!(decode(&grid).unwrap().append(&mut m).unwrap());
    assert_eq!(m.faces.len(), 2);
    assert_eq!(m.faces[0].0[0], [-22., -4., 10.]);
    assert_eq!(m.faces[0].1, color(2));
    grid.pop();
    assert!(decode(&grid).is_err());
}
