//! Alpha contours, illumination and print screens. Coordinates are sample
//! centers on the current premultiplied raster, with layer-relative anchors.
use super::kernels::{blend, color, gaussian, luminance, map_rgb, mix, ramp, straight};
use super::patterns::smooth_noise3;
use super::{fx, Effect, Grid, Rgba, RgbaImage};
use eframe::egui::{vec2, Vec2};
mod lights;
pub(super) use lights::sweep;
mod print;

type Paint = [f32; 4];

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    if src.width() == 0 || src.height() == 0 {
        return src.clone();
    }
    match fx::key(e) {
        "glow" | "outline" | "innerglow" => halo(src, e, f, g),
        "contourlines" | "contourgradient" => contour(src, e, f, g),
        "electricedges" => electric(src, e, f, g),
        "roughenedges" => rough(src, e, f, g),
        "smoothbevel" => lights::bevel(src, e, f, g),
        "lightsweep" => {
            let mut out = src.clone();
            sweep(&mut out, e, f, g);
            out
        }
        "edgeglow" | "glowscan" => lights::radiance(src, e, f, g),
        "halftone" | "halftonelines" | "cmykhalftone" => print::screen(src, e, f, g),
        "ascii" | "pixeltiles" => print::tiles(src, e, f, g),
        _ => unreachable!(),
    }
}
pub(super) fn padding(e: &Effect, f: f32, unit: f32) -> f32 {
    let v = |k, d| fx::value(e, k, f, d);
    let size = match fx::key(e) {
        "glow" => v("radius", 100.) * (1. + v("spread", 0.)),
        "outline" => v("radius", 5.),
        "contourlines" => {
            v("offset", 0.) + v("blur", 20.) * v("count", 1.).ceil() + v("width", 3.) * 0.5
        }
        "contourgradient" => v("offset", 0.) + v("blur", 25.),
        "electricedges" => electric_reach(e, f) * 2.,
        "edgeglow" | "glowscan" => lights::support(e, f),
        _ => 0.,
    };
    (size * unit).ceil()
}
fn electric_reach(e: &Effect, f: f32) -> f32 {
    fx::value(e, "blur", f, 30.) * fx::value(e, "distance", f, 0.3) / 0.3
}
fn lerp(a: Paint, b: Paint, t: f32) -> Paint {
    std::array::from_fn(|i| mix(a[i], b[i], t))
}
fn scaled(mut a: Paint, t: f32) -> Paint {
    a[3] = (a[3] * t).clamp(0., 1.);
    a
}
fn over(a: Paint, b: Paint) -> Paint {
    let alpha = a[3] + b[3] * (1. - a[3]);
    let mut out = lerp(b, a, a[3] / alpha.max(1e-8));
    out[3] = alpha;
    out
}
fn at(x: u32, y: u32) -> Vec2 {
    vec2(x as f32 + 0.5, y as f32 + 0.5)
}
fn unit_range(t: f32) -> f32 {
    t.clamp(0., 1.)
}

