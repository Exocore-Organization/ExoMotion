//! Matte decisions operate on straight colors. Alpha stays premultiplied in
//! the image, including at partially covered edges and through stacked keys.
use super::kernels::{color, luminance, map_rgb, mix, ramp, rectangular, shade_all, straight};
use super::{fx, Effect, Grid, RgbaImage};
use eframe::egui::{pos2, Vec2};

type Sample = [f32; 4];

fn distance(a: Sample, b: Sample, luma: f32) -> f32 {
    let y = luminance(a) - luminance(b);
    let blue = (a[2] - b[2] - y) * 0.564;
    let red = (a[0] - b[0] - y) * 0.713;
    (blue * blue + red * red + (y * luma).powi(2)).sqrt()
}

fn key_colors(src: &mut RgbaImage, e: &Effect, frame: f32) {
    let keys = [1, 2, 3, 4].map(|i| {
        let v = |k, d| fx::value(e, &format!("c{i}{k}"), frame, d);
        (
            v("active", if i < 3 { 1. } else { 0. }) >= 0.5,
            v("mode", 0.) >= 0.5,
            fx::tint(e, &format!("c{i}color"), frame, 0xff00ff00),
            v("threshold", 0.1),
            v("feather", 0.05),
            v("luma", 0.25),
        )
    });
    let mask = fx::value(e, "showMask", frame, 0.) >= 0.5;
    shade_all(src, |mut c| {
        let mut remove = 0_f32;
        let mut protect = 0_f32;
        for &(active, include, target, threshold, feather, luma) in &keys {
            if !active {
                continue;
            }
            let weight = ramp(
                threshold + feather * 0.5 - distance(c, target, luma),
                feather,
            );
            if include {
                protect = protect.max(weight);
            } else {
                remove = remove.max(weight);
            }
        }
        let coverage = 1. - remove * (1. - protect);
        if mask {
            [coverage, 0., 0., c[3]]
        } else {
            c[3] *= coverage;
            c
        }
    });
}

// Inside distance in eighths of a sample. Two chamfer scans give a bounded,
// linear-cost approximation to a circular erosion, independent of the radius.
// The outside of the texture is transparent. Keep fractional coverage at edges.
fn inside(src: &RgbaImage) -> Vec<u16> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let mut field = Vec::with_capacity(w * h);
    for (i, p) in src.pixels().enumerate() {
        let x = i % w;
        let mut a = if p[3] == 0 {
            0
        } else if p[3] < 255 {
            (u16::from(p[3]) * 8).div_ceil(255)
        } else if x == 0 || x + 1 == w || i < w || i >= w * (h - 1) {
            8
        } else {
            u16::MAX
        };
        if a > 8 {
            a = a
                .min(u16::saturating_add(field[i - 1], 8))
                .min(u16::saturating_add(field[i - w], 8))
                .min(u16::saturating_add(field[i - w - 1], 11))
                .min(u16::saturating_add(field[i - w + 1], 11));
        }
        field.push(a);
    }
    for i in (0..field.len()).rev() {
        if field[i] > 8 {
            field[i] = field[i]
                .min(field[i + 1].saturating_add(8))
                .min(field[i + w].saturating_add(8))
                .min(field[i + w - 1].saturating_add(11))
                .min(field[i + w + 1].saturating_add(11));
        }
    }
    field
}

fn interior(d: u16, width: f32, feather: f32) -> f32 {
    ramp(d as f32 / 8. - 0.5 - width, (2. * width * feather).max(1.))
}

// Project donor chroma onto the target luminance plane. Compress gamut
// along the chroma ray instead of clipping channels and shifting brightness.
pub(super) fn transfer(c: Sample, donor: Sample, amount: f32) -> Sample {
    let y = luminance(c);
    let base = luminance(donor);
    let mut scale = 1_f32;
    for &v in &donor[..3] {
        let d = v - base;
        if d > 0. {
            scale = scale.min((1. - y) / d);
        }
        if d < 0. {
            scale = scale.min(-y / d);
        }
    }
    map_rgb(c, |v, i| mix(v, y + (donor[i] - base) * scale, amount))
}

pub(super) fn fringe(src: &mut RgbaImage, scene: &RgbaImage, e: &Effect, frame: f32, g: Grid) {
    let width = fx::value(e, "thickness", frame, 5.).clamp(0., 200.) * g.unit;
    if width <= 0. {
        return;
    }
    let feather = fx::value(e, "feather", frame, 0.5);
    let keep = [1, 2, 3].map(|i| {
        (
            fx::tint(e, &format!("excludeColor{i}"), frame, 0xffdd7755),
            fx::value(e, &format!("threshold{i}"), frame, 0.),
        )
    });
    let field = inside(src);
    for ((p, b), d) in src.pixels_mut().zip(scene.pixels()).zip(field) {
        if p[3] == 0 || b[3] == 0 {
            continue;
        }
        let amount = (1. - interior(d, width, feather)) * e.strength.clamp(0., 1.);
        if amount <= 0. {
            continue;
        }
        let c = straight(*p);
        if keep.iter().any(|&(t, r)| r > 0. && distance(c, t, 1.) <= r) {
            continue;
        }
        *p = color(transfer(c, straight(*b), amount * b[3] as f32 / 255.));
    }
}

