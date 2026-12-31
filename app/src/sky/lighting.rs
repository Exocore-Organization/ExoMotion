//! Source-aware ambient color matching for sky replacement (not 3D relighting).
//! Sample corresponding confident sky pixels, then transfer a restrained
//! exposure / color-temperature response to the unmasked foreground.
//! No model, external assets, source mutation, or full-frame working buffer.
use image::{GrayImage, Rgba, RgbaImage};

const SAMPLE_EDGE: u32 = 96;
const LUMA_BINS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grade {
    exposure: f32,
    /// Additional monotone highlight shoulder for low/direct-sun-free light.
    shoulder: f32,
    desaturation: f32,
    tint: [f32; 3],
}
#[derive(Clone, Copy)]
struct Sample {
    source: [f32; 3],
    replacement: [f32; 3],
    weight: f32,
}
fn rgb(p: &Rgba<u8>) -> [f32; 3] {
    [p[0] as f32 / 255., p[1] as f32 / 255., p[2] as f32 / 255.]
}
fn lum(p: [f32; 3]) -> f32 {
    (54. * p[0] + 183. * p[1] + 19. * p[2]) / 256.
}
fn sky_like(p: [f32; 3]) -> bool {
    let [r, g, b] = p;
    let l = lum(p);
    let chroma = r.max(g).max(b) - r.min(g).min(b);
    // A second, conservative check prevents tiny manually painted interior
    // patches from inadvertently grading the entire room. Warm vivid skies
    // are accepted, but ordinary flat tan wall colors are not.
    (b > r + 0.055 && b >= g - 0.018 && l > 0.20)
        || (chroma < 0.105 && l > 0.57)
        || (r > g + 0.08 && b > g - 0.035 && l > 0.33)
        || (r > b + 0.26 && r > g + 0.14 && g < b + 0.13 && l > 0.45)
}

#[derive(Clone, Copy)]
struct Stats {
    light: f32,
    chroma: [f32; 3],
}
fn stats(samples: &[Sample], replacement: bool) -> Stats {
    let mut hist = [0.0f32; LUMA_BINS];
    let mut total = 0.;
    for s in samples {
        let c = if replacement { s.replacement } else { s.source };
        let idx = (lum(c) * (LUMA_BINS - 1) as f32).round() as usize;
        hist[idx] += s.weight;
        total += s.weight;
    }
    let quantile = |q: f32| {
        let mut cum = 0.;
        let mut i = 0;
        for (n, v) in hist.iter().enumerate() {
            cum += v;
            i = n;
            if cum >= total * q {
                break;
            }
        }
        i as f32 / (LUMA_BINS - 1) as f32
    };
    // Winsorized average retains mixed cloud/blue sky information while
    // limiting tiny sun glints or very dark cloud outliers. Tint samples
    // from extremes receive a reduced weight.
    let low = quantile(0.10);
    let high = quantile(0.90);
    let mut light = 0.;
    let mut chroma = [0.; 3];
    let mut cw = 0.;
    for s in samples {
        let c = if replacement { s.replacement } else { s.source };
        let l = lum(c);
        light += l.clamp(low, high) * s.weight;
        let w = s.weight * if l < low || l > high { 0.35 } else { 1.0 };
        cw += w;
        for k in 0..3 {
            chroma[k] += (c[k] - l) * w;
        }
    }
    Stats {
        light: light / total.max(0.001),
        chroma: chroma.map(|v| v / cw.max(0.001)),
    }
}

