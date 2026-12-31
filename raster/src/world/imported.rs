//! Imported core glTF surfaces: perspective-correct UVs, authored normals,
//! alpha cutouts, scalar metallic/roughness. No shader execution or IBL.
use super::*;
#[derive(Debug, Clone, Copy)]
pub struct ImportedMaterial {
    pub metallic: f32,
    pub roughness: f32,
    pub alpha: f32,
    pub cutoff: Option<f32>,
    pub unlit: bool,
    pub emissive: [u8; 3],
    pub emissive_strength: f32,
}
#[derive(Debug, Clone, Copy)]
pub enum Wrap {
    Repeat,
    Mirror,
    Clamp,
}
pub struct Texture<'a> {
    pub rgba: &'a [u8],
    pub size: [u32; 2],
    pub wrap: [Wrap; 2],
    pub linear: bool,
}
impl Texture<'_> {
    fn sample(&self, uv: [f32; 2]) -> [f32; 4] {
        let wrap = |x: i64, n: i64, mode: Wrap| match mode {
            Wrap::Repeat => x.rem_euclid(n),
            Wrap::Mirror => {
                let x = x.rem_euclid(2 * n);
                if x >= n {
                    2 * n - 1 - x
                } else {
                    x
                }
            }
            Wrap::Clamp => x.clamp(0, n - 1),
        };
        let [w, h] = self.size.map(i64::from);
        if w == 0 || h == 0 || self.rgba.len() as u64 != (w * h * 4) as u64 {
            return [1.; 4];
        }
        let uv = std::array::from_fn::<_, 2, _>(|i| match self.wrap[i] {
            Wrap::Repeat => uv[i].rem_euclid(1.),
            Wrap::Mirror => uv[i].rem_euclid(2.),
            Wrap::Clamp => uv[i].clamp(0., 1.),
        });
        let get = |x, y| {
            let i = (wrap(y, h, self.wrap[1]) * w + wrap(x, w, self.wrap[0])) as usize * 4;
            std::array::from_fn::<_, 4, _>(|k| self.rgba[i + k] as f32 / 255.)
        };
        let [x, y] = [uv[0] * w as f32 - 0.5, uv[1] * h as f32 - 0.5];
        if !self.linear {
            return get(x.round() as i64, y.round() as i64);
        }
        let [ix, iy] = [x.floor() as i64, y.floor() as i64];
        let [fx, fy] = [x - x.floor(), y - y.floor()];
        let [a, b, c, d] = [
            get(ix, iy),
            get(ix + 1, iy),
            get(ix, iy + 1),
            get(ix + 1, iy + 1),
        ];
        std::array::from_fn(|k| {
            (a[k] * (1. - fx) + b[k] * fx) * (1. - fy) + (c[k] * (1. - fx) + d[k] * fx) * fy
        })
    }
}
pub fn transform_normal(n: V, [a, b, c]: [V; 3]) -> V {
    let [x, y, z] = [cross(b, c), cross(c, a), cross(a, b)];
    let det = dot(a, x);
    if !det.is_finite() || det.abs() < 1e-15 {
        return n;
    }
    unit(std::array::from_fn(|i| {
        (x[i] * n[0] + y[i] * n[1] + z[i] * n[2]) * det.signum()
    }))
}
impl MeshView {
    #[allow(clippy::too_many_arguments)]
    pub fn draw_imported(
        &self,
        faces: &[Triangle],
        blocks: Option<(&Blocks, usize)>,
        transform: Option<[V; 4]>,
        tint: Option<[u8; 3]>,
        uv: Option<&[[[f32; 2]; 3]]>,
        normals: Option<&[[V; 3]]>,
        texture: Option<&Texture<'_>>,
        material: ImportedMaterial,
        hit: u16,
        pixels: &mut [Color32],
        depth: &mut [f32],
        mut ids: Option<&mut [u16]>,
        mut emission: Option<&mut [[u8; 4]]>,
    ) {
        let rot = |p| self.rotate(p, transform);
        let rotate_normal = |n: V| {
            let n = transform.map_or(n, |[a, b, c, _]| transform_normal(n, [a, b, c]));
            let origin = self.rotate([0.; 3], None);
            unit(sub(self.rotate(n, None), origin))
        };
        let [lx, ly, lz, intensity] = self.light;
        let light = unit([lx, ly, lz]);
        let mut block_visible = true;
        for (j, &(face, rgb)) in faces.iter().enumerate() {
            if let Some((b, start)) = blocks {
                if j == 0 || (start + j) % BLOCK == 0 {
                    block_visible = self.visible(b.0[(start + j) / BLOCK], &rot);
                }
                if !block_visible {
                    continue;
                }
            }
            let p = face.map(rot);
            let base_n = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
            if dot(base_n, base_n) < 0.1 {
                continue;
            }
            let texcoords = uv.and_then(|a| a.get(j)).copied().unwrap_or_default();
            let ns = normals
                .and_then(|a| a.get(j))
                .map(|a| a.map(rotate_normal))
                .unwrap_or([base_n; 3]);
            // Carry every interpolant through near-plane clipping.
            let mut clipped = [[0.; 8]; 4];
            let mut count = 0;
            let v = std::array::from_fn::<_, 3, _>(|i| {
                [
                    p[i][0],
                    p[i][1],
                    p[i][2],
                    texcoords[i][0],
                    texcoords[i][1],
                    ns[i][0],
                    ns[i][1],
                    ns[i][2],
                ]
            });
            for i in 0..3 {
                let k = (i + 1) % 3;
                let inside = |i: usize| 1. - self.lens * v[i][2] >= 0.1;
                if inside(i) {
                    clipped[count] = v[i];
                    count += 1;
                }
                if inside(i) != inside(k) {
                    let t = (0.9 / self.lens - v[i][2]) / (v[k][2] - v[i][2]);
                    clipped[count] = std::array::from_fn(|a| v[i][a] + (v[k][a] - v[i][a]) * t);
                    count += 1;
                }
            }
            for i in 2..count {
                let v = [clipped[0], clipped[i - 1], clipped[i]];
                let q = v.map(|p| 1. / (1. - self.lens * p[2]).max(0.1));
                let proj = std::array::from_fn(|i| {
                    [
                        (0.5 + self.offset[0] + v[i][0] * q[i] * self.zoom) * self.size as f32,
                        (0.5 + self.offset[1] + v[i][1] * q[i] * self.zoom) * self.size as f32,
                        if self.lens == 0. { v[i][2] } else { q[i] },
                    ]
                });
                scan(proj, self.size, self.size, |i, z, s, t| {
                    if !z.is_finite() || z <= depth[i] {
                        return;
                    }
                    let w = [(1. - s - t) * q[0], s * q[1], t * q[2]];
                    let sum = w.iter().sum::<f32>().max(1e-8);
                    let interp =
                        |a: usize| (v[0][a] * w[0] + v[1][a] * w[1] + v[2][a] * w[2]) / sum;
                    let tex = texture.map_or([1.; 4], |tex| tex.sample([interp(3), interp(4)]));
                    if material.cutoff.is_some_and(|c| material.alpha * tex[3] < c) {
                        return;
                    }
                    let mut n = unit([interp(5), interp(6), interp(7)]);
                    let eye = if self.lens == 0. {
                        [0., 0., 1.]
                    } else {
                        unit([-interp(0), -interp(1), self.lens.recip() - interp(2)])
                    };
                    if dot(n, eye) < 0. {
                        n = n.map(|x| -x);
                    }
                    let ndl = dot(n, light).abs();
                    let half = unit(std::array::from_fn(|j| light[j] + eye[j]));
                    // Lightweight directional approximation (not a complete PBR BRDF).
                    let rough = material.roughness.clamp(0.04, 1.);
                    let metal = material.metallic.clamp(0., 1.);
                    let spec = dot(n, half).max(0.).powf(2. + (1. - rough) * 62.)
                        * (1. - rough)
                        * intensity
                        * 0.35;
                    let base = tint.unwrap_or(rgb);
                    let direct_emission = emission.is_none();
                    let color = std::array::from_fn::<_, 3, _>(|k| {
                        let c = base[k] as f32 / 255. * tex[k];
                        let shaded = if material.unlit {
                            c
                        } else {
                            c * (0.44 + intensity * 0.65 * ndl * (1. - 0.45 * metal))
                                + spec * (0.15 * (1. - metal) + c * metal)
                        };
                        let e = if direct_emission {
                            material.emissive[k] as f32 * material.emissive_strength
                        } else {
                            0.
                        };
                        (shaded * 255. + e).round().clamp(0., 255.) as u8
                    });
                    pixels[i] = Color32::from_rgb(color[0], color[1], color[2]);
                    depth[i] = z;
                    if let Some(ids) = ids.as_deref_mut() {
                        ids[i] = hit;
                    }
                    if let Some(emission) = emission.as_deref_mut() {
                        emission[i] = [
                            material.emissive[0],
                            material.emissive[1],
                            material.emissive[2],
                            (material.emissive_strength.clamp(0., 4.) * 63.75).round() as u8,
                        ];
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> MeshView {
        MeshView {
            size: 80,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: [0.; 2],
            zoom: 1.,
            lens: 1.,
            light: [0., 0., 1., 1.],
        }
    }
    fn material() -> ImportedMaterial {
        ImportedMaterial {
            metallic: 0.,
            roughness: 0.5,
            alpha: 1.,
            cutoff: None,
            unlit: true,
            emissive: [0; 3],
            emissive_strength: 0.,
        }
    }
    #[test]
    fn texture_uv_depth_mask_and_emission() {
        let v = view();
        let face = (
            [[-0.4, -0.4, 0.], [0.4, -0.4, 0.], [0., 0.4, 0.4]],
            [255; 3],
        );
        let uv = [[[0., 0.], [1., 0.], [0.5, 1.]]];
        let tex = Texture {
            rgba: &[255, 0, 0, 255, 0, 0, 255, 0],
            size: [2, 1],
            wrap: [Wrap::Clamp; 2],
            linear: false,
        };
        let mut pixels = vec![Color32::TRANSPARENT; 6400];
        let mut depth = vec![f32::NEG_INFINITY; 6400];
        let mut ids = vec![u16::MAX; 6400];
        let mut emission = vec![[0; 4]; 6400];
        let mut m = material();
        m.cutoff = Some(0.5);
        m.emissive = [255, 100, 60];
        m.emissive_strength = 2.;
        v.draw_imported(
            &[face],
            None,
            None,
            None,
            Some(&uv),
            None,
            Some(&tex),
            m,
            7,
            &mut pixels,
            &mut depth,
            Some(&mut ids),
            Some(&mut emission),
        );
        assert!(pixels.iter().filter(|&&p| p == Color32::RED).count() > 350);
        assert!(!pixels.contains(&Color32::BLUE));
        assert!(ids.iter().zip(&emission).all(|(&i, &e)| if i == 7 {
            e == [255, 100, 60, 128]
        } else {
            e == [0; 4]
        }));
        assert!(depth
            .iter()
            .zip(&ids)
            .all(|(d, i)| d.is_finite() == (*i == 7)));
    }
    #[test]
    fn authored_normal_inverse_transpose() {
        let n = transform_normal(
            unit([1., 1., 0.]),
            [[2., 0., 0.], [0., 1., 0.], [0., 0., 3.]],
        );
        assert!((n[0] - 0.4472136).abs() < 1e-6);
        assert!((n[1] - 0.8944272).abs() < 1e-6);
    }
}
