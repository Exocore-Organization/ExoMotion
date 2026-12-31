//! Lightweight image enhancement, without a model, network, or extra crate.
//!
//! Edge-aware noise reduction and halo-limited detail contrast are performed
//! in source space. The optional 2× upscaler uses a separable, alpha-aware
//! Lanczos-3 kernel and six cached rows, not a full floating-point image.
//! No invented details or trained super-resolution claims.

use image::{Rgba, RgbaImage};
use std::collections::VecDeque;

const MAX_OUTPUT_PIXELS: u64 = 12_000_000;
const MAX_SIDE: u32 = 8192;
const FP: i32 = 4096;

/// Improve an image locally; strength is in 0..=1, scale is 1 or 2.
/// Retains source alpha exactly at 1× and filters premultiplied alpha at 2×.
/// Rejects oversized output before allocating the result.
pub fn enhance(img: &RgbaImage, scale: u8, strength: f32) -> Result<RgbaImage, String> {
    if !matches!(scale, 1 | 2) {
        return Err("Enhance scale must be 1 or 2".into());
    }
    if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
        return Err("Enhancement strength must be between 0 and 1".into());
    }
    let w = img.width();
    let h = img.height();
    let ow = w
        .checked_mul(u32::from(scale))
        .ok_or("Output width overflow")?;
    let oh = h
        .checked_mul(u32::from(scale))
        .ok_or("Output height overflow")?;
    if w == 0
        || h == 0
        || ow > MAX_SIDE
        || oh > MAX_SIDE
        || u64::from(ow) * u64::from(oh) > MAX_OUTPUT_PIXELS
    {
        return Err("Enhance supports nonempty output up to 12 MP and 8192 px per side".into());
    }
    if scale == 1 {
        return Ok(if strength == 0.0 {
            img.clone()
        } else {
            clarify(img, strength)
        });
    }
    // Avoid a source-size clone when the user asks for resizing only.
    if strength == 0.0 {
        return Ok(upscale2(img));
    }
    let filtered = clarify(img, strength);
    Ok(upscale2(&filtered))
}

#[inline]
fn luma(p: &[u8; 4]) -> f32 {
    // Rec.709-like weights on the encoded RGB for local detail.
    (54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2])) as f32 / 256.0
}

fn clarify(img: &RgbaImage, strength: f32) -> RgbaImage {
    let (w, h) = img.dimensions();
    // A tiny bilateral kernel; range weighting rapidly excludes dissimilar
    // colors without blurring anime outlines or high-contrast photograph edges.
    let radius = 24.0 + strength * 16.0;
    let range: [f32; 256] = std::array::from_fn(|i| {
        let n = (1.0 - i as f32 / radius).max(0.0);
        n * n
    });
    let coverage: [f32; 256] = std::array::from_fn(|i| (1.0 - i as f32 / 24.0).max(0.0));
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = img.get_pixel(x, y).0;
            if c[3] == 0 {
                out.put_pixel(x, y, Rgba(c));
                continue;
            }
            let mut sum = [
                f32::from(c[0]) * 4.0,
                f32::from(c[1]) * 4.0,
                f32::from(c[2]) * 4.0,
            ];
            let mut weight = 4.0;
            let center_y = luma(&c);
            let mut average_luma = center_y * 4.0;
            let mut average_weight = 4.0;
            let mut lo = center_y;
            let mut hi = center_y;
            // Clamp border coordinates; fully transparent/different-coverage
            // neighbors have zero weight, so their hidden colors cannot bleed.
            for dy in -1i32..=1 {
                let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                    let p = img.get_pixel(nx, ny).0;
                    if p[3] == 0 {
                        continue;
                    }
                    let alpha = coverage[c[3].abs_diff(p[3]) as usize];
                    if alpha == 0.0 {
                        continue;
                    }
                    let spatial = if dx == 0 || dy == 0 { 2.0 } else { 1.0 };
                    let chroma = c[0]
                        .abs_diff(p[0])
                        .max(c[1].abs_diff(p[1]))
                        .max(c[2].abs_diff(p[2]));
                    let wt = spatial * alpha * range[chroma as usize];
                    for k in 0..3 {
                        sum[k] += f32::from(p[k]) * wt;
                    }
                    weight += wt;
                    let py = luma(&p);
                    average_luma += py * spatial * alpha;
                    average_weight += spatial * alpha;
                    lo = lo.min(py);
                    hi = hi.max(py);
                }
            }
            let denoise = strength * 0.83;
            let mut rgb = [0.0f32; 3];
            for k in 0..3 {
                rgb[k] = f32::from(c[k]) + (sum[k] / weight - f32::from(c[k])) * denoise;
            }
            // Suppress flat-region noise; enhance genuine local tonal contrast.
            // Apply the same bounded luminance shift to all RGB channels.
            let local_y =
                rgb[0] * (54.0 / 256.0) + rgb[1] * (183.0 / 256.0) + rgb[2] * (19.0 / 256.0);
            let high = local_y - average_luma / average_weight;
            let gate = ((hi - lo - 18.0) / 70.0).clamp(0.0, 1.0);
            let detail = high.signum() * (high.abs() - 1.5).max(0.0);
            // Limit amplitude and luma overshoot. Mild enough not to create
            // conspicuous white halos around black character linework.
            let sharp = (detail * gate * strength * 0.64).clamp(-12.0, 12.0);
            let adjusted = (local_y + sharp).clamp((lo - 3.0).max(0.0), (hi + 3.0).min(255.0));
            let shift = adjusted - local_y;
            out.put_pixel(
                x,
                y,
                Rgba([
                    (rgb[0] + shift).round().clamp(0.0, 255.0) as u8,
                    (rgb[1] + shift).round().clamp(0.0, 255.0) as u8,
                    (rgb[2] + shift).round().clamp(0.0, 255.0) as u8,
                    c[3],
                ]),
            );
        }
    }
    out
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let p = std::f64::consts::PI * x;
        p.sin() / p
    }
}

