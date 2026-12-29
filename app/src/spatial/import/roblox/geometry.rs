use super::*;
use std::f32::consts::{PI, TAU};

/// MeshPart.Size specifies the world extents along local axes. OBJ and GLB
/// import have already flipped Y for the screen. Undo it before CFrame.
pub(super) fn unit_mesh(mesh: Model) -> Result<Vec<[Point; 3]>> {
    if mesh.faces.is_empty() {
        return Err("Empty companion mesh".into());
    }
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for v in mesh.faces.iter().flat_map(|(t, _)| t) {
        for i in 0..3 {
            lo[i] = lo[i].min(v[i]);
            hi[i] = hi[i].max(v[i]);
        }
    }
    Ok(mesh
        .faces
        .into_iter()
        .map(|(face, _)| {
            face.map(|p| {
                std::array::from_fn(|i| {
                    if hi[i] == lo[i] {
                        0.
                    } else {
                        ((p[i] - lo[i]) / (hi[i] - lo[i]) - 0.5) * if i == 1 { -1. } else { 1. }
                    }
                })
            })
        })
        .collect())
}

// Roblox PartType: ball, block, cylinder (local X), wedge, corner wedge.
// All vertices here span [-0.5, 0.5] before applying Part.Size.
pub(super) fn primitive(
    shape: u32,
    sides: usize,
    mut add: impl FnMut([Point; 3]) -> Result<()>,
) -> Result<()> {
    if shape == HEAD {
        // Local approximation of a classic head, with flat end caps and a
        // narrow bevel at each rim. The vertical axis is local Y.
        let profile = [
            (0., -0.5),
            (0.39, -0.5),
            (0.5, -0.39),
            (0.5, 0.39),
            (0.39, 0.5),
            (0., 0.5),
        ];
        let ring = |i: usize| {
            let (s, c) = (TAU * i as f32 / 12.).sin_cos();
            profile.map(|(r, y)| [r * c, y, r * s])
        };
        for i in 0..12 {
            let (a, b) = (ring(i), ring((i + 1) % 12));
            for j in 0..5 {
                if j != 0 {
                    add([a[j], b[j], a[j + 1]])?;
                }
                if j != 4 {
                    add([a[j + 1], b[j], b[j + 1]])?;
                }
            }
        }
        return Ok(());
    }
    let rings = sides / 2;
    if shape == 0 || shape == 2 {
        let ring = |i: usize, j: usize| {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            if shape == 2 {
                return [j as f32 - 0.5, c * 0.5, s * 0.5];
            }
            let (r, y) = (PI * j as f32 / rings as f32).sin_cos();
            [r * c * 0.5, y * 0.5, r * s * 0.5]
        };
        for i in 0..sides {
            let next = (i + 1) % sides;
            if shape == 2 {
                for j in 0..2 {
                    add([[j as f32 - 0.5, 0., 0.], ring(i, j), ring(next, j)])?;
                }
            }
            for j in 0..if shape == 2 { 1 } else { rings } {
                let a = ring(i, j);
                let b = ring(next, j);
                let c = ring(next, j + 1);
                let d = ring(i, j + 1);
                if shape == 2 || j > 0 {
                    add([a, b, c])?;
                }
                if shape == 2 || j + 1 < rings {
                    add([a, c, d])?;
                }
            }
        }
        return Ok(());
    }
    let vertices: [Point; 8] = std::array::from_fn(|i| {
        std::array::from_fn(|axis| if i & (1 << axis) == 0 { -0.5 } else { 0.5 })
    });
    let faces: &[[usize; 3]] = match shape {
        1 => &[
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [0, 2, 6],
            [0, 6, 4],
            [1, 3, 7],
            [1, 7, 5],
            [0, 1, 3],
            [0, 3, 2],
            [4, 5, 7],
            [4, 7, 6],
        ],
        3 => &[
            [0, 1, 5],
            [0, 5, 4],
            [0, 4, 6],
            [1, 5, 7],
            [4, 5, 7],
            [4, 7, 6],
            [0, 1, 7],
            [0, 7, 6],
        ],
        4 => &[
            [0, 1, 5],
            [0, 5, 4],
            [0, 1, 3],
            [1, 5, 3],
            [5, 4, 3],
            [4, 0, 3],
        ],
        _ => return Err(INVALID.into()),
    };
    for t in faces {
        add(t.map(|i| vertices[i]))?;
    }
    Ok(())
}