/// Sky conditions describe the intended ambient illumination, not just
/// the average RGB of the background. Night and eclipse specifically need
/// less hard sunlight on bright surfaces; dusk and overcast use a
/// moderate shoulder, while daylight retains the established grade.
#[derive(Clone, Copy)]
struct Mood {
    shoulder_peak: f32,
    saturation_loss: f32,
    low_light: bool,
    cool_bias: [f32; 3],
}
fn mood(preset: &str) -> Mood {
    use crate::sky::SkyCondition::*;
    let plain = Mood {
        shoulder_peak: 0.,
        saturation_loss: 0.,
        low_light: false,
        cool_bias: [0.; 3],
    };
    match crate::sky::condition(preset) {
        Eclipse => Mood {
            shoulder_peak: 2.95,
            saturation_loss: 0.22,
            low_light: true,
            cool_bias: [-0.008, -0.002, 0.015],
        },
        Night => Mood {
            shoulder_peak: 3.55,
            saturation_loss: 0.30,
            low_light: true,
            cool_bias: [-0.024, -0.006, 0.035],
        },
        Moonlight => Mood {
            shoulder_peak: 2.72,
            saturation_loss: 0.25,
            low_light: true,
            cool_bias: [-0.024, -0.008, 0.034],
        },
        Aurora => Mood {
            shoulder_peak: 3.18,
            saturation_loss: 0.25,
            low_light: true,
            cool_bias: [-0.010, 0.002, 0.018],
        },
        Haunted => Mood {
            shoulder_peak: 3.06,
            saturation_loss: 0.26,
            low_light: true,
            cool_bias: [0.; 3],
        },
        Storm => Mood {
            shoulder_peak: 1.65,
            saturation_loss: 0.24,
            low_light: false,
            cool_bias: [-0.008, -0.002, 0.009],
        },
        Fantasy => Mood {
            shoulder_peak: 0.65,
            saturation_loss: 0.08,
            low_light: false,
            cool_bias: [0.; 3],
        },
        Dusk => Mood {
            shoulder_peak: 1.12,
            saturation_loss: 0.13,
            low_light: false,
            cool_bias: [0.004, -0.002, -0.006],
        },
        Daylight => plain,
    }
}
/// Estimate a bounded camera-independent grade using the same spatial sample
/// for source and replacement skies. Returns None if the confident visible
/// sky sample is too small or doubtful. Stratified sampling is bounded to 9216.
#[cfg(test)]
pub(super) fn estimate(im: &RgbaImage, sky: &RgbaImage, mask: &GrayImage) -> Option<Grade> {
    estimate_for(im, sky, mask, "")
}
pub(super) fn estimate_for(
    im: &RgbaImage,
    sky: &RgbaImage,
    mask: &GrayImage,
    preset: &str,
) -> Option<Grade> {
    let (w, h) = im.dimensions();
    if w == 0 || h == 0 || sky.dimensions() != (w, h) || mask.dimensions() != (w, h) {
        return None;
    }
    let nx = w.min(SAMPLE_EDGE);
    let ny = h.min(SAMPLE_EDGE);
    let count = (nx * ny) as usize;
    let mut samples = Vec::with_capacity(count);
    let mut total = 0.;
    let mut evidence = 0.;
    let mut x_min = w;
    let mut x_max = 0;
    let mut upper = 0.;
    for sy in 0..ny {
        let y = (((2 * sy + 1) as u64 * h as u64) / (2 * ny) as u64) as u32;
        for sx in 0..nx {
            let x = (((2 * sx + 1) as u64 * w as u64) / (2 * nx) as u64) as u32;
            let m = mask.get_pixel(x, y)[0];
            let s = im.get_pixel(x, y);
            let r = sky.get_pixel(x, y);
            if m < 205 || s[3] < 200 || r[3] < 200 {
                continue;
            }
            let source = rgb(s);
            let replacement = rgb(r);
            let weight = (m as f32 / 255.) * (s[3] as f32 / 255.);
            samples.push(Sample {
                source,
                replacement,
                weight,
            });
            total += weight;
            if sky_like(source) {
                evidence += weight;
            }
            if y as f32 / (h as f32) < 0.62 {
                upper += weight;
            }
            x_min = x_min.min(x);
            x_max = x_max.max(x);
        }
    }
    // Only apply broad illumination when there is a useful, horizontal,
    // upper-frame sky sample. A single pin-sized hole is not an illuminant.
    if samples.len() < 12
        || total < count as f32 * 0.013
        || evidence < total * 0.48
        || upper < total * 0.65
        || x_max.saturating_sub(x_min) < w / 7
    {
        return None;
    }
    let a = stats(&samples, false);
    let b = stats(&samples, true);
    let profile = mood(preset);
    // Loss uses the actual visible source and target, not a preset-only
    // multiplier. An already-dark source is not darkened again merely
    // because another moonlit preset was chosen.
    let ratio = ((b.light + 0.06) / (a.light + 0.06)).clamp(0.03, 5.);
    let loss = (1. - ratio).clamp(0., 1.);
    let factor = if profile.low_light { 0.24 } else { 0.50 };
    let min_exposure = if profile.low_light { -0.20 } else { -0.32 };
    let exposure = (((b.light + 0.14) / (a.light + 0.14)).ln() * factor).clamp(min_exposure, 0.24);
    let shoulder = profile.shoulder_peak * loss.powf(0.90);
    let desaturation = profile.saturation_loss * loss * 0.78;
    // Color cast is an ambient approximation, not fully replacing object
    // hues. Relative chroma intentionally separates exposure and temperature.
    let mut tint = std::array::from_fn(|k| {
        ((b.chroma[k] - a.chroma[k]) * 0.34 + profile.cool_bias[k] * loss).clamp(-0.115, 0.115)
    });
    let neutral = lum(tint);
    for t in &mut tint {
        *t = (*t - neutral).clamp(-0.12, 0.12);
    }
    Some(Grade {
        exposure,
        shoulder,
        desaturation,
        tint,
    })
}

