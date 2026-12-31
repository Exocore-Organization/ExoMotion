//! Optional bounded screen-space lighting for native editable mesh scenes.
//! Uses an orthographic directional shadow map built from the actual transformed
//! triangles, the existing camera depth buffer, and an alpha-preserving grade.
//! No assets, shader compiler, GPU dependency, or geometry duplication.
use crate::world::{scan, MeshView, Triangle};
use epaint::Color32;

type Point = [f32; 3];

#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    pub shadow: f32,
    pub occlusion: f32,
    pub softness: f32,
    pub haze: f32,
    pub warmth: f32,
    pub vignette: f32,
}
impl Settings {
    fn clean(self) -> Self {
        let clamp = |v: f32, lo: f32, hi: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                0.
            }
        };
        Self {
            shadow: clamp(self.shadow, 0., 1.),
            occlusion: clamp(self.occlusion, 0., 1.),
            softness: clamp(self.softness, 0., 1.),
            haze: clamp(self.haze, 0., 1.),
            warmth: clamp(self.warmth, -1., 1.),
            vignette: clamp(self.vignette, 0., 1.),
        }
    }
}

pub struct Mesh<'a> {
    pub triangles: &'a [Triangle],
    pub transform: Option<[Point; 4]>,
}

fn dot(a: Point, b: Point) -> f32 {
    a.iter().zip(b).map(|(&v, b)| v * b).sum()
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: Point) -> Point {
    let len = dot(a, a).sqrt().max(1e-8);
    a.map(|v| v / len)
}

