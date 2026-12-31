//! Pinhole camera and directional shadows for sampled, rigid mesh clips.
//! Inputs use right-handed Y-up world coordinates. No external resources.
use epaint::{Color32, ColorImage};
mod imported;
pub use imported::{transform_normal, ImportedMaterial, Texture, Wrap};
type V = [f32; 3];
pub type Triangle = ([V; 3], [u8; 3]);
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V) -> V {
    let n = dot(a, a).sqrt().max(1e-8);
    a.map(|v| v / n)
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(crate) fn scan(
    [a, b, c]: [V; 3],
    w: usize,
    h: usize,
    mut put: impl FnMut(usize, f32, f32, f32),
) {
    let u = sub(b, a);
    let v = sub(c, a);
    let det = u[0] * v[1] - u[1] * v[0];
    if det.abs() < 1e-6 || !det.is_finite() {
        return;
    }
    let inv = det.recip();
    let span = |i: usize, n| {
        (a[i].min(b[i]).min(c[i]) as usize)..(a[i].max(b[i]).max(c[i]).ceil() as usize).min(n)
    };
    let xs = span(0, w);
    if xs.is_empty() {
        return;
    }
    for y in span(1, h) {
        let dy = y as f32 + 0.5 - a[1];
        for x in xs.clone() {
            let dx = x as f32 + 0.5 - a[0];
            let s = (dx * v[1] - dy * v[0]) * inv;
            let t = (dy * u[0] - dx * u[1]) * inv;
            if s >= -1e-5 && t >= -1e-5 && s + t <= 1.00001 {
                put(y * w + x, a[2] + s * u[2] + t * v[2], s, t);
            }
        }
    }
}
pub fn render(tris: &[Triangle], camera: [f32; 8], sun: V, w: usize, h: usize) -> ColorImage {
    render_media(tris, &[], camera, sun, w, h)
}
pub struct Picture<'a> {
    pub corners: [V; 4],
    pub image: &'a ColorImage,
}
/// Eye, target, forward, screen right and up in the authored Y-up coordinate system.
pub fn camera_axes(camera: [f32; 8]) -> [V; 5] {
    let [cx, cy, cz, tx, ty, tz, _, roll] = camera;
    let eye = [cx, cy, cz];
    let aim = [tx, ty, tz];
    let front = unit(sub(aim, eye));
    let side = unit(cross(front, [0., 1., 0.]));
    let top = cross(side, front);
    let (sn, cs) = roll.to_radians().sin_cos();
    let right = std::array::from_fn(|i| side[i] * cs + top[i] * sn);
    let up = cross(right, front);
    [eye, aim, front, right, up]
}
pub fn render_media(
    tris: &[Triangle],
    pictures: &[Picture<'_>],
    camera: [f32; 8],
    sun: V,
    w: usize,
    h: usize,
) -> ColorImage {
    let [eye, aim, front, right, up] = camera_axes(camera);
    let fov = camera[6];
    let focal = w as f32 * 0.5 / (fov.clamp(15., 120.) * 0.5).to_radians().tan();
    let light = unit(sun);
    let lu = unit(cross(light, [0., 0., 1.]));
    let lv = cross(light, lu);
    let res = if w >= 900 { 1536 } else { 640 };
    let mut map = vec![f32::NEG_INFINITY; res * res];
    let shadow = |p: V| {
        let d = sub(p, aim);
        [
            (0.5 + dot(d, lu) / 24.) * res as f32,
            (0.5 + dot(d, lv) / 24.) * res as f32,
            dot(d, light),
        ]
    };
    for (f, _) in tris {
        scan(f.map(shadow), res, res, |i, z, _, _| map[i] = map[i].max(z));
    }
    let mut out = ColorImage::filled([w, h], Color32::BLACK);
    let pixels = out.pixels_mut();
    let mut depth = vec![0f32; w * h];
    let mut shade = vec![[0f32; 4]; w * h];
    for &(tri, rgb) in tris {
        let [a, b, c] = tri;
        let normal = unit(cross(sub(b, a), sub(c, a)));
        let normal = if dot(normal, sub(eye, a)) < 0. {
            normal.map(|x| -x)
        } else {
            normal
        };
        let diffuse = dot(normal, light).max(0.);
        let ambient = 0.67 + normal[1] * 0.18;
        let color = [
            rgb[0] as f32 * ambient * 0.89 + 6.,
            rgb[1] as f32 * ambient * 0.94 + 5.,
            rgb[2] as f32 * ambient * 1.07 + 10.,
        ];
        let mut poly = [[0.; 3]; 4];
        let mut count = 0;
        for j in 0..3 {
            let p = sub(tri[j], eye);
            let q = sub(tri[(j + 1) % 3], eye);
            let z = dot(front, p);
            let z2 = dot(front, q);
            if z >= 0.1 {
                poly[count] = p;
                count += 1;
            }
            if (z >= 0.1) != (z2 >= 0.1) {
                poly[count] = std::array::from_fn(|i| p[i] + (q[i] - p[i]) * (0.1 - z) / (z2 - z));
                count += 1;
            }
        }
        for k in 2..count {
            let projected = [poly[0], poly[k - 1], poly[k]].map(|p| {
                let inv = dot(front, p).recip();
                [
                    w as f32 * 0.5 + focal * dot(right, p) * inv,
                    h as f32 * 0.5 - focal * dot(up, p) * inv,
                    inv,
                ]
            });
            scan(projected, w, h, |i, z, _, _| {
                if z > depth[i] {
                    depth[i] = z;
                    shade[i] = [color[0], color[1], color[2], diffuse / ambient];
                }
            });
        }
    }
    for y in 0..h {
        let v = (h as f32 * 0.5 - y as f32 - 0.5) / focal;
        for x in 0..w {
            let i = y * w + x;
            let u = (x as f32 + 0.5 - w as f32 * 0.5) / focal;
            let dir: V = std::array::from_fn(|j| front[j] + u * right[j] + v * up[j]);
            let fog = [255., 196., 145.];
            let color: V = if depth[i] == 0. {
                let r = unit(dir);
                let t = (r[1] * 2.1).clamp(0., 1.);
                let glow = (dot(r, light) - 0.935).max(0.) * 15.;
                std::array::from_fn(|j| {
                    fog[j] * (1. - t) + [54., 143., 200.][j] * t + glow * glow * 165.
                })
            } else {
                let z = depth[i].recip();
                let pos = std::array::from_fn(|j| eye[j] + dir[j] * z);
                let [sx, sy, d] = shadow(pos);
                let mut light = 1.;
                if sx > 1. && sy > 1. && sx < (res - 2) as f32 && sy < (res - 2) as f32 {
                    let si = (sy - 0.5) as usize * res + (sx - 0.5) as usize;
                    let bias = 0.047 * (1536. / res as f32) / shade[i][3].max(0.18);
                    for j in [si, si + 1, si + res, si + res + 1] {
                        if map[j] > d + bias {
                            light -= 0.25;
                        }
                    }
                }
                let haze = ((z - 4.) * 0.024).clamp(0., 0.86);
                let mut ao = 1.;
                let step = (w / 240).max(1);
                if x >= step && x + step < w && y >= step && y + step < h {
                    for j in [i - step, i + step, i - step * w, i + step * w] {
                        let d = z - depth[j].recip();
                        if d > 0.018 && d < 0.48 {
                            ao -= 0.065;
                        }
                    }
                }
                std::array::from_fn(|j| {
                    let c = shade[i][j] * (1. + shade[i][3] * light * [0.85, 0.59, 0.32][j]) * ao;
                    c * (1. - haze) + fog[j] * haze
                })
            };
            let edge = 1. - 0.22 * (u * u + v * v);
            let [r, g, b] = color.map(|c| (c * edge) as u8);
            pixels[i] = Color32::from_rgb(r, g, b);
        }
    }
    if !pictures.is_empty() {
        let mut planes: Vec<_> = pictures
            .iter()
            .map(|pic| crate::planes::Plane {
                image: pic.image,
                hit: 0,
                corners: pic.corners.map(|v| {
                    let p = sub(v, eye);
                    let d = dot(front, p);
                    [
                        w as f32 * 0.5 * d + focal * dot(right, p),
                        h as f32 * 0.5 * d - focal * dot(up, p),
                        1.,
                        d,
                    ]
                }),
            })
            .collect();
        crate::planes::draw(&mut planes, &mut out, &mut depth, None);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rigid_view_honors_depth_and_motion() {
        let tri = [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]];
        let behind = tri.map(|[x, y, z]| [x, y, z - 0.3]);
        let draw = |x| {
            render(
                &[(tri, [230, 30, 0]), (behind, [0, 230, 0])],
                [x, 0., 3., x, 0., 0., 50., 0.],
                [-0.3, 0.8, 0.2],
                128,
                72,
            )
        };
        let image = draw(0.);
        let c = image.pixels()[36 * 128 + 64];
        assert!(c.r() > c.g() * 2);
        assert_ne!(c, draw(2.).pixels()[36 * 128 + 64]);
    }
}

/// Scene-local, Y-down projection. Run the inner loop in the optimized raster
/// crate even in debug APKs. Each draw shares depth with the other tracks.
pub struct MeshView {
    pub size: usize,
    pub angles: [f32; 4],
    pub eye: [f32; 2],
    pub offset: [f32; 2],
    pub zoom: f32,
    pub lens: f32,
    pub light: [f32; 4],
}
// World imports generally keep neighbouring faces together. A single cached
// bound per block lets us reject whole buildings before projecting vertices.
const BLOCK: usize = 64;
#[derive(Debug)]
pub struct Blocks(Vec<[V; 2]>);
impl Blocks {
    pub fn build(faces: &[Triangle]) -> Self {
        Self(
            faces
                .chunks(BLOCK)
                .map(|block| {
                    let mut lo = [f32::INFINITY; 3];
                    let mut hi = [f32::NEG_INFINITY; 3];
                    for &(tri, _) in block {
                        for v in tri {
                            for i in 0..3 {
                                lo[i] = lo[i].min(v[i]);
                                hi[i] = hi[i].max(v[i]);
                            }
                        }
                    }
                    [lo, hi]
                })
                .collect(),
        )
    }
}
impl MeshView {
    fn visible(&self, [lo, hi]: [V; 2], rotate: &impl Fn(V) -> V) -> bool {
        // Conservative homogeneous clip test, including boxes crossing the eye.
        let mut common = 31u8;
        for i in 0..8 {
            let [x, y, z] = rotate(std::array::from_fn(|j| {
                if i & (1 << j) == 0 {
                    lo[j]
                } else {
                    hi[j]
                }
            }));
            let d = 1. - self.lens * z;
            let u = (0.5 + self.offset[0]) * d + x * self.zoom;
            let v = (0.5 + self.offset[1]) * d + y * self.zoom;
            let eps = 1e-5 * (1. + d.abs());
            let code = u8::from(d < 0.1 - eps)
                | u8::from(u < -eps) << 1
                | u8::from(v < -eps) << 2
                | u8::from(u > d + eps) << 3
                | u8::from(v > d + eps) << 4;
            common &= code;
            if common == 0 {
                return true;
            }
        }
        false
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_blocks(
        &self,
        faces: &[Triangle],
        blocks: Option<(&Blocks, usize)>,
        transform: Option<[V; 4]>,
        tint: Option<[u8; 3]>,
        hit: u16,
        pixels: &mut [Color32],
        depth: &mut [f32],
        ids: Option<&mut [u16]>,
    ) {
        self.draw_blocks_pattern(
            faces, blocks, transform, tint, None, hit, pixels, depth, ids,
        );
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_blocks_pattern(
        &self,
        faces: &[Triangle],
        blocks: Option<(&Blocks, usize)>,
        transform: Option<[V; 4]>,
        tint: Option<[u8; 3]>,
        pattern: Option<crate::material::Pattern>,
        hit: u16,
        pixels: &mut [Color32],
        depth: &mut [f32],
        ids: Option<&mut [u16]>,
    ) {
        self.draw_blocks_surface(
            faces, blocks, transform, tint, pattern, hit, pixels, depth, ids, None,
        );
    }
    /// Optional RGBA8 emissive mask. RGB is source emission color, A maps
    /// linearly to strength 0..4. Only a depth-winning fragment updates it,
    /// including zeros for a non-emissive occluder. With no mask, emission is
    /// added directly to the regular LDR surface for the legacy finish.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_blocks_surface(
        &self,
        faces: &[Triangle],
        blocks: Option<(&Blocks, usize)>,
        transform: Option<[V; 4]>,
        tint: Option<[u8; 3]>,
        pattern: Option<crate::material::Pattern>,
        hit: u16,
        pixels: &mut [Color32],
        depth: &mut [f32],
        mut ids: Option<&mut [u16]>,
        mut emission: Option<&mut [[u8; 4]]>,
    ) {
        // Smooth shading needs adjacency across the entire part, not individual
        // culling blocks. Bound optional adjacency; leave large meshes usable.
        let pattern = pattern.map(|p| {
            let mut p = p.clean();
            if faces.len() > 65_536 {
                p.smooth = false;
            }
            p
        });
        if pattern.is_some_and(|p| p.smooth) {
            return self.draw_pattern(
                faces, transform, tint, pattern, hit, pixels, depth, ids, emission,
            );
        }
        let Some((blocks, start)) = blocks else {
            return self.draw_pattern(
                faces, transform, tint, pattern, hit, pixels, depth, ids, emission,
            );
        };
        let mut from = 0;
        let mut end = 0;
        while end < faces.len() {
            let index = (start + end) / BLOCK;
            let next = ((index + 1) * BLOCK - start).min(faces.len());
            if !self.visible(blocks.0[index], &|v| self.rotate(v, transform)) {
                if from < end {
                    self.draw_pattern(
                        &faces[from..end],
                        transform,
                        tint,
                        pattern,
                        hit,
                        pixels,
                        depth,
                        ids.as_deref_mut(),
                        emission.as_deref_mut(),
                    );
                }
                from = next;
            }
            end = next;
        }
        if from < end {
            self.draw_pattern(
                &faces[from..end],
                transform,
                tint,
                pattern,
                hit,
                pixels,
                depth,
                ids,
                emission,
            );
        }
    }
    #[inline]
    pub(crate) fn rotate(&self, v: V, transform: Option<[V; 4]>) -> V {
        let [cx, sx, cy, sy] = self.angles;
        let [x, y, z] = if let Some([a, b, c, o]) = transform {
            std::array::from_fn(|i| a[i] * v[0] + b[i] * v[1] + c[i] * v[2] + o[i])
        } else {
            v
        };
        let (y, z) = (cx * y - sx * z, sx * y + cx * z);
        [
            cy * x + sy * z - self.eye[0],
            y - self.eye[1],
            cy * z - sy * x,
        ]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        faces: &[Triangle],
        transform: Option<[V; 4]>,
        tint: Option<[u8; 3]>,
        hit: u16,
        pixels: &mut [Color32],
        depth: &mut [f32],
        ids: Option<&mut [u16]>,
    ) {
        self.draw_pattern(faces, transform, tint, None, hit, pixels, depth, ids, None);
    }
    fn smooth_normals(
        &self,
        faces: &[Triangle],
        transform: Option<[V; 4]>,
    ) -> std::collections::HashMap<[i32; 3], V> {
        let mut map = std::collections::HashMap::<[i32; 3], V>::new();
        for (tri, _) in faces {
            let [a, b, c] = tri.map(|p| self.rotate(p, transform));
            let n = cross(sub(b, a), sub(c, a));
            if dot(n, n) < 1e-16 {
                continue;
            }
            for p in tri {
                let q = p.map(|x| (x * 100_000.).round() as i32);
                let e = map.entry(q).or_insert([0.; 3]);
                for j in 0..3 {
                    e[j] += n[j];
                }
            }
        }
        map
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_pattern(
        &self,
        faces: &[Triangle],
        transform: Option<[V; 4]>,
        tint: Option<[u8; 3]>,
        pattern: Option<crate::material::Pattern>,
        hit: u16,
        pixels: &mut [Color32],
        depth: &mut [f32],
        mut ids: Option<&mut [u16]>,
        mut emission: Option<&mut [[u8; 4]]>,
    ) {
        let n = self.size;
        let [lx, ly, lz, intensity] = self.light;
        let advanced = pattern.is_some_and(|p| p.surface.active());
        let emit = pattern.map_or([0; 4], |p| p.surface.emission_pixel());
        let direct_emission = emission.is_none();
        let smooth = pattern.is_some_and(|p| p.smooth) && faces.len() <= 65_536;
        let normals = smooth.then(|| self.smooth_normals(faces, transform));
        for &(face, rgb) in faces {
            let rotated = face.map(|v| self.rotate(v, transform));
            // Clip at the near plane instead of dropping a wall when only one
            // vertex is behind the moving camera. At most two triangles remain.
            let inside = rotated.map(|v| 1. - self.lens * v[2] >= 0.1);
            if !inside.iter().any(|&b| b) {
                continue;
            }
            let mut polygon = [rotated[0], rotated[1], rotated[2], [0.; 3]];
            let mut source = [face[0], face[1], face[2], [0.; 3]];
            let mut smooth_source = [[0.; 3]; 4];
            if let Some(normals) = &normals {
                let face_normal = unit(cross(
                    sub(rotated[1], rotated[0]),
                    sub(rotated[2], rotated[0]),
                ));
                for j in 0..3 {
                    let key = face[j].map(|x| (x * 100_000.).round() as i32);
                    let n = normals.get(&key).copied().unwrap_or(face_normal);
                    smooth_source[j] = if dot(n, n) < 1e-16 {
                        face_normal
                    } else {
                        unit(n)
                    };
                }
            }
            let base_normals = smooth_source;
            let axis = pattern.map(|_| {
                let n = cross(sub(face[1], face[0]), sub(face[2], face[0]));
                (0..3)
                    .max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs()))
                    .unwrap_or(2)
            });
            let basis = axis
                .filter(|_| advanced)
                .map(|axis| crate::material::tangent_basis(face, rotated, axis));
            let mut count = 3;
            if !inside.iter().all(|&b| b) {
                count = 0;
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    if inside[i] {
                        polygon[count] = rotated[i];
                        source[count] = face[i];
                        smooth_source[count] = base_normals[i];
                        count += 1;
                    }
                    if inside[i] != inside[j] {
                        let a = rotated[i];
                        let b = rotated[j];
                        let t = (0.9 / self.lens - a[2]) / (b[2] - a[2]);
                        polygon[count] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
                        source[count] =
                            std::array::from_fn(|k| face[i][k] + (face[j][k] - face[i][k]) * t);
                        smooth_source[count] = std::array::from_fn(|k| {
                            base_normals[i][k] + (base_normals[j][k] - base_normals[i][k]) * t
                        });
                        count += 1;
                    }
                }
            }
            let mut color = None;
            for i in 2..count {
                let projected = [polygon[0], polygon[i - 1], polygon[i]].map(|[x, y, z]| {
                    let q = 1. / (1. - self.lens * z).max(0.1);
                    [
                        (0.5 + self.offset[0] + x * q * self.zoom) * n as f32,
                        (0.5 + self.offset[1] + y * q * self.zoom) * n as f32,
                        if self.lens == 0. { z } else { q },
                    ]
                });
                // Most details of a distant map miss all sample centers. Defer
                // normal calculation and shading until a pixel passes depth.
                let local = [source[0], source[i - 1], source[i]];
                let view_pos = [polygon[0], polygon[i - 1], polygon[i]];
                let normal = [smooth_source[0], smooth_source[i - 1], smooth_source[i]];
                let q = if self.lens == 0. {
                    [1.; 3]
                } else {
                    projected.map(|p| p[2])
                };
                scan(projected, n, n, |i, z, s, t| {
                    if z <= depth[i] || !z.is_finite() {
                        return;
                    }
                    let pixel = *color.get_or_insert_with(|| {
                        let [a, b, c] = rotated;
                        let normal = cross(sub(b, a), sub(c, a));
                        let len = dot(normal, normal).sqrt();
                        if !len.is_finite() || len < 1e-10 {
                            return None;
                        }
                        let light =
                            0.44 + intensity * 0.65 * (dot([lx, ly, lz], normal) / len).abs();
                        let [r, g, b] = tint.unwrap_or(rgb).map(|c| (c as f32 * light) as u8);
                        Some(Color32::from_rgb(r, g, b))
                    });
                    if let Some(mut pixel) = pixel {
                        if let (Some(pattern), Some(axis)) = (pattern, axis) {
                            // Perspective-correct source-local interpolation,
                            // including vertices generated by near-plane clips.
                            let w = [(1. - s - t) * q[0], s * q[1], t * q[2]];
                            let denom = w.iter().sum::<f32>().max(1e-8);
                            let local = std::array::from_fn(|j| {
                                (local[0][j] * w[0] + local[1][j] * w[1] + local[2][j] * w[2])
                                    / denom
                            });
                            if let Some(basis) = basis {
                                let normal = if smooth {
                                    unit(std::array::from_fn(|j| {
                                        (normal[0][j] * w[0]
                                            + normal[1][j] * w[1]
                                            + normal[2][j] * w[2])
                                            / denom
                                    }))
                                } else {
                                    basis.normal
                                };
                                let view = if self.lens.abs() < 1e-6 {
                                    [0., 0., 1.]
                                } else {
                                    let p = std::array::from_fn::<_, 3, _>(|j| {
                                        (view_pos[0][j] * w[0]
                                            + view_pos[1][j] * w[1]
                                            + view_pos[2][j] * w[2])
                                            / denom
                                    });
                                    unit([-p[0], -p[1], self.lens.recip() - p[2]])
                                };
                                let [r, g, b] = pattern.shade(
                                    local,
                                    axis,
                                    normal,
                                    basis,
                                    [lx, ly, lz],
                                    intensity,
                                    view,
                                    tint.unwrap_or(rgb),
                                    direct_emission,
                                );
                                pixel = Color32::from_rgb(r, g, b);
                            } else {
                                let gain = pattern.gain(local, axis);
                                if smooth {
                                    let n = unit(std::array::from_fn(|j| {
                                        (normal[0][j] * w[0]
                                            + normal[1][j] * w[1]
                                            + normal[2][j] * w[2])
                                            / denom
                                    }));
                                    let lighting =
                                        0.44 + intensity * 0.65 * dot([lx, ly, lz], n).abs();
                                    let [r, g, b] =
                                        tint.unwrap_or(rgb).map(|x| (x as f32 * lighting) as u8);
                                    pixel = Color32::from_rgb(r, g, b);
                                }
                                let [r, g, b, _] = pixel.to_array();
                                pixel = Color32::from_rgb(
                                    (r as f32 * gain) as u8,
                                    (g as f32 * gain) as u8,
                                    (b as f32 * gain) as u8,
                                );
                            }
                        }
                        pixels[i] = pixel;
                        depth[i] = z;
                        if let Some(mask) = emission.as_deref_mut() {
                            if let Some(out) = mask.get_mut(i) {
                                *out = emit;
                            }
                        }
                        if let Some(map) = ids.as_deref_mut() {
                            map[i] = hit;
                        }
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    #[test]
    fn blocks_match_unculled_with_near_plane_and_partial_blocks() {
        let view = MeshView {
            size: 64,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 1.,
            light: [0., 0., 1., 1.],
        };
        let mut faces = vec![([[2., 0., 0.], [3., 0., 0.], [2., 1., 0.]], [0, 255, 0]); 400];
        faces[209] = (
            [[-0.2, 0.15, 0.], [0.2, 0.15, 0.], [0., -0.3, 1.2]],
            [255, 0, 0],
        );
        let blocks = Blocks::build(&faces);
        let draw = |b| {
            let mut pixels = vec![Color32::TRANSPARENT; 4096];
            view.draw_blocks(
                &faces[29..380],
                b,
                None,
                None,
                0,
                &mut pixels,
                &mut vec![f32::NEG_INFINITY; 4096],
                None,
            );
            pixels
        };
        let result = draw(Some((&blocks, 29)));
        assert!(result[32 * 64 + 32].r() > 80);
        assert_eq!(result, draw(None));
        assert!(!view.visible(blocks.0[0], &|v| v));
        assert!(view.visible(blocks.0[3], &|v| v));
    }
}
