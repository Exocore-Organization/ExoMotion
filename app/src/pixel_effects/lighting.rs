//! Spatial lighting. Shadows integrate occluder coverage along a line segment.
//! Light rays integrate thresholded radiance instead. Surface normals come
//! from central differences of a height field evaluated in layer coordinates.
use super::{
    dot, fx,
    kernels::{bytes, color, luminance, mix, rotate, sample, straight},
    unit, Effect, Grid, RgbaImage,
};
use eframe::egui::{self, vec2};
use std::f32::consts::TAU;

pub(super) fn cast(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let val = |k, d| fx::value(e, k, f, d);
    let key = fx::key(e);
    let rays = key == "rays";
    let radial = key != "longshadow";
    let (sn, cs) = val("angle", 45.).to_radians().sin_cos();
    let origin = g.content.center().to_vec2() - egui::Vec2::splat(0.5)
        + egui::Vec2::from(fx::pair(
            e,
            if rays { "centerPoint" } else { "light" },
            f,
            [0.; 2],
        )) * g.unit;
    let extent = g.canvas.min_elem() * val("size", 0.15);
    let parallel = vec2(cs, sn) * extent;
    let shadow = fx::tint(e, "color", f, 0xff000000);
    let fade = val("fade", 0.);
    let fade_type = val("fadeType", 0.) as u32;
    let alpha = val("alpha", 0.1) * shadow[3];
    let fill = val("fill", 1.);
    let solidity = val("solidity", 1.);
    let strength = val("strength", 0.15);
    let tint = fx::tint(e, "fillColor", f, 0xff2d1ef6);
    let cut = val("threshold", 0.6);
    let bias = fx::tint(e, "thresholdColor", f, 0xff000000);
    let gain = val("intensity", 1.);
    let blend = val("blend", 0.) * tint[3];
    // Preserve sub-sample accuracy on small surfaces while capping work
    // independently of potentially extreme imported quality settings.
    let budget = if radial {
        (val("quality", 150.) * 0.32).ceil().clamp(4., 96.)
    } else {
        96.
    };
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src[(x, y)];
        if !rays && p[3] == 255 && fill >= 1. {
            return p;
        }
        let at = vec2(x as f32, y as f32);
        let delta = at - origin;
        let length = delta.length();
        let reach = if rays {
            delta * (strength / (1. + strength))
        } else if radial {
            delta * (extent / length.max(extent).max(1e-6))
        } else {
            parallel
        };
        let n = reach.length().ceil().min(budget) as usize;
        if n == 0 {
            return p;
        }
        let mut glow = [0.; 3];
        let mut mask = 0_f32;
        let mut sum = 0.;
        for j in 1..=n {
            let t = j as f32 / n as f32;
            let q = sample(src, at - reach * t);
            if q[3] <= 0. {
                continue;
            }
            if rays {
                let rgb = straight(bytes(q));
                let l = luminance(rgb);
                let weight = ((l - cut) / (1. - cut).max(0.001)).clamp(0., 1.) * q[3] / 255.;
                for i in 0..3 {
                    glow[i] += mix((rgb[i] - bias[i]).max(0.), tint[i], blend) * weight;
                }
            } else {
                let progress = match (radial, fade_type) {
                    (true, 1) => (length / extent.max(1.)).min(1.),
                    (false, 1) => t * sn.abs().max(cs.abs()),
                    (false, 2) => t * cs.abs(),
                    (false, 3) => t * sn.abs(),
                    _ => t,
                };
                let a = (1. - progress * fade) * q[3] / 255.;
                mask = mask.max(a);
                sum += a;
                if mask >= 1. && solidity >= 1. {
                    break;
                }
            }
        }
        if rays {
            let light = glow.map(|v| (v * gain / n as f32).min(1.));
            let rgb = [0, 1, 2].map(|i| mix(p[i] as f32, 255., light[i]));
            let a = rgb.iter().copied().fold(p[3] as f32, f32::max);
            bytes([rgb[0], rgb[1], rgb[2], a])
        } else {
            let weight =
                mix(sum / n as f32, mask, solidity) * alpha * (1. - p[3] as f32 / 255. * fill);
            bytes(std::array::from_fn(|i| {
                p[i] as f32 * fill + weight * 255. * if i == 3 { 1. } else { shadow[i] }
            }))
        }
    })
}

fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let r = smooth(x - x.floor());
    let row = |j| {
        mix(
            fx::noise(i, j, 919),
            fx::noise(i.saturating_add(1), j, 919),
            r,
        )
    };
    mix(row(j), row(j.saturating_add(1)), smooth(y - y.floor()))
}
// Original mathematical textures. No external lookup files or baked normals.
fn field(kind: u8, x: f32, y: f32) -> f32 {
    match kind {
        2 => 0.5 + 0.22 * ((x * 1.7).sin() + (y * 1.9).cos()) + 0.06 * noise(x, y),
        3 => (noise(x * 0.15, y * 0.15) - 0.5).abs().sqrt() + 0.12 * noise(x, y),
        4 => {
            ((noise(x * 0.04, y * 0.04) - 0.5).abs() * 17.).min(1.) * 0.7
                + noise(x * 0.4, y * 0.4) * 0.25
        }
        5 => 0.6 * noise(x * 0.1, y * 0.1) + 0.2 * noise(x, y) + 0.2 * noise(x * 0.03, y),
        6 => {
            0.5 + 0.33 * (x * 0.45 + noise(x * 0.06, y * 0.025) * 6.).sin()
                + 0.15 * noise(x, y * 0.04)
        }
        _ => 0.5 + 0.45 * ((x * TAU / 9.).sin() * (y * TAU / 9.).cos()),
    }
}

pub(super) fn surface(src: &mut RgbaImage, scene: &RgbaImage, e: &Effect, f: f32, g: Grid) {
    let val = |k, d| fx::value(e, k, f, d);
    let point = |k, d| egui::Vec2::from(fx::pair(e, k, f, d));
    let image = val("imgNo", 2.) as u8;
    let source = val("texNo", 1.) as u8;
    let fill = fx::tint(e, "texColor", f, 0xff88ccee);
    let intensity = val("lightIntensity", 1.);
    let light = fx::tint(e, "lightColor", f, 0xffffffff);
    let highlight = fx::tint(e, "shineColor", f, 0xffffffff);
    let shine = val("shine", 0.8);
    let power = val("spec", 30.);
    let ambient = val("ambient", 0.6);
    let dir = point("lightDir", [75., -75.]) * g.unit;
    let depth = val("lightDepth", 600.) * g.unit;
    let height = val("height", 0.1) * 24. * g.unit;
    let smooth = (val("smoothing", 1.) * g.unit).max(1.);
    let angle = -val("texAngle", 0.).to_radians();
    let scale =
        point("texStretch", [1.; 2]).max(egui::Vec2::splat(0.01)) * val("texScale", 1.).max(0.001);
    let offset = point("texOffset", [0.; 2]) * g.unit;
    let mirror = val("mirror", 0.) > 0.;
    let crop = val("texCrop", 1.).max(0.01);
    let shading = val("shadingType", 1.) as u8;
    let center = g.content.center().to_vec2() - egui::Vec2::splat(0.5);
    let span = g.content.size().max(egui::Vec2::splat(1.));
    let at = |p: egui::Vec2| {
        let local = rotate(p - center - offset, angle) / scale;
        let wrap = |x: f32| {
            if mirror {
                1. - (x.rem_euclid(2.) - 1.).abs()
            } else {
                x.rem_euclid(1.)
            }
        };
        let uv = local / span;
        let q = (vec2(wrap(uv.x + 0.5), wrap(uv.y + 0.5)) - egui::Vec2::splat(0.5)) * span * crop;
        if image < 2 {
            luminance(straight(bytes(sample(
                if image == 0 { src } else { scene },
                q + center,
            ))))
        } else {
            field(image, q.x / g.unit.max(1e-6), q.y / g.unit.max(1e-6))
        }
    };
    let mut heights = vec![0u8; src.as_raw().len() / 4];
    for (h, (x, y, _)) in heights.iter_mut().zip(src.enumerate_pixels()) {
        *h = (at(vec2(x as f32, y as f32)) * 255.).round() as u8;
    }
    let w = src.width() as usize;
    let h = src.height() as usize;
    let z = |x: usize, y: usize| heights[y.min(h - 1) * w + x.min(w - 1)] as f32 / 255.;
    let r = smooth.round() as usize;
    for (x, y, p) in src.enumerate_pixels_mut() {
        if p[3] == 0 {
            continue;
        }
        let a = straight(*p);
        let ink = match source {
            0 => straight(scene[(x, y)]),
            2 => fill,
            _ => a,
        };
        let point = if shading == 2 {
            dir
        } else {
            dir + center - vec2(x as f32, y as f32)
        };
        let (x, y) = (x as usize, y as usize);
        let n = unit([
            (z(x.saturating_sub(r), y) - z(x + r, y)) * height / (2. * smooth),
            (z(x, y.saturating_sub(r)) - z(x, y + r)) * height / (2. * smooth),
            1.,
        ]);
        let l = unit([point.x, point.y, depth]);
        let half = unit([l[0], l[1], l[2] + 1.]);
        let diffuse = dot(n, l).max(0.) * intensity;
        let specular = if shading == 0 || diffuse == 0. {
            0.
        } else {
            dot(n, half).max(0.).powf(power) * shine * intensity
        };
        let mut c = a;
        for i in 0..3 {
            let radiance = ink[i] * (ambient + diffuse * light[i] * light[3])
                + specular * highlight[i] * highlight[3];
            c[i] = mix(a[i], radiance, e.strength);
        }
        if source != 1 {
            c[3] *= mix(1., ink[3], e.strength);
        }
        *p = color(c);
    }
}
