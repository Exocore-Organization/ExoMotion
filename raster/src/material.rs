//! Deterministic object-local procedural surface shading. No external maps or
//! texture allocations; detail follows the animated/rotated mesh.
//
// Selected lighting equations adapted from NoCodeHack/animation-engine,
// engine/renderer/shaders/model.frag.glsl and common.glsl (Apache-2.0).
// See repository NOTICE and LICENSE attribution. The CPU raster path retains
// the original mesh geometry and native depth/animation model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wood,
    Fabric,
    Plaster,
    Stone,
    Grass,
    Water,
    Noise,
}
#[derive(Debug, Clone, Copy)]
pub struct Pattern {
    pub kind: Kind,
    pub scale: f32,
    pub amount: f32,
    pub smooth: bool,
    pub surface: Surface,
    pub time: f32,
}
/// Optional per-fragment surface channels. All effect strengths default to
/// zero; roughness and colors alone never alter a legacy material.
#[derive(Debug, Clone, Copy)]
pub struct Surface {
    pub normal: f32,
    pub roughness: f32,
    pub roughness_noise: f32,
    pub specular: f32,
    pub rim: f32,
    pub rim_color: [u8; 3],
    pub scatter: f32,
    pub scatter_color: [u8; 3],
    pub caustics: f32,
    pub emission: f32,
    pub emission_color: [u8; 3],
}
impl Default for Surface {
    fn default() -> Self {
        Self {
            normal: 0.,
            roughness: 0.5,
            roughness_noise: 0.,
            specular: 0.,
            rim: 0.,
            rim_color: [199, 218, 255],
            scatter: 0.,
            scatter_color: [255, 122, 98],
            caustics: 0.,
            emission: 0.,
            emission_color: [255, 183, 86],
        }
    }
}
impl Surface {
    fn clean(self) -> Self {
        let finite = |v: f32, fallback: f32, hi: f32| {
            if v.is_finite() {
                v.clamp(0., hi)
            } else {
                fallback
            }
        };
        Self {
            normal: finite(self.normal, 0., 1.),
            roughness: finite(self.roughness, 0.5, 1.),
            roughness_noise: finite(self.roughness_noise, 0., 1.),
            specular: finite(self.specular, 0., 1.),
            rim: finite(self.rim, 0., 1.),
            scatter: finite(self.scatter, 0., 1.),
            caustics: finite(self.caustics, 0., 1.),
            emission: finite(self.emission, 0., 4.),
            ..self
        }
    }
    pub(crate) fn active(self) -> bool {
        self.normal > 0.
            || self.specular > 0.
            || self.rim > 0.
            || self.scatter > 0.
            || self.caustics > 0.
            || self.emission > 0.
    }
    pub(crate) fn emission_pixel(self) -> [u8; 4] {
        if self.emission <= 0. {
            return [0; 4];
        }
        let [r, g, b] = self.emission_color;
        [r, g, b, (self.emission * 63.75).round() as u8]
    }
}