// For 2× center-aligned sampling there are exactly two fractional phases.
// Generate normalized six-tap fixed-point weights once per invocation.
fn kernels() -> [[i32; 6]; 2] {
    std::array::from_fn(|phase| {
        let frac = if phase == 0 { 0.75 } else { 0.25 };
        let floats: [f64; 6] = std::array::from_fn(|k| {
            let t = k as f64 - 2.0 - frac;
            if t.abs() < 3.0 {
                sinc(t) * sinc(t / 3.0)
            } else {
                0.0
            }
        });
        let sum: f64 = floats.iter().sum();
        let mut weights = floats.map(|v| (v / sum * f64::from(FP)).round() as i32);
        let total: i32 = weights.iter().sum();
        // Correct quantization error on the nearest sample.
        weights[if phase == 0 { 3 } else { 2 }] += FP - total;
        weights
    })
}

fn indices(dst: u32, source_len: u32) -> [usize; 6] {
    let base = dst as i32 / 2 - if dst % 2 == 0 { 1 } else { 0 };
    std::array::from_fn(|k| (base + k as i32 - 2).clamp(0, source_len as i32 - 1) as usize)
}

#[inline]
fn fixed_round(n: i64) -> i32 {
    (n + i64::from(FP / 2)).div_euclid(i64::from(FP)) as i32
}

// Premultiply at full 8×8-bit precision, avoiding color quantization for
// low-alpha source pixels. Negative Lanczos lobes remain signed until the
// final clamp; alpha-weighted RGB is never filtered independently of alpha.
fn horizontal(
    src: &RgbaImage,
    row: usize,
    xidx: &[[usize; 6]],
    weights: &[[i32; 6]; 2],
) -> Vec<[i32; 4]> {
    let stride = src.width() as usize * 4;
    let line = &src.as_raw()[row * stride..(row + 1) * stride];
    xidx.iter()
        .enumerate()
        .map(|(x, ids)| {
            let mut total = [0i64; 4];
            for n in 0..6 {
                let i = ids[n] * 4;
                let a = i64::from(line[i + 3]);
                let factor = i64::from(weights[x % 2][n]) * a;
                for k in 0..3 {
                    total[k] += i64::from(line[i + k]) * factor;
                }
                total[3] += 255 * factor;
            }
            total.map(fixed_round)
        })
        .collect()
}