struct ShadowMap {
    right: Point,
    up: Point,
    light: Point,
    min: [f32; 2],
    step: f32,
    size: usize,
    depth: Vec<f32>,
}
impl ShadowMap {
    fn build(view: &MeshView, meshes: &[Mesh<'_>]) -> Option<Self> {
        let light = unit([view.light[0], view.light[1], view.light[2]]);
        let right = unit(cross(
            light,
            if light[1].abs() < 0.95 {
                [0., 1., 0.]
            } else {
                [1., 0., 0.]
            },
        ));
        let up = cross(light, right);
        let project = |p: Point| [dot(right, p), dot(up, p), dot(light, p)];
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        let mut count = 0usize;
        // No scene-sized copy. Light axes are shared with the existing rasterizer.
        for mesh in meshes {
            count = count.saturating_add(mesh.triangles.len());
            for (tri, _) in mesh.triangles {
                for &p in tri {
                    let v = project(view.rotate(p, mesh.transform));
                    if v.iter().any(|x| !x.is_finite()) {
                        continue;
                    }
                    for axis in 0..2 {
                        min[axis] = min[axis].min(v[axis]);
                        max[axis] = max[axis].max(v[axis]);
                    }
                }
            }
        }
        let span = (max[0] - min[0]).max(max[1] - min[1]);
        if count == 0 || !span.is_finite() || span < 1e-6 {
            return None;
        }
        // Adaptive fixed allocation: at most 512² f32 (one MiB), downsampling
        // large scenes rather than imposing new mesh import limits.
        let size = if count > 100_000 {
            128
        } else if count > 20_000 {
            256
        } else {
            view.size.clamp(128, 512)
        };
        let step = span / (size as f32 - 4.);
        min = min.map(|x| x - 2. * step);
        let mut out = Self {
            right,
            up,
            light,
            min,
            step,
            size,
            depth: vec![f32::NEG_INFINITY; size * size],
        };
        for mesh in meshes {
            for (tri, _) in mesh.triangles {
                let p = tri.map(|v| out.project(view.rotate(v, mesh.transform)));
                if p.iter().flatten().all(|v| v.is_finite()) {
                    scan(p, size, size, |i, z, _, _| {
                        out.depth[i] = out.depth[i].max(z)
                    });
                }
            }
        }
        Some(out)
    }
    fn project(&self, p: Point) -> Point {
        [
            (dot(self.right, p) - self.min[0]) / self.step,
            (dot(self.up, p) - self.min[1]) / self.step,
            dot(self.light, p),
        ]
    }
    fn strength(&self, p: Point, softness: f32) -> f32 {
        let [u, v, d] = self.project(p);
        if !u.is_finite()
            || !v.is_finite()
            || u < 1.
            || v < 1.
            || u >= self.size as f32 - 1.
            || v >= self.size as f32 - 1.
        {
            return 0.;
        }
        let x = (u - 0.5) as usize;
        let y = (v - 0.5) as usize;
        let i = y * self.size + x;
        let bias = self.step * 1.35 + 0.0005;
        // Adapted from upstream model.frag.glsl 3x3 PCF shadow sampling,
        // Apache-2.0; see third_party/nocodehack-animation-engine.
        if softness > 0. {
            let spread = (1. + softness * 3.5).round() as isize;
            let mut sum = 0.;
            for sy in -1..=1 {
                for sx in -1..=1 {
                    let x = (x as isize + sx * spread).clamp(0, self.size as isize - 1) as usize;
                    let y = (y as isize + sy * spread).clamp(0, self.size as isize - 1) as usize;
                    sum += if self.depth[y * self.size + x] > d + bias {
                        1.
                    } else {
                        0.
                    };
                }
            }
            return sum / 9.;
        }
        [i, i + 1, i + self.size, i + self.size + 1]
            .into_iter()
            .filter(|&j| self.depth[j] > d + bias)
            .count() as f32
            / 4.
    }
}

fn camera_z(view: &MeshView, z: f32) -> f32 {
    if view.lens.abs() < 0.00001 {
        z
    } else {
        (1. - 1. / z.max(0.00001)) / view.lens
    }
}
fn camera_point(view: &MeshView, x: usize, y: usize, z: f32) -> Point {
    let n = view.size as f32;
    let q = if view.lens.abs() < 0.00001 {
        1.
    } else {
        z.max(0.00001)
    };
    let [ox, oy] = view.offset;
    [
        ((x as f32 + 0.5) / n - 0.5 - ox) / (q * view.zoom),
        ((y as f32 + 0.5) / n - 0.5 - oy) / (q * view.zoom),
        camera_z(view, z),
    ]
}
fn channel(v: f32) -> u8 {
    v.round().clamp(0., 255.) as u8
}

/// Apply mesh cast shadows before transparent planes are composited. Existing
/// planes retain their precise occlusion and alpha, and are not shadow casters.
pub fn light_meshes(
    view: &MeshView,
    meshes: &[Mesh<'_>],
    pixels: &mut [Color32],
    depth: &[f32],
    settings: Settings,
) {
    let s = settings.clean();
    if s.shadow == 0. && s.occlusion == 0. {
        return;
    }
    let shadow = if s.shadow > 0. {
        ShadowMap::build(view, meshes)
    } else {
        None
    };
    let n = view.size;
    let stride = (n / 320).max(1);
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if !depth[i].is_finite() || pixels[i].a() == 0 {
                continue;
            }
            let p = camera_point(view, x, y, depth[i]);
            let cast = shadow.as_ref().map_or(0., |m| m.strength(p, s.softness));
            let mut ao = 0.;
            if s.occlusion > 0. && x >= stride && y >= stride && x + stride < n && y + stride < n {
                for j in [i - stride, i + stride, i - stride * n, i + stride * n] {
                    if !depth[j].is_finite() {
                        continue;
                    }
                    let delta = camera_z(view, depth[j]) - p[2];
                    if delta > 0.004 && delta < 0.16 {
                        ao += (1. - delta / 0.16) * 0.25;
                    }
                }
            }
            let gain = (1. - cast * s.shadow * 0.58) * (1. - ao * s.occlusion * 0.48);
            let [r, g, b, a] = pixels[i].to_array();
            pixels[i] = Color32::from_rgba_premultiplied(
                channel(r as f32 * gain),
                channel(g as f32 * gain),
                channel(b as f32 * gain),
                a,
            );
        }
    }
}
/// Camera-relative haze and color grade on the same composited scene. Fully
/// transparent pixels stay untouched, and color channels remain premultiplied.
pub fn grade(view: &MeshView, pixels: &mut [Color32], depth: &[f32], settings: Settings) {
    let s = settings.clean();
    if s.haze == 0. && s.warmth == 0. && s.vignette == 0. {
        return;
    }
    let n = view.size;
    let nf = n as f32;
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let [r, g, b, a] = pixel.to_array();
        if a == 0 || !depth[i].is_finite() {
            continue;
        }
        let z = camera_z(view, depth[i]);
        let fog = ((0.1 - z) * 0.7).clamp(0., 0.85) * s.haze;
        let x = ((i % n) as f32 + 0.5) / nf * 2. - 1.;
        let y = ((i / n) as f32 + 0.5) / nf * 2. - 1.;
        let vignette = 1. - ((x * x + y * y) * 0.45).clamp(0., 1.) * s.vignette * 0.45;
        let alpha = a as f32 / 255.;
        let fog_color = [
            198. + s.warmth * 32.,
            207. + s.warmth * 7.,
            221. - s.warmth * 32.,
        ];
        let gain = [
            1. + s.warmth * 0.13,
            1. + s.warmth * 0.025,
            1. - s.warmth * 0.16,
        ];
        let rgb = [r, g, b].map(|v| v as f32);
        let rgb: [u8; 3] = std::array::from_fn(|j| {
            channel(((rgb[j] * gain[j]) * (1. - fog) + fog_color[j] * alpha * fog) * vignette)
                .min(a)
        });
        *pixel = Color32::from_rgba_premultiplied(rgb[0], rgb[1], rgb[2], a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> MeshView {
        MeshView {
            size: 160,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 0.,
            light: [0.4, -0.3, 0.866, 1.],
        }
    }
    #[test]
    fn cast_shadow_changes_actual_receiver_and_grade_preserves_alpha() {
        let view = view();
        let floor = [
            (
                [
                    [-0.45, -0.45, -0.2],
                    [0.45, -0.45, -0.2],
                    [0.45, 0.45, -0.2],
                ],
                [200; 3],
            ),
            (
                [
                    [-0.45, -0.45, -0.2],
                    [0.45, 0.45, -0.2],
                    [-0.45, 0.45, -0.2],
                ],
                [200; 3],
            ),
        ];
        let card = [
            (
                [[-0.15, -0.15, 0.2], [0.15, -0.15, 0.2], [0.15, 0.15, 0.2]],
                [240, 90, 50],
            ),
            (
                [[-0.15, -0.15, 0.2], [0.15, 0.15, 0.2], [-0.15, 0.15, 0.2]],
                [240, 90, 50],
            ),
        ];
        let meshes = [
            Mesh {
                triangles: &floor,
                transform: None,
            },
            Mesh {
                triangles: &card,
                transform: None,
            },
        ];
        let n = view.size;
        let mut pixels = vec![Color32::TRANSPARENT; n * n];
        let mut depth = vec![f32::NEG_INFINITY; n * n];
        for (i, m) in meshes.iter().enumerate() {
            view.draw(
                m.triangles,
                m.transform,
                None,
                i as u16,
                &mut pixels,
                &mut depth,
                None,
            );
        }
        let original = pixels.clone();
        light_meshes(
            &view,
            &meshes,
            &mut pixels,
            &depth,
            Settings {
                shadow: 1.,
                ..Default::default()
            },
        );
        let receiver = pixels
            .iter()
            .zip(&original)
            .zip(&depth)
            .filter(|((a, b), z)| (**z + 0.2).abs() < 0.01 && a.r() < b.r())
            .count();
        assert!(receiver > 50, "receiver pixels darkened = {receiver}");
        let mut soft = original.clone();
        light_meshes(
            &view,
            &meshes,
            &mut soft,
            &depth,
            Settings {
                shadow: 1.,
                softness: 0.9,
                ..Default::default()
            },
        );
        assert!(
            pixels.iter().zip(&soft).filter(|(a, b)| a != b).count() > 20,
            "soft PCF should change actual penumbra pixels"
        );
        assert_eq!(pixels[0], Color32::TRANSPARENT);
        let lit = pixels.clone();
        grade(
            &view,
            &mut pixels,
            &depth,
            Settings {
                warmth: 0.5,
                haze: 0.5,
                vignette: 0.5,
                ..Default::default()
            },
        );
        assert!(pixels.iter().zip(&lit).any(|(a, b)| a != b));
        assert!(pixels.iter().zip(&original).all(|(a, b)| a.a() == b.a()));
    }
}

/// A localized, colored practical fill in camera coordinates. Approximate
/// surface facing from the existing camera-depth buffer; no point-light
/// shadow map or new material textures. Bounded per-pixel work.
pub fn practical_light(
    view: &MeshView,
    pixels: &mut [Color32],
    depth: &[f32],
    position: [f32; 3],
    color: [u8; 3],
    radius: f32,
    power: f32,
) {
    if !position.iter().all(|x| x.is_finite())
        || !(0.02..=5.).contains(&radius)
        || !(0.0..=2.0).contains(&power)
        || power <= 0.
    {
        return;
    }
    let n = view.size;
    let color = color.map(|c| c as f32 / 255.);
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let [r, g, b, a] = pixels[i].to_array();
            if a == 0 || !depth[i].is_finite() {
                continue;
            }
            let p = camera_point(view, x, y, depth[i]);
            let delta = std::array::from_fn::<_, 3, _>(|j| position[j] - p[j]);
            let dist = dot(delta, delta).sqrt();
            if !dist.is_finite() || dist >= radius {
                continue;
            }
            let mut facing = 0.65;
            if x + 1 < n && y + 1 < n && depth[i + 1].is_finite() && depth[i + n].is_finite() {
                let pr = camera_point(view, x + 1, y, depth[i + 1]);
                let pd = camera_point(view, x, y + 1, depth[i + n]);
                if (pr[2] - p[2]).abs() < 0.06 && (pd[2] - p[2]).abs() < 0.06 {
                    let u = std::array::from_fn(|j| pr[j] - p[j]);
                    let v = std::array::from_fn(|j| pd[j] - p[j]);
                    let mut normal = unit(cross(u, v));
                    if normal[2] < 0. {
                        normal = normal.map(|v| -v);
                    }
                    facing = 0.35 + 0.65 * dot(normal, unit(delta)).max(0.);
                }
            }
            let attenuation = (1. - dist / radius).powi(2) * power * facing;
            let rgb = [r, g, b];
            let alpha = a as f32 / 255.;
            let out: [u8; 3] = std::array::from_fn(|j| {
                channel(
                    rgb[j] as f32 * (1. + color[j] * attenuation * 0.68)
                        + 16. * alpha * color[j] * attenuation,
                )
                .min(a)
            });
            pixels[i] = Color32::from_rgba_premultiplied(out[0], out[1], out[2], a);
        }
    }
}

#[cfg(test)]
mod practical_tests {
    use super::*;
    #[test]
    fn local_amber_light_changes_nearby_pixels_only() {
        let view = MeshView {
            size: 80,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 0.,
            light: [0., 0., 1., 1.],
        };
        let mut pixels = vec![Color32::from_rgb(90, 90, 90); 6400];
        let depth = vec![0.; 6400];
        practical_light(
            &view,
            &mut pixels,
            &depth,
            [0., 0., 0.1],
            [255, 120, 20],
            0.25,
            2.,
        );
        let center = pixels[40 * 80 + 40];
        assert!(center.r() > center.g() && center.g() > center.b() && center.r() > 110);
        assert_eq!(pixels[0], Color32::from_rgb(90, 90, 90));
        let mut transparent = vec![Color32::TRANSPARENT; 6400];
        practical_light(
            &view,
            &mut transparent,
            &depth,
            [0., 0., 0.1],
            [255, 120, 20],
            0.25,
            2.,
        );
        assert!(transparent.iter().all(|p| p.a() == 0));
    }
}