type V = [f32; 3];
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> V {
    let n = dot(a, a).sqrt().max(1e-8);
    a.map(|v| v / n)
}
fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let u = ((x - lo) / (hi - lo).max(1e-6)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}
/// A normal/tangent basis in the actual view space, not screen UVs.
#[derive(Clone, Copy)]
pub(crate) struct Basis {
    pub normal: V,
    pub tangent: V,
    pub bitangent: V,
}
pub(crate) fn tangent_basis(source: [V; 3], view: [V; 3], axis: usize) -> Basis {
    let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
    let a = source[0];
    let b = source[1];
    let c = source[2];
    let [du1, dv1, du2, dv2] = [b[u] - a[u], b[v] - a[v], c[u] - a[u], c[v] - a[v]];
    let e = std::array::from_fn(|i| view[1][i] - view[0][i]);
    let f = std::array::from_fn(|i| view[2][i] - view[0][i]);
    let n = unit(cross(e, f));
    let det = du1 * dv2 - dv1 * du2;
    if !det.is_finite() || det.abs() < 1e-9 {
        let tangent = unit(e);
        return Basis {
            normal: n,
            tangent,
            bitangent: unit(cross(n, tangent)),
        };
    }
    let t = unit(std::array::from_fn(|i| (e[i] * dv2 - f[i] * dv1) / det));
    let b = unit(std::array::from_fn(|i| (f[i] * du1 - e[i] * du2) / det));
    Basis {
        normal: n,
        tangent: t,
        bitangent: b,
    }
}
fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let a = x - x.floor();
    let b = y - y.floor();
    let a = a * a * (3. - 2. * a);
    let b = b * b * (3. - 2. * b);
    mix(
        mix(hash(ix, iy), hash(ix + 1, iy), a),
        mix(hash(ix, iy + 1), hash(ix + 1, iy + 1), a),
        b,
    )
}
impl Pattern {
    pub(crate) fn clean(mut self) -> Self {
        self.scale = if self.scale.is_finite() {
            self.scale.clamp(0.5, 64.)
        } else {
            8.
        };
        self.amount = if self.amount.is_finite() {
            self.amount.clamp(0., 1.)
        } else {
            0.
        };
        self.time = if self.time.is_finite() {
            self.time.rem_euclid(4096.)
        } else {
            0.
        };
        self.surface = self.surface.clean();
        self
    }
    // Height field aligned to the same source-local projection as albedo.
    // Use bounded analytic waves and smoothed lattice noise rather than an
    // allocated image; the derivatives produce a real per-fragment normal.
    fn height(self, u: f32, v: f32) -> f32 {
        let n = noise(u * 3., v * 3.);
        match self.kind {
            Kind::Wood => 0.45 * ((v * 22. + noise(u * 0.6, v * 3.) * 3.5).sin()) + 0.15 * n,
            Kind::Fabric => 0.28 * ((u * 36.).sin() * (v * 36.).sin()) + 0.1 * n,
            Kind::Stone => {
                let shift = if (v.floor() as i32) & 1 == 0 { 0. } else { 0.5 };
                let x = (u + shift).rem_euclid(1.);
                let y = v.rem_euclid(1.);
                let edge = x.min(1. - x).min(y.min(1. - y));
                0.5 * smoothstep(0.01, 0.09, edge) + 0.16 * n
            }
            Kind::Water => {
                0.38 * (v * 12. + noise(u * 2., v * 2.) * 2.2 + self.time * 1.45).sin()
                    + 0.2 * (u * 8. - v * 3. - self.time * 0.8).sin()
            }
            Kind::Grass => 0.35 * n + 0.15 * noise(u * 8., v * 8.),
            Kind::Plaster | Kind::Noise => 0.38 * n + 0.12 * noise(u * 9., v * 9.),
        }
    }
    /// Actual view-space lighting. This preserves double-sided legacy diffuse
    /// behavior while optional directional highlight/rim/scattering terms use
    /// the camera-facing perturbed or interpolated normal.
    pub(crate) fn shade(
        self,
        source: V,
        axis: usize,
        mut n: V,
        basis: Basis,
        light: V,
        intensity: f32,
        view: V,
        rgb: [u8; 3],
        direct_emission: bool,
    ) -> [u8; 3] {
        let mat = self.surface;
        let u = source[(axis + 1) % 3] * self.scale;
        let v = source[(axis + 2) % 3] * self.scale;
        if dot(n, view) < 0. {
            n = n.map(|x| -x);
        }
        if mat.normal > 0. {
            let d = 0.015;
            let gx = (self.height(u + d, v) - self.height(u - d, v)) / (2. * d);
            let gy = (self.height(u, v + d) - self.height(u, v - d)) / (2. * d);
            let tangent = unit(std::array::from_fn(|i| {
                basis.tangent[i] - n[i] * dot(n, basis.tangent)
            }));
            let cross_b = unit(cross(n, tangent));
            let sign = if dot(cross_b, basis.bitangent) < 0. {
                -1.
            } else {
                1.
            };
            let strength = mat.normal * 0.24;
            n = unit(std::array::from_fn(|i| {
                n[i] - tangent[i] * (gx * strength).clamp(-1.5, 1.5)
                    - cross_b[i] * (gy * strength * sign).clamp(-1.5, 1.5)
            }));
        }
        let gain = self.gain(source, axis);
        // Existing light intensity and face response (without changing map-free
        // legacy output). Tint/normal calculations remain in linear view axes.
        let diffuse = 0.44 + intensity * 0.65 * dot(light, n).abs();
        let mut col = rgb.map(|c| f32::from(((c as f32 * diffuse) as u8 as f32 * gain) as u8));
        let l = unit(light);
        let nv = dot(n, view).clamp(0., 1.);
        let nl = dot(n, l).clamp(-1., 1.);
        if mat.specular > 0. {
            let rough = (mat.roughness + (noise(u * 2.3, v * 2.3) - 0.5) * mat.roughness_noise)
                .clamp(0.035, 1.);
            // Upstream Blinn half-vector highlight uses exponent 46. At 0.5
            // roughness this bounded lobe gives the same exponent; broader
            // highlight as roughness rises, narrower as it drops.
            let exponent = 4. + 168. * (1. - rough).powi(2);
            let half = unit(std::array::from_fn(|i| view[i] + l[i]));
            let high = dot(half, n).clamp(0., 1.).powf(exponent);
            let power = high
                * mat.specular
                * (0.30 + 0.70 * (1. - rough))
                * intensity.clamp(0., 2.)
                * nl.max(0.);
            for i in 0..3 {
                col[i] += power * [255., 241., 216.][i];
            }
        }
        if mat.rim > 0. {
            // Native port of upstream view-dependent side key and edge mask.
            // MeshView is Y-down; upstream world is Y-up.
            let side = unit(std::array::from_fn(|i| {
                l[i] - view[i] * dot(l, view) + if i == 1 { -0.001 } else { 0. }
            }));
            let sweep = dot(n, side);
            let kicker = smoothstep(0.04, 0.55, -sweep - 0.26 * n[1]);
            let line = kicker * (1. - smoothstep(0.31, 0.47, nv));
            let edge =
                (1. - smoothstep(0.08, 0.38, nv)) * smoothstep(-0.46, 0.63, nl - 0.17 * n[1]);
            // The Fresnel term supplements the directed upstream edge so the
            // rim stays visible on both lit and unlit sides of a silhouette.
            let weight =
                mat.rim * (0.55 * line + 0.23 * edge + 0.22 * (1. - nv).powi(3)).clamp(0., 0.9);
            for i in 0..3 {
                col[i] = mix(col[i], mat.rim_color[i] as f32, weight);
            }
        }
        if mat.scatter > 0. {
            // Approximate wrapped diffuse and tinted backlighting. Not a
            // thickness measurement or true volume transport/skin simulation.
            let wrapped = ((nl + 0.55) / 1.55).clamp(0., 1.);
            let spread = ((wrapped - nl.max(0.)).max(0.) * 0.68
                + (-nl).max(0.) * (0.18 + 0.32 * (1. - nv)))
                * mat.scatter
                * intensity.clamp(0., 1.);
            for i in 0..3 {
                col[i] += mat.scatter_color[i] as f32 * spread;
            }
        }
        if mat.caustics > 0. {
            // Animated analytic waterline field (a projected caustic-style
            // light approximation). Source-local UV projection plus normal
            // response ensures the bright caustic pattern follows geometry.
            let p = self.time * 1.4;
            let a = (u * 9.1 + 1.5 * (v * 3.4 + p).sin() + p).sin().abs();
            let b = (v * 10.4 + 1.8 * (u * 2.8 - p * 0.8).sin() - p * 0.7)
                .sin()
                .abs();
            let c = ((u + v) * 6.8 + (u * 2.1 - v * 1.7 + p).sin()).sin().abs();
            let web = 1. - smoothstep(0.02, 0.23, a.min(b).min(c));
            let strength = mat.caustics * web * (0.16 + 0.44 * nl.max(0.)) * (0.45 + 0.55 * nv);
            for i in 0..3 {
                col[i] += strength * [116., 224., 255.][i];
            }
        }
        if direct_emission && mat.emission > 0. {
            for i in 0..3 {
                col[i] += mat.emission_color[i] as f32 * mat.emission;
            }
        }
        col.map(|v| v.clamp(0., 255.) as u8)
    }
    /// Project source-local vertices along the dominant face axis (no artist
    /// UV required). This is procedural albedo only, not a PBR material.
    pub(crate) fn gain(self, p: [f32; 3], axis: usize) -> f32 {
        let scale = if self.scale.is_finite() {
            self.scale.clamp(0.5, 64.)
        } else {
            8.
        };
        let amount = if self.amount.is_finite() {
            self.amount.clamp(0., 1.)
        } else {
            0.
        };
        if amount == 0. {
            return 1.;
        }
        let u = p[(axis + 1) % 3] * scale;
        let v = p[(axis + 2) % 3] * scale;
        let n = noise(u * 3., v * 3.);
        let detail = match self.kind {
            Kind::Wood => {
                let grain = (v * 22. + noise(u * 0.6, v * 3.) * 3.5).sin() * 0.5 + 0.5;
                0.68 + grain * 0.26 + noise(u * 1.5, v * 13.) * 0.17
            }
            Kind::Fabric => {
                let a = (u * 52.).sin().abs();
                let b = (v * 52.).sin().abs();
                0.75 + 0.22 * a * b + 0.08 * n
            }
            Kind::Plaster => 0.82 + 0.17 * n + 0.10 * noise(u * 13., v * 13.),
            Kind::Stone => {
                let row = v.floor();
                let shift = if (row as i32) & 1 == 0 { 0. } else { 0.5 };
                let x = u + shift;
                let edge = (x - x.floor())
                    .min(1. - (x - x.floor()))
                    .min((v - v.floor()).min(1. - (v - v.floor())));
                if edge < 0.045 {
                    0.57
                } else {
                    0.77 + hash(x.floor() as i32, row as i32) * 0.24 + n * 0.14
                }
            }
            Kind::Grass => 0.70 + 0.25 * n + 0.18 * noise(u * 17., v * 17.),
            Kind::Noise => 0.65 + 0.27 * n + 0.18 * noise(u * 11., v * 11.),
            Kind::Water => {
                let waves = (v * 12. + noise(u * 2., v * 2.) * 2.2).sin() * 0.5 + 0.5;
                0.80 + 0.28 * waves.powi(3)
            }
        };
        mix(1., detail, amount).clamp(0.4, 1.22)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::MeshView;
    use epaint::Color32;
    #[test]
    fn pattern_is_rendered_and_stays_attached_to_translated_mesh() {
        let view = MeshView {
            size: 100,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 0.,
            light: [0., 0., 1., 1.],
        };
        let tris = [
            (
                [[-0.2, -0.2, 0.], [0.2, -0.2, 0.], [0.2, 0.2, 0.]],
                [170, 120, 80],
            ),
            (
                [[-0.2, -0.2, 0.], [0.2, 0.2, 0.], [-0.2, 0.2, 0.]],
                [170, 120, 80],
            ),
        ];
        let render = |offset: Option<[[f32; 3]; 4]>, p: Option<Pattern>| {
            let mut pixels = vec![Color32::TRANSPARENT; 10_000];
            let mut depth = vec![f32::NEG_INFINITY; 10_000];
            view.draw_blocks_pattern(
                &tris,
                None,
                offset,
                None,
                p,
                0,
                &mut pixels,
                &mut depth,
                None,
            );
            pixels
        };
        let flat = render(None, None);
        for kind in [
            Kind::Wood,
            Kind::Fabric,
            Kind::Plaster,
            Kind::Stone,
            Kind::Grass,
            Kind::Water,
            Kind::Noise,
        ] {
            let p = Some(Pattern {
                kind,
                scale: 8.,
                amount: 1.,
                smooth: false,
                surface: Surface::default(),
                time: 0.,
            });
            let a = render(None, p);
            let b = render(
                Some([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.1, 0., 0.]]),
                p,
            );
            let colors: std::collections::BTreeSet<_> =
                a.iter().filter(|c| c.a() > 0).map(|c| c.r()).collect();
            assert!(
                colors.len() > 4,
                "{kind:?} texture had only {} shades",
                colors.len()
            );
            assert!(a.iter().zip(&flat).filter(|(x, y)| x != y).count() > 500);
            // Translation by ten screen pixels leaves source-local shading at
            // corresponding interior pixels identical up to raster rounding.
            for y in 32..68 {
                for x in 32..68 {
                    assert!(
                        a[y * 100 + x].r().abs_diff(b[y * 100 + x + 10].r()) <= 1,
                        "{kind:?} {x},{y}"
                    );
                }
            }
        }
    }
    #[test]
    fn smooth_normals_render_a_gradient_across_adjacent_faces() {
        let view = MeshView {
            size: 100,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 0.,
            light: [0., 0., 1., 1.],
        };
        // Two adjacent faces share an edge but have different face normals.
        let mesh = [
            ([[-0.35, -0.3, 0.], [0., -0.3, 0.], [0., 0.3, 0.]], [180; 3]),
            ([[0., -0.3, 0.], [0.35, 0.0, 0.45], [0., 0.3, 0.]], [180; 3]),
        ];
        let render = |smooth| {
            let mut pixels = vec![Color32::TRANSPARENT; 10_000];
            let mut depth = vec![f32::NEG_INFINITY; 10_000];
            view.draw_blocks_pattern(
                &mesh,
                None,
                None,
                None,
                Some(Pattern {
                    kind: Kind::Plaster,
                    scale: 5.,
                    amount: 0.,
                    smooth,
                    surface: Surface::default(),
                    time: 0.,
                }),
                0,
                &mut pixels,
                &mut depth,
                None,
            );
            pixels
        };
        let flat = render(false);
        let smooth = render(true);
        let colors: std::collections::BTreeSet<_> =
            smooth.iter().filter(|p| p.a() > 0).map(|p| p.r()).collect();
        assert!(
            colors.len() > 8,
            "Smooth shared-vertex normals should create a visible lighting gradient"
        );
        assert!(flat.iter().zip(&smooth).filter(|(a, b)| a != b).count() > 300);
        assert!(flat.iter().zip(&smooth).all(|(a, b)| a.a() == b.a()));
    }
}