// Exact Euclidean distances to covered pixel centers (or to transparent
// centers for an inset). A row sweep finds horizontal distances. Each
// resulting squared distance defines a parabola down its column. Keep
// only candidates on their lower envelope, so work is linear in area.
fn distance(src: &RgbaImage, inside: bool, square: bool) -> Vec<f32> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let far = (w + h + 2) as f32;
    let mut field: Vec<f32> = src
        .pixels()
        .map(|p| if (p[3] > 0) != inside { 0. } else { far })
        .collect();
    if square {
        // Chessboard distance, with the same transparent exterior as the inset.
        for rev in [false, true] {
            for j in 0..field.len() {
                let i = if rev { field.len() - 1 - j } else { j };
                let (x, y) = (i % w, i / w);
                if x == 0 || x + 1 == w || y == 0 || y + 1 == h {
                    field[i] = field[i].min(1.);
                } else {
                    let s = if rev { i + 1 } else { i - 1 };
                    let u = if rev { i + w } else { i - w };
                    field[i] = field[i]
                        .min(1. + field[s].min(field[u - 1]).min(field[u]).min(field[u + 1]));
                }
            }
        }
    } else {
        let outside = if inside { 0. } else { far };
        for row in field.chunks_exact_mut(w) {
            let mut d = outside;
            for v in row.iter_mut() {
                d = (*v).min(d + 1.);
                *v = d;
            }
            d = outside;
            for v in row.iter_mut().rev() {
                d = (*v).min(d + 1.);
                *v = d * d;
            }
        }
        let mut envelope = Vec::<(f32, f32, f32)>::with_capacity(h);
        for x in 0..w {
            envelope.clear();
            for y in 0..h {
                let c = field[y * w + x];
                let q = y as f32;
                let mut start = f32::NEG_INFINITY;
                while let Some(&(p, b, bound)) = envelope.last() {
                    start = (q + p + (c - b) / (q - p)) * 0.5;
                    if start > bound {
                        break;
                    }
                    envelope.pop();
                }
                envelope.push((q, c, start));
            }
            let mut j = 0;
            for y in 0..h {
                let q = y as f32;
                while j + 1 < envelope.len() && envelope[j + 1].2 <= q {
                    j += 1;
                }
                let (p, b, _) = envelope[j];
                let d = ((q - p).powi(2) + b).sqrt();
                field[y * w + x] = if inside {
                    d.min((y + 1).min(h - y) as f32)
                } else if d >= far {
                    f32::INFINITY
                } else {
                    d
                };
            }
        }
    }
    for d in &mut field {
        *d = (*d - 0.5).max(0.);
    }
    field
}
fn halo(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let inner = key == "innerglow";
    let outline = key == "outline";
    let v = |k, d| fx::value(e, k, f, d);
    let r = if inner {
        v("blur", 30.)
    } else {
        v("radius", if outline { 5. } else { 100. }) * (1. + v("spread", 0.))
    } * g.unit;
    if r <= 0. {
        return src.clone();
    }
    let style = v("style", if inner { 1. } else { 0. }) as i32;
    let opacity = if inner {
        v("opacity", 1.) * v("intensity", 1.)
    } else if outline {
        1.
    } else {
        v("alpha", 0.75)
    };
    let hard = if outline {
        1.
    } else {
        v("hardness", if inner { 0.2 } else { 0.5 })
    };
    let mode = if inner && style == 0 {
        if v("blend", 0.) < 0.5 {
            2
        } else {
            0
        }
    } else {
        v("blendMode", 2.) as i32
    };
    let ink = fx::tint(
        e,
        "color",
        f,
        if outline {
            0xff000000
        } else if inner {
            0xffffffff
        } else {
            0xffffffaa
        },
    );
    let d = distance(src, inner, inner && v("corners", 0.) >= 0.5);
    let mut out = src.clone();
    for (i, p) in out.pixels_mut().enumerate() {
        let c = straight(*p);
        let softness = (r * (1. - hard)).max(1.);
        let mut t = ramp(r - d[i] - (softness - 1.) * 0.5, softness);
        if outline && style == 2 {
            t *= ramp((d[i] / r * 3.).fract() - 0.4, 1. / r);
        }
        let tint = if inner || (!outline && p[3] != 0 && p[3] != 255) {
            map_rgb(ink, |x, k| blend(c[k], x, mode))
        } else {
            ink
        };
        *p = if inner {
            color(map_rgb(c, |x, k| {
                mix(x, tint[k], unit_range(t * opacity * ink[3]))
            }))
        } else if outline && style == 1 {
            color(over(scaled(ink, t), c))
        } else {
            color(over(c, scaled(tint, t * opacity)))
        };
    }
    out
}
fn contour(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let lines = fx::key(e) == "contourlines";
    let v = |k, d| fx::value(e, k, f, d);
    let a = fx::tint(
        e,
        if lines { "color" } else { "color1" },
        f,
        if lines { 0xffffffff } else { 0xffff3c6e },
    );
    let b = fx::tint(e, "color2", f, 0xff3cc8ff);
    let width = v("blur", if lines { 20. } else { 25. }) * g.unit;
    let offset = v("offset", 0.) * g.unit;
    let count = v("count", 1.).round();
    let phase = v("phase", 0.).rem_euclid(1.);
    let half = v("width", 3.) * g.unit * 0.5;
    let fade = v("fade", 0.) > 0.;
    let alpha = v("alpha", 1.);
    let fill = v("fill", 1.);
    let soft = v("spread", 0.) < 0.5;
    let mut field = distance(src, false, false);
    if soft && width > 1. {
        // Blur softens and rounds small features near the silhouette.
        let blurred = gaussian(src, (width / 6.).min(40.));
        for (d, p) in field.iter_mut().zip(blurred.pixels()) {
            *d += p[3] as f32 / 255. * width * 0.1;
        }
    }
    let mut out = src.clone();
    for ((p, original), d) in out.pixels_mut().zip(src.pixels()).zip(field) {
        let base = straight(*original);
        let q = d - offset;
        let t = unit_range(q / width.max(1e-6));
        let ink = if lines && half > 0. {
            let index = (q / width + phase).round().clamp(1., count);
            let delta = (q - (index - phase) * width).abs();
            scaled(
                a,
                ramp(half - delta, 1.) * if fade { 1. - (index - 1.) / count } else { 1. },
            )
        } else if !lines && width > 0. {
            let coverage = ramp(q, 1.) * ramp(width - q, 1.);
            scaled(
                lerp(a, b, if soft { ramp(t - 0.5, 1.) } else { t }),
                coverage * if fade { 1. - t } else { 1. },
            )
        } else {
            [0.; 4]
        };
        *p = color(over(
            scaled(base, fill),
            scaled(ink, alpha * (1. - base[3])),
        ));
    }
    out
}