fn propagate(src: &mut RgbaImage, strength: f32, g: Grid) {
    if strength <= 0. {
        return;
    }
    let field = inside(src);
    // Strength is relative to layer size. A narrow feature still needs a
    // donor even when the requested width exceeds its complete inradius.
    let deepest = field.iter().copied().max().unwrap_or(0) as f32 / 8.;
    let width = (strength * g.content.size().min_elem()).min(deepest * 0.65);
    if width <= 0. {
        return;
    }
    let mut core = src.clone();
    for (p, &d) in core.pixels_mut().zip(&field) {
        if d as f32 / 8. <= width {
            p.0 = [0; 4];
        }
    }
    // Filter premultiplied donor samples. Unassociation below divides the
    // weighted RGB sums by the sum of interior sample weights.
    let donors = rectangular(&core, Vec2::splat(width.ceil() + 1.));
    drop(core);
    for ((p, b), d) in src.pixels_mut().zip(donors.pixels()).zip(field) {
        if p[3] == 0 || b[3] == 0 {
            continue;
        }
        let weight = 1. - interior(d, width, 0.8);
        if weight > 0. {
            *p = color(transfer(straight(*p), straight(*b), weight));
        }
    }
}

pub(super) fn apply(src: &mut RgbaImage, e: &Effect, frame: f32, g: Grid) {
    let val = |id, d| fx::value(e, id, frame, d);
    let flag = |id| val(id, 0.) >= 0.5;
    let tint = |id, d| fx::tint(e, id, frame, d);
    match fx::key(e) {
        "advancedchromakey" => key_colors(src, e, frame),
        "spillclean" => propagate(src, val("strength", 0.02).clamp(0., 2.), g),
        "mattechoker" => {
            let width = val("choke", 5.).clamp(0., 200.) * g.unit;
            let feather = val("feather", 0.);
            let invert = flag("invert");
            if width <= 0. && !invert {
                return;
            }
            let field = if width > 0. { inside(src) } else { vec![] };
            for (i, (x, y, p)) in src.enumerate_pixels_mut().enumerate() {
                let mut c = straight(*p);
                if width > 0. {
                    c[3] *= interior(field[i], width, feather);
                }
                if invert && g.content.contains(pos2(x as f32 + 0.5, y as f32 + 0.5)) {
                    c[3] = 1. - c[3];
                }
                *p = color(c);
            }
        }
        "lumastamp" => {
            let lo = val("clipLow", 0.);
            let range = (1. - val("clipHigh", 0.) - lo).max(1e-6);
            let power = val("gamma", 1.).clamp(0.01, 9.99).recip();
            let invert = flag("invert");
            let ink = tint("color", 0xffff5566);
            shade_all(src, |c| {
                let y = ((luminance(c) - lo) / range).clamp(0., 1.).powf(power);
                let mut stamp = ink;
                stamp[3] *= c[3] * if invert { 1. - y } else { y };
                stamp
            });
        }
        "solidmatte" => {
            let screen = flag("screenSpace");
            let punch = flag("punchout");
            let ink = tint("color", 0xff2d1ef6);
            let bg = color([ink[0], ink[1], ink[2], ink[3] * val("alpha", 1.)]);
            for (x, y, p) in src.enumerate_pixels_mut() {
                let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let within = if screen {
                    let q = at.to_vec2() + g.origin;
                    q.x >= 0. && q.y >= 0. && q.x < g.canvas.x && q.y < g.canvas.y
                } else {
                    g.content.contains(at)
                };
                if !within {
                    continue;
                }
                let hole = 255 - u16::from(p[3]);
                for i in 0..4 {
                    let value = ((u16::from(bg[i]) * hole + 127) / 255) as u8;
                    p[i] = if punch {
                        value
                    } else {
                        p[i].saturating_add(value)
                    };
                }
            }
        }
        "vignette" => {
            let ink = tint("overlaycolor", 0xff000000);
            let size = val("scale", 0.95).max(0.001);
            let radius = (val("roundness", 1.5) / 1.5).clamp(0., 1.) * size;
            let oval = (val("roundness", 1.5) - 1.5).max(0.) / 8.4;
            let feather = val("feather", 0.5);
            let strength = val("strength", 0.8);
            let amount = val("tint", 0.2) * ink[3];
            let punch = flag("punchout");
            let half = g.content.size().max(Vec2::splat(1.)) * 0.5;
            let axes = half * (1. - oval) + Vec2::splat(half.min_elem()) * oval;
            for (x, y, p) in src.enumerate_pixels_mut() {
                if p[3] == 0 {
                    continue;
                }
                let a = (pos2(x as f32 + 0.5, y as f32 + 0.5) - g.content.center()).abs() / axes;
                let q = a - Vec2::splat(size - radius);
                let dist = q.max(Vec2::ZERO).length() + q.max_elem().min(0.) - radius;
                let falloff = strength * ramp(dist + feather * 0.5, feather);
                if falloff <= 0. {
                    continue;
                }
                let mut c = straight(*p);
                if punch {
                    c[3] *= 1. - falloff;
                } else {
                    c = map_rgb(c, |v, i| mix(v, ink[i] * amount, falloff));
                }
                *p = color(c);
            }
        }
        _ => unreachable!("unregistered matte effect"),
    }
}