#[cfg(test)]
mod surface_tests {
    use super::*;
    use crate::world::{MeshView, Triangle};
    use epaint::Color32;

    fn view(light: [f32; 4]) -> MeshView {
        MeshView {
            size: 96,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 0.,
            light,
        }
    }
    fn plane() -> [Triangle; 2] {
        [
            (
                [[-0.34, -0.34, 0.], [0.34, -0.34, 0.], [0.34, 0.34, 0.]],
                [85, 91, 92],
            ),
            (
                [[-0.34, -0.34, 0.], [0.34, 0.34, 0.], [-0.34, 0.34, 0.]],
                [85, 91, 92],
            ),
        ]
    }
    fn pattern(surface: Surface, time: f32) -> Pattern {
        Pattern {
            kind: Kind::Noise,
            scale: 8.,
            amount: 0.,
            smooth: false,
            surface,
            time,
        }
    }
    fn render(view: &MeshView, mesh: &[Triangle], pattern: Option<Pattern>) -> Vec<Color32> {
        let mut pixels = vec![Color32::TRANSPARENT; view.size * view.size];
        let mut depth = vec![f32::NEG_INFINITY; pixels.len()];
        view.draw_blocks_pattern(
            mesh,
            None,
            None,
            None,
            pattern,
            0,
            &mut pixels,
            &mut depth,
            None,
        );
        pixels
    }
    fn delta(a: &[Color32], b: &[Color32]) -> usize {
        assert!(
            a.iter().zip(b).all(|(a, b)| a.a() == b.a()),
            "Surface cannot alter alpha/geometry"
        );
        a.iter().zip(b).filter(|(a, b)| a != b).count()
    }