fn upscale2(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let (ow, oh) = (w * 2, h * 2);
    let weights = kernels();
    let xidx: Vec<[usize; 6]> = (0..ow).map(|x| indices(x, w)).collect();
    let mut cache: VecDeque<(usize, Vec<[i32; 4]>)> = VecDeque::with_capacity(6);
    let mut out = RgbaImage::new(ow, oh);
    for y in 0..oh {
        let rows = indices(y, h);
        cache.retain(|(row, _)| rows.contains(row));
        for row in rows {
            if !cache.iter().any(|(n, _)| *n == row) {
                cache.push_back((row, horizontal(src, row, &xidx, &weights)));
            }
        }
        let lines = rows.map(|row| &cache.iter().find(|(n, _)| *n == row).unwrap().1);
        let wy = &weights[y as usize % 2];
        let stride = ow as usize * 4;
        let output = &mut out.as_mut()[y as usize * stride..(y as usize + 1) * stride];
        for (x, dst) in output.chunks_exact_mut(4).enumerate() {
            let mut sums = [0i64; 4];
            for k in 0..6 {
                let c = lines[k][x];
                for b in 0..4 {
                    sums[b] += i64::from(c[b]) * i64::from(wy[k]);
                }
            }
            // Lanczos' negative lobes may ring beyond a sharp alpha edge.
            // Clamp its alpha to the immediate 2×2 source coverage range so
            // entirely opaque/transparent areas stay that way. Resolve RGB
            // with the original filtered alpha, preserving straight color.
            let x0 = xidx[x][2] as u32;
            let x1 = xidx[x][3] as u32;
            let y0 = rows[2] as u32;
            let y1 = rows[3] as u32;
            let nearby = [
                src.get_pixel(x0, y0).0,
                src.get_pixel(x1, y0).0,
                src.get_pixel(x0, y1).0,
                src.get_pixel(x1, y1).0,
            ];
            let mut minimum = 255;
            let mut maximum = 0;
            for pixel in nearby {
                minimum = minimum.min(pixel[3]);
                maximum = maximum.max(pixel[3]);
            }
            let filtered_alpha = fixed_round(sums[3]);
            let a = filtered_alpha.clamp(i32::from(minimum) * 255, i32::from(maximum) * 255);
            dst[3] = ((a + 127) / 255) as u8;
            if dst[3] == 0 {
                dst[..3].fill(0);
            } else if filtered_alpha > 0 {
                for k in 0..3 {
                    let c = fixed_round(sums[k]).clamp(0, filtered_alpha);
                    dst[k] = ((c * 255 + filtered_alpha / 2) / filtered_alpha).clamp(0, 255) as u8;
                }
            } else {
                // Degenerate negative-lobe cancellation: positive weighted
                // interpolation from the immediate neighbors still yields a
                // defined source color wherever coverage is nonzero.
                let fx = if x % 2 == 0 { 3 } else { 1 };
                let fy = if y % 2 == 0 { 3 } else { 1 };
                let bw = [(4 - fx) * (4 - fy), fx * (4 - fy), (4 - fx) * fy, fx * fy];
                let mut m = 0u32;
                let mut c = [0u32; 3];
                for (pixel, weight) in nearby.iter().zip(bw) {
                    let premul_weight = u32::from(pixel[3]) * weight;
                    m += premul_weight;
                    for k in 0..3 {
                        c[k] += u32::from(pixel[k]) * premul_weight;
                    }
                }
                for k in 0..3 {
                    dst[k] = ((c[k] + m / 2) / m.max(1)).min(255) as u8;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_enhance_validates_before_allocation() {
        let a = RgbaImage::from_pixel(2, 2, Rgba([255, 20, 40, 255]));
        assert!(enhance(&a, 0, 0.5).is_err());
        assert!(enhance(&a, 3, 0.5).is_err());
        assert!(enhance(&a, 2, f32::NAN).is_err());
        assert!(enhance(&a, 1, -0.01).is_err());
        assert!(enhance(&RgbaImage::new(0, 1), 1, 0.5).is_err());
        let too_wide = RgbaImage::new(4097, 1);
        assert!(enhance(&too_wide, 2, 0.5).is_err());
    }

    #[test]
    fn image_enhance_keeps_alpha_and_flat_colors() {
        let a = RgbaImage::from_pixel(3, 5, Rgba([90, 140, 230, 17]));
        assert_eq!(enhance(&a, 1, 0.0).unwrap(), a);
        assert_eq!(enhance(&a, 1, 1.0).unwrap(), a);
        let b = enhance(&a, 2, 0.8).unwrap();
        assert_eq!(b.dimensions(), (6, 10));
        assert!(b.pixels().all(|p| p.0 == [90, 140, 230, 17]));
    }

    #[test]
    fn image_enhance_denoises_flats_without_blurring_hard_edges() {
        let a = RgbaImage::from_fn(32, 32, |x, y| {
            let base = if x < 16 { 60 } else { 196 };
            let d = if (x + y) % 2 == 0 { 5 } else { -5 };
            let n = (base + d) as u8;
            Rgba([n, n, n, 255])
        });
        let b = enhance(&a, 1, 1.0).unwrap();
        let error = |im: &RgbaImage| -> u32 {
            (2..30)
                .map(|y| {
                    (2..14)
                        .map(|x| u32::from(im.get_pixel(x, y).0[0].abs_diff(60)))
                        .sum::<u32>()
                        + (18..30)
                            .map(|x| u32::from(im.get_pixel(x, y).0[0].abs_diff(196)))
                            .sum::<u32>()
                })
                .sum()
        };
        assert!(error(&b) < error(&a));
        assert!(b.get_pixel(15, 15).0[0] < 85);
        assert!(b.get_pixel(16, 15).0[0] > 175);
    }

    #[test]
    fn image_enhance_premultiplies_during_resize() {
        // The hidden RGB under alpha zero is green. Nonzero output coverage
        // should be red only, not a green fringe.
        let a = RgbaImage::from_fn(4, 2, |x, _| {
            if x < 2 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 255, 0, 0])
            }
        });
        let b = enhance(&a, 2, 1.0).unwrap();
        assert!(b
            .pixels()
            .filter(|p| p.0[3] > 0)
            .all(|p| p.0[0] >= 250 && p.0[1] == 0 && p.0[2] == 0));
        assert!(b.pixels().any(|p| p.0[3] > 0 && p.0[3] < 255));
        assert_eq!(b.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
}
