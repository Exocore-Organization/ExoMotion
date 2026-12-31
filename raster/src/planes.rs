//! Project a media rectangle into the same depth buffer as solid geometry.
//! Positions contain the screen numerator, depth numerator and camera divisor.
use epaint::{Color32, ColorImage};

pub struct Plane<'a> {
    pub corners: [[f32; 4]; 4],
    pub image: &'a ColorImage,
    pub hit: u16,
}
fn sample(img: &ColorImage, u: f32, v: f32) -> Color32 {
    let [w, h] = img.resolution();
    let x = (u * w as f32 - 0.5).clamp(0., (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0., (h - 1) as f32);
    let (i, j) = (x as usize, y as usize);
    let k = (i + 1).min(w - 1);
    let l = (j + 1).min(h - 1);
    let (s, t) = (x.fract(), y.fract());
    let [a, b, c, d] =
        [j * w + i, j * w + k, l * w + i, l * w + k].map(|ix| img.pixels()[ix].to_array());
    let [r, g, b, a] = std::array::from_fn(|p| {
        let mix = |x: u8, y: u8| x as f32 * (1. - s) + y as f32 * s;
        (mix(a[p], b[p]) * (1. - t) + mix(c[p], d[p]) * t + 0.5) as u8
    });
    Color32::from_rgba_premultiplied(r, g, b, a)
}
pub fn draw(
    planes: &mut [Plane<'_>],
    out: &mut ColorImage,
    depth: &mut [f32],
    ids: Option<&mut [u16]>,
) {
    draw_with_emission(planes, out, depth, ids, None);
}
/// Transparent media attenuates the actual HDR source behind it; opaque
/// media clears it. Ordinary preview callers need no emissive allocation.
pub fn draw_with_emission(
    planes: &mut [Plane<'_>],
    out: &mut ColorImage,
    depth: &mut [f32],
    mut ids: Option<&mut [u16]>,
    mut emission: Option<&mut [[u8; 4]]>,
) {
    let [w, h] = out.resolution();
    let pixels = out.pixels_mut();
    // Back to front for alpha. Depth still resolves opaque intersections.
    planes.sort_by(|a, b| {
        let z = |p: &Plane<'_>| p.corners.iter().map(|q| q[2] / q[3].max(0.1)).sum::<f32>();
        z(a).total_cmp(&z(b))
    });
    for plane in planes {
        if plane.image.resolution().contains(&0)
            || !plane.corners.iter().flatten().all(|x| x.is_finite())
        {
            continue;
        }
        let mut poly = [[0.; 6]; 6];
        let mut len = 0;
        let coords = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        let vertex = |i: usize| {
            let [x, y, z, q] = plane.corners[i];
            [x, y, z, q, coords[i][0], coords[i][1]]
        };
        for i in 0..4 {
            let a = vertex(i);
            let b = vertex((i + 1) % 4);
            if a[3] >= 0.1 {
                poly[len] = a;
                len += 1;
            }
            if (a[3] >= 0.1) != (b[3] >= 0.1) {
                let t = (0.1 - a[3]) / (b[3] - a[3]);
                poly[len] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
                len += 1;
            }
        }
        for k in 2..len {
            let pts = [poly[0], poly[k - 1], poly[k]];
            let proj = pts.map(|p| [p[0] / p[3], p[1] / p[3], p[2] / p[3]]);
            super::world::scan(proj, w, h, |i, z, s, t| {
                if z <= depth[i] {
                    return;
                }
                let weights = [(1. - s - t) / pts[0][3], s / pts[1][3], t / pts[2][3]];
                let q = weights.iter().sum::<f32>();
                if q <= 0. {
                    return;
                }
                let uv = |j: usize| {
                    (weights[0] * pts[0][j] + weights[1] * pts[1][j] + weights[2] * pts[2][j]) / q
                };
                let src = sample(plane.image, uv(4), uv(5));
                if src.a() == 0 {
                    return;
                }
                pixels[i] = src + pixels[i].gamma_multiply_u8(255 - src.a());
                depth[i] = z;
                if let Some(mask) = emission.as_deref_mut() {
                    mask[i][3] = ((mask[i][3] as u16 * (255 - src.a()) as u16 + 127) / 255) as u8;
                }
                if let Some(map) = ids.as_deref_mut() {
                    map[i] = plane.hit
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_and_occluded_texels_preserve_color_depth_and_pick() {
        let mut tex = ColorImage::filled([2, 2], Color32::RED);
        tex.pixels_mut().copy_from_slice(&[
            Color32::TRANSPARENT,
            Color32::GREEN,
            Color32::BLUE,
            Color32::WHITE,
        ]);
        let mut out = ColorImage::filled([2, 2], Color32::BLACK);
        let mut depth = [0., 0., 0., 2.];
        let mut ids = [7; 4];
        let mut faces = [Plane {
            hit: 42,
            image: &tex,
            corners: [
                [0., 0., 1., 1.],
                [2., 0., 1., 1.],
                [2., 2., 1., 1.],
                [0., 2., 1., 1.],
            ],
        }];
        draw(&mut faces, &mut out, &mut depth, Some(&mut ids));
        assert_eq!(ids, [7, 42, 42, 7]);
        assert_eq!(depth, [0., 1., 1., 2.]);
        assert_eq!(
            out.pixels(),
            &[
                Color32::BLACK,
                Color32::GREEN,
                Color32::BLUE,
                Color32::BLACK
            ]
        );
    }

    #[test]
    fn receding_edge_interpolates_texture_in_perspective() {
        let mut tex = ColorImage::filled([2, 1], Color32::RED);
        tex.pixels_mut()[1] = Color32::GREEN;
        let mut out = ColorImage::filled([4, 1], Color32::BLACK);
        let mut faces = [Plane {
            hit: 1,
            image: &tex,
            corners: [
                [0., 0., 1., 1.],
                [8., 0., 1., 2.],
                [8., 2., 1., 2.],
                [0., 1., 1., 1.],
            ],
        }];
        draw(&mut faces, &mut out, &mut [0.; 4], None);
        let pixels = out.pixels();
        assert_eq!(pixels[1], Color32::RED);
        // At screen x = 5/8 the plane is sampled at u = 5/11.
        assert_eq!(pixels[2], Color32::from_rgb(151, 104, 0));
        assert_eq!(pixels[3], Color32::GREEN);
    }
}