    #[test]
    fn neutral_surface_preserves_legacy_pixels_and_normal_detail_perturbs_real_light() {
        let v = view([0.6, 0.2, 0.77, 1.]);
        let mesh = plane();
        let flat = render(&v, &mesh, None);
        let neutral = render(&v, &mesh, Some(pattern(Surface::default(), 0.)));
        assert_eq!(neutral, flat);
        let bump = render(
            &v,
            &mesh,
            Some(pattern(
                Surface {
                    normal: 0.8,
                    ..Surface::default()
                },
                0.,
            )),
        );
        assert!(delta(&neutral, &bump) > 1200);
        let shades: std::collections::BTreeSet<_> =
            bump.iter().filter(|c| c.a() > 0).map(|c| c.r()).collect();
        assert!(
            shades.len() > 20,
            "normal detail produced {} shades",
            shades.len()
        );
    }
    #[test]
    fn roughness_and_roughness_variation_change_half_vector_highlight() {
        let v = view([0.37, 0., 0.929, 1.]);
        let mesh = plane();
        let low = render(
            &v,
            &mesh,
            Some(pattern(
                Surface {
                    specular: 0.9,
                    roughness: 0.12,
                    ..Surface::default()
                },
                0.,
            )),
        );
        let high = render(
            &v,
            &mesh,
            Some(pattern(
                Surface {
                    specular: 0.9,
                    roughness: 0.78,
                    ..Surface::default()
                },
                0.,
            )),
        );
        assert!(delta(&low, &high) > 2200);
        let mapped = render(
            &v,
            &mesh,
            Some(pattern(
                Surface {
                    specular: 0.9,
                    roughness: 0.5,
                    roughness_noise: 0.9,
                    ..Surface::default()
                },
                0.,
            )),
        );
        let base = render(
            &v,
            &mesh,
            Some(pattern(
                Surface {
                    specular: 0.9,
                    roughness: 0.5,
                    ..Surface::default()
                },
                0.,
            )),
        );
        assert!(delta(&mapped, &base) > 1200);
        let shades: std::collections::BTreeSet<_> =
            mapped.iter().filter(|c| c.a() > 0).map(|c| c.r()).collect();
        assert!(
            shades.len() > 8,
            "roughness variation should vary specular response"
        );
    }
    #[test]
    fn view_facing_rim_scatter_and_animated_caustics_change_rendered_surfaces() {
        let grazing = [
            (
                [
                    [-0.07, -0.34, -0.34],
                    [0.07, -0.34, 0.34],
                    [0.07, 0.34, 0.34],
                ],
                [85, 91, 92],
            ),
            (
                [
                    [-0.07, -0.34, -0.34],
                    [0.07, 0.34, 0.34],
                    [-0.07, 0.34, -0.34],
                ],
                [85, 91, 92],
            ),
        ];
        let v = view([0.7, 0.1, 0.7, 1.]);
        let base = render(&v, &grazing, None);
        let rim = render(
            &v,
            &grazing,
            Some(pattern(
                Surface {
                    rim: 1.,
                    rim_color: [255, 220, 140],
                    ..Surface::default()
                },
                0.,
            )),
        );
        assert!(delta(&base, &rim) > 250);
        assert!(rim
            .iter()
            .zip(&base)
            .any(|(a, b)| a.a() == 255 && a.r() > b.r() + 25));
        let mesh = plane();
        let back = view([0., 0., -1., 1.]);
        let base = render(&back, &mesh, None);
        let scatter = render(
            &back,
            &mesh,
            Some(pattern(
                Surface {
                    scatter: 1.,
                    scatter_color: [255, 40, 20],
                    ..Surface::default()
                },
                0.,
            )),
        );
        assert!(delta(&base, &scatter) > 2200);
        let c = 48 * 96 + 48;
        assert!(scatter[c].r() > base[c].r() + 30);
        let field = Surface {
            caustics: 1.,
            ..Surface::default()
        };
        let before = render(&v, &mesh, Some(pattern(field, 0.)));
        let later = render(&v, &mesh, Some(pattern(field, 0.9)));
        assert!(delta(&before, &later) > 1200);
    }