impl Grade {
    /// A small EMA is applied only for sequential, confidently aligned
    /// frames. Cut/seek decisions and fresh estimates remain caller-owned.
    pub(super) fn stabilized(self, previous: Self) -> Self {
        let a = 0.26; // ~four-frame response, stable without a source-frame cache.
        Self {
            exposure: previous.exposure + (self.exposure - previous.exposure) * a,
            shoulder: previous.shoulder + (self.shoulder - previous.shoulder) * a,
            desaturation: previous.desaturation + (self.desaturation - previous.desaturation) * a,
            tint: std::array::from_fn(|k| previous.tint[k] + (self.tint[k] - previous.tint[k]) * a),
        }
    }
    pub(super) fn prepare(self, amount: f32) -> Prepared {
        let amount = amount.clamp(0., 1.);
        let e = self.exposure * amount;
        let shoulder = self.shoulder * amount;
        let mut gain = [0.; 256];
        let mut tint_weight = [0.; 256];
        for i in 0..256 {
            let l = i as f32 / 255.;
            // Shadow toe remains clear and near-black unchanged. Bright sky
            // changes affect mids/highlights, rather than a global black layer.
            let base = if e < 0. {
                l * (1. + e * (0.44 + 0.56 * l))
            } else {
                l + e * (1. - l) * (l * 1.4).sqrt().min(1.)
            };
            // Rational monotone shoulder compresses sunny highlights
            // without flattening black-level detail or inverting highlights.
            // It is strongest in daylight-to-night situations.
            // Mix a scene-exposure gain with the rational shoulder. A
            // pure rational shoulder made wave/sand local contrast too
            // weak in real eclipse tests. Most attenuation is now an
            // exposure change, with a smaller nonlinear shoulder and
            // bounded shadow toe to keep dark texture readable.
            let exposure_gain = 1. / (1. + shoulder * 0.48);
            let mapped = if shoulder <= f32::EPSILON {
                base
            } else {
                0.76 * base * exposure_gain
                    + 0.24 * base / (1. + shoulder * base)
                    + 0.23 * (shoulder / (1. + shoulder)) * base * (1. - base).powi(2)
            };
            gain[i] = if l > 0. { mapped / l } else { 1. };
            tint_weight[i] =
                (l * 3.2).min(1.) * (0.32 + 0.68 * l) * (1. - (shoulder * 0.17).min(0.46));
        }
        Prepared {
            gain,
            tint_weight,
            tint: self.tint.map(|t| t * 255. * amount),
            desaturation: self.desaturation * amount,
        }
    }
}

