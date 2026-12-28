//! Premultiplied filter hot paths. Share the composition worker pool and keep
//! the inner sampling loop optimized in development builds as well as release.
use super::{pool, RgbaImage, Vec2};
use rayon::prelude::*;

fn rows(image: &mut RgbaImage, paint: impl Fn(usize, &mut [[u8; 4]]) + Sync) {
    let w = image.width() as usize;
    if w == 0 {
        return;
    }
    let pixels = image.as_mut().as_chunks_mut::<4>().0;
    if let Some(pool) = (pixels.len() >= 16384).then(pool).flatten() {
        pool.install(|| {
            pixels
                .par_chunks_mut(w)
                .enumerate()
                .for_each(|(y, row)| paint(y, row));
        });
    } else {
        for (y, row) in pixels.chunks_mut(w).enumerate() {
            paint(y, row);
        }
    }
}

pub fn contrast(image: &mut RgbaImage, brightness: f32, contrast: f32, luma: bool) {
    if brightness == 0. && contrast == 0. {
        return;
    }
    let curve = |x: f32, y: f32, a: f32| {
        ((x + brightness + contrast * (y - 0.5)).clamp(0., 1.) * (a / 255.) * 255.).round() as u8
    };
    let lookup =
        std::array::from_fn::<_, 256, _>(|i| curve(i as f32 / 255., i as f32 / 255., 255.));
    rows(image, |_, row| {
        for p in row {
            if p[3] == 0 {
                continue;
            }
            if !luma && p[3] == 255 {
                for c in &mut p[..3] {
                    *c = lookup[*c as usize];
                }
            } else {
                let a = p[3] as f32;
                let lum = (p[0] as f32 / a) * 0.299
                    + (p[1] as f32 / a) * 0.587
                    + (p[2] as f32 / a) * 0.114;
                for c in &mut p[..3] {
                    let x = *c as f32 / a;
                    *c = curve(x, if luma { lum } else { x }, a);
                }
            }
        }
    });
}

pub fn sweep(
    image: &mut RgbaImage,
    center: Vec2,
    axis: Vec2,
    offset: f32,
    half_width: f32,
    soft: f32,
    intensity: f32,
) {
    rows(image, |y, row| {
        let dy = (y as f32 + 0.5 - center.y) * axis.y;
        for (x, p) in row.iter_mut().enumerate() {
            let distance = ((x as f32 + 0.5 - center.x) * axis.x + dy - offset).abs();
            let d = half_width + soft * 0.5 - distance;
            if d < -soft * 0.5 || p[3] == 0 {
                continue;
            }
            let t = if soft <= 0. {
                1.
            } else {
                (0.5 + d / soft).clamp(0., 1.)
            };
            let weight = t * t * (3. - 2. * t) * intensity;
            let a = p[3] as f32;
            for c in &mut p[..3] {
                let v = *c as f32 / a;
                *c = ((v + (1. - v) * weight).clamp(0., 1.) * (a / 255.) * 255.).round() as u8;
            }
        }
    });
}

#[inline(always)]
fn bilinear(pixels: &[[u8; 4]], w: usize, h: usize, p: Vec2) -> [f32; 4] {
    if p.x <= -1. || p.y <= -1. || p.x >= w as f32 || p.y >= h as f32 {
        return [0.; 4];
    }
    let x = p.x.floor() as i32;
    let y = p.y.floor() as i32;
    let (u, v) = (p.x - x as f32, p.y - y as f32);
    let (a, b, c, d) = if x >= 0 && y >= 0 && (x + 1) < w as i32 && (y + 1) < h as i32 {
        let k = y as usize * w + x as usize;
        (pixels[k], pixels[k + 1], pixels[k + w], pixels[k + w + 1])
    } else {
        let get = |i: i32, j: i32| {
            if (i as usize) < w && (j as usize) < h {
                pixels[j as usize * w + i as usize]
            } else {
                [0; 4]
            }
        };
        (get(x, y), get(x + 1, y), get(x, y + 1), get(x + 1, y + 1))
    };
    std::array::from_fn(|i| {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        mix(
            mix(a[i] as f32, b[i] as f32, u),
            mix(c[i] as f32, d[i] as f32, u),
            v,
        )
    })
}

/// Each tap contains the columns and translation of the inverse shutter pose.
pub fn shutter(src: &RgbaImage, center: Vec2, taps: &[(Vec2, Vec2, Vec2)]) -> RgbaImage {
    assert!(!taps.is_empty());
    let (w, h) = src.dimensions();
    let mut dst = RgbaImage::new(w, h);
    let pixels = src.as_raw().as_chunks::<4>().0;
    rows(&mut dst, |y, row| {
        let dy = y as f32 - center.y;
        for (x, p) in row.iter_mut().enumerate() {
            let dx = x as f32 - center.x;
            let mut total = [0.; 4];
            for &(u, v, offset) in taps {
                let c = bilinear(
                    pixels,
                    w as usize,
                    h as usize,
                    center + u * dx + v * dy + offset,
                );
                for j in 0..4 {
                    total[j] += c[j];
                }
            }
            *p = total.map(|t| (t.min(total[3]) / taps.len() as f32).round() as u8);
        }
    });
    dst
}