    #[test]
    fn packed_emission_respects_depth_hides_behind_opaque_surface_and_has_ldr_fallback() {
        let v = view([0., 0., 1., 1.]);
        let mesh = plane();
        let material = pattern(
            Surface {
                emission: 2.5,
                emission_color: [230, 100, 34],
                ..Surface::default()
            },
            0.,
        );
        let mut pixels = vec![Color32::TRANSPARENT; 96 * 96];
        let mut depth = vec![f32::NEG_INFINITY; pixels.len()];
        let mut emission = vec![[0; 4]; pixels.len()];
        let center = 48 * 96 + 48;
        v.draw_blocks_surface(
            &mesh,
            None,
            None,
            None,
            Some(material),
            2,
            &mut pixels,
            &mut depth,
            None,
            Some(&mut emission),
        );
        assert_eq!(emission[center], [230, 100, 34, 159]);
        assert_eq!(emission[0], [0; 4]);
        let unlit = pixels.clone();
        assert_eq!(unlit, render(&v, &mesh, None));
        let direct = render(&v, &mesh, Some(material));
        assert!(direct[center].r() > unlit[center].r() + 100);
        let behind = mesh.map(|(tri, rgb)| (tri.map(|[x, y, z]| [x, y, z - 0.2]), rgb));
        v.draw_blocks_surface(
            &behind,
            None,
            None,
            None,
            None,
            1,
            &mut pixels,
            &mut depth,
            None,
            Some(&mut emission),
        );
        assert_eq!(
            emission[center],
            [230, 100, 34, 159],
            "occluded draws cannot clear visible emission"
        );
        let front = mesh.map(|(tri, rgb)| (tri.map(|[x, y, z]| [x, y, z + 0.2]), rgb));
        v.draw_blocks_surface(
            &front,
            None,
            None,
            None,
            None,
            0,
            &mut pixels,
            &mut depth,
            None,
            Some(&mut emission),
        );
        assert_eq!(
            emission[center], [0; 4],
            "visible non-emissive draw clears mask"
        );
        let unsafe_surface = Surface {
            normal: f32::NAN,
            emission: f32::INFINITY,
            rim: -100.,
            ..Surface::default()
        };
        assert_eq!(
            render(&v, &mesh, Some(pattern(unsafe_surface, 0.))),
            render(&v, &mesh, None)
        );
    }
}