/// Tiny lookup table, independent of image dimensions. Alpha remains intact.
pub(super) struct Prepared {
    gain: [f32; 256],
    tint_weight: [f32; 256],
    tint: [f32; 3],
    desaturation: f32,
}
impl Prepared {
    #[inline]
    pub(super) fn pixel(&self, mut p: Rgba<u8>) -> Rgba<u8> {
        if p[3] == 0 {
            return p;
        }
        let i = ((54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32 + 128) / 256) as usize;
        let sat = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
        let cast = self.tint_weight[i] * (1. - sat as f32 / 255. * 0.48);
        for k in 0..3 {
            // Soft guard prevents clipping highlights when brightening colored
            // paint; shadow/color detail is retained by monotonic gain.
            let original = p[k] as f32 * self.gain[i];
            let gray = i as f32 * self.gain[i];
            let toned = original + (gray - original) * self.desaturation;
            let tinted = toned + self.tint[k] * cast;
            p[k] = tinted.round().clamp(0., 255.) as u8;
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;
    fn fixture(sky: [u8; 3], ground: [u8; 3]) -> (RgbaImage, GrayImage) {
        let (w, h) = (120, 90);
        let mask = GrayImage::from_fn(w, h, |_, y| Luma([if y < 45 { 255 } else { 0 }]));
        let im = RgbaImage::from_fn(w, h, |x, y| {
            let c = if y < 45 {
                sky
            } else {
                ground.map(|v| v.saturating_sub((x % 13) as u8))
            };
            Rgba([c[0], c[1], c[2], if x == 1 { 128 } else { 255 }])
        });
        (im, mask)
    }
    #[test]
    fn sky_lighting_dusk_and_warmth_are_restrained() {
        let (im, mask) = fixture([95, 163, 230], [205, 194, 174]);
        let replacement = RgbaImage::from_pixel(120, 90, Rgba([193, 92, 80, 255]));
        let g = estimate(&im, &replacement, &mask).unwrap();
        let a = im.get_pixel(30, 70);
        let b = g.prepare(1.).pixel(*a);
        assert!(lum(rgb(&b)) < lum(rgb(a)) && lum(rgb(&b)) > 0.48);
        assert!(b[0] as i32 - b[2] as i32 > a[0] as i32 - a[2] as i32);
        assert_eq!(g.prepare(0.).pixel(*a), *a);
        assert_eq!(
            g.prepare(1.).pixel(Rgba([0, 0, 0, 128])),
            Rgba([0, 0, 0, 128])
        );
        let a = im.get_pixel(1, 70);
        assert_eq!(g.prepare(1.).pixel(*a)[3], 128);
        assert_ne!(
            g.prepare(1.).pixel(*im.get_pixel(30, 70)),
            g.prepare(1.).pixel(*im.get_pixel(35, 70))
        );
    }
    #[test]
    fn sky_lighting_daylight_increases_visible_luma() {
        let (im, mask) = fixture([76, 85, 161], [106, 112, 120]);
        let replacement = RgbaImage::from_pixel(120, 90, Rgba([183, 214, 245, 255]));
        let g = estimate(&im, &replacement, &mask).unwrap();
        assert!(g.exposure > 0.0);
        let a = im.get_pixel(30, 70);
        assert!(lum(rgb(&g.prepare(1.).pixel(*a))) > lum(rgb(a)));
    }
    #[test]
    fn sky_lighting_insufficient_or_interior_samples_are_neutral() {
        let (blue, _) = fixture([70, 150, 228], [120, 117, 105]);
        let replace = RgbaImage::from_pixel(120, 90, Rgba([188, 93, 77, 255]));
        let mask = GrayImage::new(120, 90);
        assert!(estimate(&blue, &replace, &mask).is_none());
        let small =
            GrayImage::from_fn(120, 90, |x, y| Luma([if x < 4 && y < 4 { 255 } else { 0 }]));
        assert!(estimate(&blue, &replace, &small).is_none());
        let interior = RgbaImage::from_pixel(120, 90, Rgba([169, 120, 75, 255]));
        // A tiny manual correction should not color the room.
        assert!(estimate(&interior, &replace, &small).is_none());
        let broad = GrayImage::from_fn(120, 90, |_, y| Luma([if y < 45 { 255 } else { 0 }]));
        assert!(estimate(&interior, &replace, &broad).is_none());
    }
    #[test]
    fn sky_lighting_night_eclipse_are_distinct_from_daylight_and_sunset() {
        let (im, mask) = fixture([94, 173, 233], [222, 210, 188]);
        let day = RgbaImage::from_pixel(120, 90, Rgba([95, 174, 233, 255]));
        let dusk = RgbaImage::from_pixel(120, 90, Rgba([190, 106, 107, 255]));
        let moon = RgbaImage::from_pixel(120, 90, Rgba([32, 39, 78, 255]));
        let bright = *im.get_pixel(13, 70);
        let du = estimate_for(&im, &dusk, &mask, "sunset-rose")
            .unwrap()
            .prepare(0.65)
            .pixel(bright);
        let da = estimate_for(&im, &day, &mask, "essential-clear")
            .unwrap()
            .prepare(0.65)
            .pixel(bright);
        let mn = estimate_for(&im, &moon, &mask, "moonlit-silver")
            .unwrap()
            .prepare(0.65)
            .pixel(bright);
        let ec = estimate_for(&im, &moon, &mask, "haunted-eclipse")
            .unwrap()
            .prepare(0.65)
            .pixel(bright);
        let nt = estimate_for(&im, &moon, &mask, "night-starlit")
            .unwrap()
            .prepare(0.65)
            .pixel(bright);
        let original = lum(rgb(&bright));
        assert!(lum(rgb(&da)) / original > 0.95);
        assert!(lum(rgb(&du)) / original > 0.72);
        for out in [mn, ec, nt] {
            let ratio = lum(rgb(&out)) / original;
            assert!(
                (0.30..0.68).contains(&ratio),
                "Low light should differ visibly without a blackout: {ratio}"
            );
            assert_eq!(out[3], bright[3]);
        }
        assert!(lum(rgb(&nt)) < lum(rgb(&mn)));
        let g = estimate_for(&im, &moon, &mask, "night-starlit").unwrap();
        assert_eq!(g.prepare(0.).pixel(bright), bright);
        let graded = g.prepare(0.65);
        let shadow = Rgba([35, 35, 35, 255]);
        let high = Rgba([238, 238, 238, 255]);
        let shadow_ratio = lum(rgb(&graded.pixel(shadow))) / lum(rgb(&shadow));
        let highlight_ratio = lum(rgb(&graded.pixel(high))) / lum(rgb(&high));
        assert!(
            shadow_ratio > highlight_ratio + 0.10,
            "Retain shadow detail while suppressing hard sun"
        );
        assert!(shadow_ratio > 0.60);
        let mut last = 0.;
        for v in 0..=255 {
            let value = lum(rgb(&graded.pixel(Rgba([v, v, v, 255]))));
            assert!(
                value + 0.004 >= last,
                "Grayscale highlight curve must remain monotonic"
            );
            last = value;
        }
    }
    #[test]
    fn sky_lighting_dusk_and_storm_soften_direct_sun_without_blackout() {
        let (im, mask) = fixture([94, 173, 233], [222, 210, 188]);
        let gray = RgbaImage::from_pixel(120, 90, Rgba([95, 100, 110, 255]));
        let sun = *im.get_pixel(13, 70);
        let plain = estimate_for(&im, &gray, &mask, "essential-clear")
            .unwrap()
            .prepare(0.65)
            .pixel(sun);
        let dusk = estimate_for(&im, &gray, &mask, "sunset-rose")
            .unwrap()
            .prepare(0.65)
            .pixel(sun);
        let storm = estimate_for(&im, &gray, &mask, "storm-slate")
            .unwrap()
            .prepare(0.65)
            .pixel(sun);
        let reference = lum(rgb(&sun));
        let a = lum(rgb(&plain)) / reference;
        let b = lum(rgb(&dusk)) / reference;
        let c = lum(rgb(&storm)) / reference;
        assert!(
            a > b && b > c,
            "Dusk/storm must suppress direct sun: {a} {b} {c}"
        );
        assert!(b > 0.60 && c > 0.55, "Moderate profiles must stay readable");
    }
    #[test]
    fn sky_lighting_existing_dark_source_is_not_doubly_darkened() {
        let (im, mask) = fixture([70, 100, 160], [91, 99, 108]);
        let similar = RgbaImage::from_pixel(120, 90, Rgba([70, 100, 160, 255]));
        let prepared = estimate_for(&im, &similar, &mask, "night-indigo")
            .unwrap()
            .prepare(0.65);
        let p = *im.get_pixel(13, 70);
        assert_eq!(
            prepared.pixel(p),
            p,
            "Changing between equally exposed skies should not introduce a fixed darkness"
        );
    }
    #[test]
    fn sky_lighting_stabilizes_coefficient_jitter() {
        let a = Grade {
            exposure: -0.25,
            shoulder: 1.2,
            desaturation: 0.1,
            tint: [0.1, 0.01, -0.08],
        };
        let b = Grade {
            exposure: -0.16,
            shoulder: 0.4,
            desaturation: 0.05,
            tint: [0.04, 0.0, -0.05],
        };
        let s = b.stabilized(a);
        assert!((s.exposure - a.exposure).abs() < (b.exposure - a.exposure).abs() * 0.3);
        assert!((s.tint[0] - a.tint[0]).abs() < (b.tint[0] - a.tint[0]).abs() * 0.3);
    }
}
