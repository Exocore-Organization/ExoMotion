//! Pinhole camera and directional shadows for sampled, rigid mesh clips.
//! Inputs use right-handed Y-up world coordinates. No external resources.
use epaint::{Color32, ColorImage};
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
fn scan([a, b, c]: [V; 3], w: usize, h: usize, mut put: impl FnMut(usize, f32, f32, f32)) {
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
    let [cx, cy, cz, tx, ty, tz, fov, roll] = camera;
    let eye = [cx, cy, cz];
    let aim = [tx, ty, tz];
    let front = unit(sub(aim, eye));
    let side = unit(cross(front, [0., 1., 0.]));
    let top = cross(side, front);
    let (sn, cs) = roll.to_radians().sin_cos();
    let right = std::array::from_fn(|i| side[i] * cs + top[i] * sn);
    let up = cross(right, front);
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