fn turbulence(mut p: Vec2, z: f32, seed: u32, octaves: usize) -> f32 {
    let (mut sum, mut amp, mut norm) = (0., 1., 0.);
    for i in 0..octaves {
        sum += amp * smooth_noise3(p.x, p.y, z, seed.wrapping_add(i as u32));
        norm += amp;
        amp *= 0.55;
        p = vec2(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6);
    }
    sum / norm
}
fn rough(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let edge = v("blur", 12.) * g.unit;
    let strength = v("strength", 0.2);
    if edge <= 0. || strength <= 0. {
        return src.clone();
    }
    let freq = v("detail", 1.) / (32. * g.unit);
    let octaves = v("octaves", 6.).round().clamp(1., 9.) as usize;
    let z = v("evolution", 0.);
    let seed = v("seed", 0.).to_bits();
    let field = distance(src, true, false);
    let mut out = src.clone();
    for ((x, y, p), d) in out.enumerate_pixels_mut().zip(field) {
        if p[3] == 0 || d > edge {
            continue;
        }
        let q = (at(x, y) - g.content.min.to_vec2()) * freq;
        let displacement = edge * unit_range(strength * turbulence(q, z, seed, octaves) * 2.);
        *p = color(scaled(straight(*p), ramp(d - displacement, 1.)));
    }
    out
}
fn electric(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let reach = electric_reach(e, f) * g.unit;
    let thickness = v("thickness", 0.8);
    let strength = v("strength", 0.42);
    let seed = v("seed", 0.).to_bits();
    let z = v("evolution", 0.);
    let detail = v("detail", 2.);
    let distortion = v("distortion", 0.5);
    let arc = fx::tint(e, "color", f, 0xffffffff);
    let aura = fx::tint(e, "glowColor", f, 0xff3c8cff);
    let mask = fx::tint(e, "maskColor", f, 0xffff3cdc);
    let mask_strength = v("maskStrength", 0.);
    let mask_z = v("maskEvolution", 0.);
    let mask_freq = v("maskScale", 1.) / 60.;
    let mask_seed = v("maskSeed", 0.).to_bits();
    let fill = v("fill", 1.);
    let glow = v("glow", 0.5);
    let alpha = v("alpha", 1.);
    let contours = v("contours", 0.) >= 0.5;
    let count = v("count", 20.);
    let offset = v("phase", 0.);
    let axis = Vec2::angled(v("contourAngle", 0.).to_radians());
    let line = if v("contourStyle", 0.) > 0. {
        0.045
    } else {
        0.14
    };
    let d = distance(src, false, false);
    let inside = if contours {
        distance(src, true, false)
    } else {
        Vec::new()
    };
    let mut out = src.clone();
    for (i, (x, y, p)) in out.enumerate_pixels_mut().enumerate() {
        let base = straight(*p);
        if d[i] > reach * 2. {
            continue;
        }
        *p = color(scaled(base, fill));
        if (!contours && base[3] == 1.) || strength <= 0. {
            continue;
        }
        let q = (at(x, y) - g.content.min.to_vec2()) / g.unit;
        let n = turbulence(q * ((detail + 0.5) / 64.), z, seed, 5) * 2. - 1.;
        let shape = reach * (0.4 + distortion * n * 0.75).max(0.);
        let delta = (d[i] - shape).abs();
        let radius = g.unit * (0.35 + thickness * thickness * 3.);
        let core = ramp(radius - delta, 1.);
        let fringe = (-delta / (reach * 0.23 + radius)).exp();
        let m = if mask_strength > 0. {
            mask_strength
                * ramp(
                    smooth_noise3(q.x * mask_freq, q.y * mask_freq, mask_z, mask_seed) - 0.5,
                    0.4,
                )
        } else {
            0.
        };
        let mut band = 0.;
        if contours && base[3] > 0. && count > 0. {
            let u = (inside[i] + shape + q.dot(axis) * g.unit * 0.18) * count
                / g.content.size().min_elem().max(1.)
                + offset;
            band = ramp(line - (u - u.round()).abs(), 0.05) * base[3];
        }
        let main = scaled(
            lerp(arc, mask, m),
            alpha * strength * 2. * (core * (1. - base[3]) + band) * (1. - m * 0.7),
        );
        let halo = scaled(
            aura,
            glow * strength * 3. * fringe * (1. - base[3]) * (1. - m),
        );
        *p = color(over(main, over(halo, scaled(base, fill))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::filter_chart;
    use serde_json::json;
    fn mask() -> RgbaImage {
        RgbaImage::from_fn(96, 96, |x, y| {
            if (24..72).contains(&x)
                && (24..72).contains(&y)
                && !((42..54).contains(&x) && (42..54).contains(&y))
            {
                Rgba([90, 90, 90, 255])
            } else {
                Rgba([0; 4])
            }
        })
    }
    fn wedge() -> RgbaImage {
        RgbaImage::from_fn(120, 48, |x, _| {
            let c = ((x / 24) * 63) as u8;
            Rgba([c, c, c, 255])
        })
    }
    #[test]
    fn ink_glow() {
        let src = mask();
        let render = |r| {
            filter_chart(
                "glow",
                json!({"radius":r,"hardness":0,"color":"#ff0000"}),
                &src,
                0.,
            )
        };
        let a = render(10);
        assert_eq!(a[(32, 32)], src[(32, 32)]);
        assert!(a[(23, 32)][0] > a[(18, 32)][0] && a[(18, 32)][0] > 0);
        assert_eq!(a[(18, 32)][1], 0);
        assert_eq!(render(4)[(18, 32)][3], 0);
    }
    #[test]
    fn ink_outline() {
        let a = filter_chart("outline", json!({"radius":3}), &mask(), 0.);
        for (x, alpha) in [(20, 0), (21, 255), (44, 255), (45, 0), (47, 0)] {
            assert_eq!(a[(x, 47)][3], alpha);
        }
        assert_eq!(a[(21, 21)][3], 0);
    }
    #[test]
    fn ink_innerglow() {
        let src = mask();
        let a = filter_chart("innerglow", json!({"blur":6}), &src, 0.);
        assert!(a[(24, 47)][0] > a[(32, 47)][0] && a[(41, 47)][0] > a[(32, 47)][0]);
        assert!(a.pixels().zip(src.pixels()).all(|(p, q)| p[3] == q[3]));
    }
    #[test]
    fn ink_edgeglow() {
        let src = RgbaImage::from_fn(96, 48, |x, _| {
            let v = if x < 24 {
                0
            } else if x < 64 {
                30
            } else {
                255
            };
            Rgba([v, v, v, 255])
        });
        let a = filter_chart("edgeglow", json!({"threshold":0.5,"smoothing":2}), &src, 0.);
        assert_eq!(a[(24, 24)][0], 0);
        assert!(a[(61, 24)][0] > 0 && a[(66, 24)][0] > 0);
    }
    #[test]
    fn ink_contourlines() {
        let src = mask();
        let render = |phase| {
            filter_chart(
                "contourlines",
                json!({"spread":1,"blur":6,"count":3,"width":2,"phase":phase}),
                &src,
                0.,
            )
        };
        let a = render(0.);
        let bands: Vec<_> = (0..24).filter(|&x| a[(x, 36)][3] > 128).collect();
        assert_eq!(bands, vec![5, 6, 11, 12, 17, 18]);
        assert!(render(0.5)[(20, 36)][3] > 128);
    }
    #[test]
    fn ink_contourgradient() {
        let a = filter_chart(
            "contourgradient",
            json!({"color1":"#ff0000","color2":"#0000ff","blur":10,"spread":1,"offset":2}),
            &mask(),
            0.,
        );
        assert_eq!(a[(22, 34)][3], 0);
        assert!(a[(21, 34)][0] > 235 && a[(12, 34)][2] > 235);
        assert_eq!(a[(11, 34)][3], 0);
    }
    #[test]
    fn ink_electricedges() {
        let render = |evo, thickness| {
            filter_chart(
                "electricedges",
                json!({"evolution":evo,"thickness":thickness,"blur":12,"glow":0}),
                &mask(),
                0.,
            )
        };
        let a = render(0, 1);
        let coverage = |im: &RgbaImage| im.pixels().filter(|p| p[3] > 0).count();
        assert!(coverage(&a) > coverage(&render(0, 0)));
        assert_ne!(a, render(1, 1));
        assert_eq!(a, render(0, 1));
        assert_eq!(a[(2, 48)][3], 0);
    }
    #[test]
    fn ink_glowscan() {
        let src = RgbaImage::from_fn(100, 48, |x, _| {
            let v = (x * 255 / 100) as u8;
            Rgba([v, v, v, 255])
        });
        let peak = |t| {
            let a = filter_chart("glowscan", json!({"threshold":t,"fill":0}), &src, 0.);
            (0..100).max_by_key(|&x| a[(x, 22)][3]).unwrap()
        };
        assert!((24..=26).contains(&peak(0.25)));
        assert!((74..=76).contains(&peak(0.75)));
    }
    #[test]
    fn ink_smoothbevel() {
        let render = |a| {
            filter_chart(
                "smoothbevel",
                json!({"blur":8,"angle_d":a,"intensity_s":0}),
                &mask(),
                0.,
            )
        };
        let a = render(0);
        assert!(a[(71, 32)][0] > a[(24, 32)][0]);
        assert_eq!(a[(71, 32)], render(180)[(24, 32)]);
    }
    #[test]
    fn ink_roughenedges() {
        let src = mask();
        let render = |seed| {
            filter_chart(
                "roughenedges",
                json!({"seed":seed,"blur":5,"strength":0.5}),
                &src,
                0.,
            )
        };
        let a = render(1);
        assert_eq!(a[(32, 32)], src[(32, 32)]);
        assert!(a[(24, 32)][3] < 255);
        assert_ne!(a, render(2));
        assert_eq!(a, render(1));
    }
    fn density(a: &RgbaImage) -> [usize; 5] {
        let mut counts = [0; 5];
        for (x, _, p) in a.enumerate_pixels() {
            if p[0] < 128 {
                counts[(x / 24) as usize] += 1;
            }
        }
        counts
    }
    #[test]
    fn ink_halftone() {
        let a = filter_chart(
            "halftone",
            json!({"style":2,"amount":6,"angle":0}),
            &wedge(),
            0.,
        );
        assert!(density(&a).windows(2).all(|p| p[0] > p[1]));
    }
    #[test]
    fn ink_halftonelines() {
        let a = filter_chart("halftonelines", json!({"amount":6,"angle":0}), &wedge(), 0.);
        assert!(density(&a).windows(2).all(|p| p[0] > p[1]));
        for x in 48..64 {
            assert_eq!(a[(x, 0)], a[(x + 8, 5)]);
        }
    }
    #[test]
    fn ink_cmykhalftone() {
        let src = RgbaImage::from_fn(96, 48, |x, _| {
            Rgba(
                [
                    [0, 255, 255, 255],
                    [255, 0, 255, 255],
                    [255, 255, 0, 255],
                    [128, 128, 128, 255],
                ][(x / 24) as usize],
            )
        });
        let render = |k| filter_chart("cmykhalftone", json!({"amount":6,"black":k}), &src, 0.);
        let a = render(1);
        for x in [12, 36, 60] {
            assert_eq!(a[(x, 24)], src[(x, 24)]);
        }
        assert!((72..96).all(|x| a[(x, 24)][0] == a[(x, 24)][1]));
        assert_ne!(a, render(0));
    }
    #[test]
    fn ink_ascii() {
        let a = filter_chart(
            "ascii",
            json!({"charset":4,"characters":" #","colorMode":1,"backgroundMode":0,"cell":12}),
            &wedge(),
            0.,
        );
        assert!((0..24).all(|x| a[(x, 12)][3] == 0));
        let pixels = a
            .enumerate_pixels()
            .filter(|(x, _, p)| *x >= 96 && p[3] > 0)
            .count();
        assert!(pixels > 0 && pixels < 24 * 48);
    }
    #[test]
    fn ink_pixeltiles() {
        let a = filter_chart("pixeltiles", json!({"tile":12,"pattern":3}), &wedge(), 0.);
        assert!(density(&a).windows(2).all(|p| p[0] > p[1]));
        for y in 0..12 {
            for x in 48..60 {
                assert_eq!(a[(x, y)], a[(x + 12, y + 12)]);
            }
        }
    }
    #[test]
    fn ink_lightsweep() {
        let src = RgbaImage::from_pixel(96, 96, Rgba([64, 64, 64, 255]));
        let render = |angle| {
            filter_chart(
                "lightsweep",
                json!({"angle":angle,"width":8,"softness":6}),
                &src,
                0.,
            )
        };
        let a = render(0);
        assert_eq!(a[(51, 0)][0], 255);
        assert!(a[(54, 0)][0] < 255 && a[(54, 0)][0] > 64);
        assert_eq!(a[(60, 0)][0], 64);
        assert_eq!(a[(51, 0)], render(90)[(0, 51)]);
    }
}
