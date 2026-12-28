//! Local distortions operate in layer space, measured in logical pixels.
//! Sample positions use the center of the first texel as the origin.
use super::{
    fx,
    kernels::{bytes, color, gaussian, luminance, map_rgb, mix, ramp, sample, straight},
    patterns::smooth_noise3,
    Effect, Grid, RgbaImage,
};
use eframe::egui::{vec2, Vec2};
use image::Rgba;
use std::f32::consts::TAU;

fn remap(src: &RgbaImage, op: impl Fn(Vec2) -> Rgba<u8>) -> RgbaImage {
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        op(vec2(x as f32, y as f32))
    })
}

fn channels(src: &RgbaImage, p: Vec2, delta: Vec2) -> [f32; 4] {
    let mut c = sample(src, p);
    for i in [0, 2] {
        let channel = sample(src, p + delta * (i as f32 - 1.));
        if channel[3] > 0. {
            c[i] = channel[i] * c[3] / channel[3];
        }
    }
    c
}

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let v = |id, d| fx::value(e, id, f, d);
    let pair = |id, d| Vec2::from(fx::pair(e, id, f, [d; 2]));
    let start = g.content.min.to_vec2() - Vec2::splat(0.5);
    let size = g.content.size().max(Vec2::splat(1.));
    let time = f / g.fps.max(1.);
    match key {
        "tile" => {
            let zoom = v("scale", 0.5).clamp(0.02, 1.);
            let shift = pair("offset", 0.);
            let mirror = v("mirror", 0.) >= 0.5;
            let wrap = |x: f32| {
                if mirror {
                    1. - (x.rem_euclid(2.) - 1.).abs()
                } else {
                    x.rem_euclid(1.)
                }
            };
            remap(src, |p| {
                let uv = (p - start) / size;
                if uv.min_elem() < 0. || uv.max_elem() >= 1. {
                    return Rgba([0; 4]);
                }
                let t = (uv - shift) / zoom;
                let q = vec2(wrap(t.x), wrap(t.y)) * size;
                bytes(sample(
                    src,
                    start + q.clamp(Vec2::splat(0.5), size - Vec2::splat(0.5)),
                ))
            })
        }
        "glitch" | "beatglitch" => {
            let beat = key == "beatglitch";
            let (index, amount, pitch) = if beat {
                let step = 2f32.powi(v("beats", 0.).round() as i32);
                let interval = 60. * step / v("bpm", 120.).clamp(20., 300.);
                let t = time - v("offset", 0.);
                let pulse = if t < 0. {
                    0.
                } else {
                    (-t.rem_euclid(interval) * 4. / v("decay", 0.4).max(0.01)).exp()
                };
                (
                    (t / interval).floor(),
                    v("strength", 0.5) * pulse,
                    size.y / v("slices", 14.).round().max(1.),
                )
            } else {
                (
                    (time * 8.).floor(),
                    v("intensity", 0.5),
                    v("blockHeight", 20.) * g.unit,
                )
            };
            let seed = v("seed", 0.) as u32;
            remap(src, |p| {
                let row = ((p.y - start.y) / pitch.max(0.01)).floor() as i32;
                let rnd = |s| fx::noise(row, index as i32, seed ^ s);
                let shift = (2. * rnd(0xdf09) - 1.) * size.x * amount * 0.24;
                let split = (0.3 + rnd(0xedad)) * size.x * amount * 0.04;
                bytes(channels(src, p + vec2(shift, 0.), vec2(split, 0.)))
            })
        }
        "ripple" => {
            let center = start + pair("center", 0.5) * size;
            let amplitude = v("amplitude", 20.) * g.unit;
            let lambda = (v("wavelength", 30.) * g.unit).max(0.01);
            let phase = v("speed", 2.) * time;
            remap(src, |p| {
                let d = p - center;
                let r = d.length();
                let shift = amplitude * (TAU * (r / lambda - phase)).sin();
                bytes(sample(src, p + d * (shift / r.max(1.))))
            })
        }
        "noisedisplace" => {
            let amount = v("amount", 30.) * g.unit;
            let scale = (v("scale", 100.) * g.unit).max(0.01);
            let z = v("speed", 1.) * time;
            remap(src, |p| {
                let q = (p - start) / scale;
                let field = |seed| smooth_noise3(q.x, q.y, z, seed) * 2. - 1.;
                bytes(sample(src, p + vec2(field(271), field(911)) * amount))
            })
        }
        "vhs" => vhs(src, e, f, g),
        "puppet" => puppet(src, e, f, g),
        "brokenglass" => shatter(src, e, f, g),
        _ => unreachable!(),
    }
}

fn vhs(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |id, d| fx::value(e, id, f, d);
    let chroma = v("chroma", 4.) * g.unit;
    let smear = v("smear", 2.) * g.unit;
    let lines = v("scanlines", 0.3);
    let hiss = v("noise", 0.3);
    let tracking = v("tracking", 0.5);
    let wobble = v("wobble", 1.5) * g.unit;
    let saturation = v("saturation", 0.7);
    let switching = v("headSwitch", 1.) >= 0.5;
    let seed = v("seed", 1.) as u32;
    let t = f / g.fps.max(1.);
    let origin = g.content.min.to_vec2() - Vec2::splat(0.5);
    remap(src, |p| {
        let y = (p.y - origin.y) / g.content.height().max(1.);
        let line = (p.y - origin.y) / g.unit.max(0.01);
        let jitter = fx::noise(line.floor() as i32, f.floor() as i32, seed) - 0.5;
        let track = tracking * ramp(0.06 - ((y + t * 0.18).rem_euclid(1.) - 0.5).abs(), 0.06);
        let head = if switching && y > 0.94 {
            ramp(y - 0.965, 0.05)
        } else {
            0.
        };
        let shift = (smooth_noise3(0., y * 17., t * 5., seed) - 0.5) * wobble * 2.
            + g.unit * (jitter * track * 22. + head * (jitter * 15. + 8.));
        let q = p + vec2(shift, 0.);
        let mut c = channels(src, q, vec2(chroma, 0.));
        if smear > 0. {
            for i in 1..=4 {
                let tail = sample(src, q - vec2(smear * i as f32 * 0.75, 0.));
                for k in 0..4 {
                    c[k] = mix(c[k], tail[k], 0.18 / i as f32);
                }
            }
        }
        let gray = luminance(c);
        let random = fx::noise(
            (p.x - origin.x).floor() as i32,
            (p.y - origin.y).floor() as i32,
            seed ^ (f.floor() as u32).wrapping_mul(0x6d3d655d),
        ) - 0.5;
        let noise = random * (hiss * 0.42 + track + head * 0.5) * c[3];
        let scan = 1. - 0.5 * lines * (1. + (TAU * 0.5 * (line - 0.5)).cos());
        bytes(map_rgb(c, |x, _| mix(gray, x, saturation) * scan + noise))
    })
}

pub(super) fn liquid_glass(mask: &mut RgbaImage, scene: &RgbaImage, e: &Effect, f: f32, g: Grid) {
    let v = |id, d| fx::value(e, id, f, d);
    let radius = (v("blur", 40.) * g.unit * 0.5).max(0.5);
    let bend = v("refraction", 45.) * g.unit;
    let frost = v("frost", 3.) * g.unit;
    let dispersion = v("dispersion", 0.3);
    let axis = Vec2::angled(v("angle", 135.).to_radians());
    let highlight = v("highlight", 0.8);
    let tint = fx::tint(e, "color", f, 0xffffffff);
    let opacity = v("tint", 0.08) * tint[3];
    let height = gaussian(mask, radius);
    let background = gaussian(scene, frost);
    let bounds = vec2(
        scene.width().saturating_sub(1) as f32,
        scene.height().saturating_sub(1) as f32,
    );
    for (x, y, original) in mask.enumerate_pixels_mut() {
        if original[3] == 0 {
            continue;
        }
        let pos = vec2(x as f32, y as f32);
        let slope = |axis: Vec2| {
            let delta = axis * (radius * 0.4).max(1.);
            (sample(&height, pos + delta)[3] - sample(&height, pos - delta)[3]) / 255.
        };
        let gradient = vec2(slope(Vec2::X), slope(Vec2::Y));
        let edge = (gradient.length() * 3.).min(1.);
        let direction = gradient / gradient.length().max(1e-5);
        let normal = edge * direction;
        let dot = axis.dot(direction);
        let specular = edge * highlight * (dot.max(0.).powi(3) + 0.35 * (-dot).max(0.).powi(3));
        let point = (pos + normal * bend).clamp(Vec2::ZERO, bounds);
        let scene = straight(bytes(channels(
            &background,
            point,
            normal * bend * dispersion * 0.25,
        )));
        let glass = map_rgb(scene, |x, i| mix(mix(x, tint[i], opacity), 1., specular));
        let alpha = original[3] as f32 / 255.;
        let result = color([
            glass[0],
            glass[1],
            glass[2],
            alpha * mix(scene[3], 1., opacity.max(specular)),
        ]);
        for i in 0..4 {
            original[i] = mix(
                original[i] as f32,
                result[i] as f32,
                e.strength.clamp(0., 1.),
            )
            .round() as u8;
        }
    }
}

// Inverse-distance pin influences are evaluated at mesh vertices, then
// interpolated across each triangle. This bounds work even at export size.
fn puppet(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |id, d| fx::value(e, id, f, d);
    let count = v("density", 24.).round().clamp(8., 48.) as usize;
    let falloff = v("falloff", 1.).clamp(0.1, 4.);
    let expansion = v("expansion", 0.) * g.unit;
    let origin = g.content.min.to_vec2() - Vec2::splat(0.5);
    let size = g.content.size().max(Vec2::splat(1.));
    let sway = v("sway", 0.) >= 0.5;
    let time = f / g.fps.max(1.) * v("swaySpeed", 1.);
    let seed = v("swaySeed", 0.) as u32;
    let random = v("swayDirection", 0.) >= 0.5;
    let selected = v("selectedPin", 3.) as usize;
    let all = v("swayPins", 0.) < 0.5;
    let pins: [(Vec2, Vec2); 4] = std::array::from_fn(|i| {
        let xy = [[0.2, 0.2], [0.8, 0.2], [0.5, 0.8], [0.5, 0.5]][i];
        let base = origin + Vec2::from(fx::pair(e, &format!("pin{}", i + 1), f, xy)) * size;
        let mut delta = Vec2::from(fx::pair(e, &format!("move{}", i + 1), f, [0.; 2])) * g.unit;
        if sway && (all || selected == i) {
            let angle = if random {
                TAU * fx::noise(i as i32, 1, seed)
            } else {
                v("swayAngle", 0.).to_radians()
            };
            let phase = fx::noise(i as i32, 2, seed);
            delta +=
                Vec2::angled(angle) * (TAU * (time + phase)).sin() * v("swayAmount", 15.) * g.unit;
        }
        (base + delta, delta)
    });
    if pins.iter().all(|(_, delta)| *delta == Vec2::ZERO) {
        return src.clone();
    }
    let mesh = origin - Vec2::splat(expansion);
    let cell = (size + Vec2::splat(2. * expansion)) / count as f32;
    let stride = count + 1;
    let mut vertices = Vec::with_capacity(stride * stride);
    for y in 0..=count {
        for x in 0..=count {
            let p = mesh + vec2(x as f32, y as f32) * cell;
            let mut total = 0.;
            let mut offset = Vec2::ZERO;
            for (pos, delta) in pins {
                let weight = (((p - pos) / size.min_elem()).length_sq() + 0.000001).powf(-falloff);
                offset += delta * weight;
                total += weight;
            }
            vertices.push(offset / total.max(1e-12));
        }
    }
    remap(src, |p| {
        let q = (p - mesh) / cell;
        if q.min_elem() < 0. || q.max_elem() >= count as f32 {
            return src[(p.x as u32, p.y as u32)];
        }
        let i = q.y as usize * stride + q.x as usize;
        let d = q - q.floor();
        let a = vertices[i + 1] * d.x + vertices[i + stride] * d.y;
        let displacement = if d.x + d.y <= 1. {
            a + vertices[i] * (1. - d.x - d.y)
        } else {
            vertices[i + 1] * (1. - d.y)
                + vertices[i + stride] * (1. - d.x)
                + vertices[i + stride + 1] * (d.x + d.y - 1.)
        };
        bytes(sample(src, p - displacement))
    })
}

fn shatter(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |id, d| fx::value(e, id, f, d);
    let classic = v("style", 1.) < 0.5;
    let progress = if classic { 0.27 } else { v("progress", 0.) };
    if progress <= 0. {
        return src.clone();
    }
    let count = if classic {
        v("debris", 15.).round().clamp(1., 30.) as i32 + 3
    } else {
        v("pieces", 14.).round().clamp(4., 40.) as i32
    };
    let origin = g.content.min.to_vec2() - Vec2::splat(0.5);
    let size = g.content.size().max(Vec2::splat(1.));
    let impact = origin + Vec2::from(fx::pair(e, "impact", f, [0.5; 2])) * size;
    let release = ((progress - 0.14) / 0.86).max(0.);
    let travel = release * v("force", 1.) * size.min_elem();
    let spin = release * v("spin", 180.).to_radians();
    let tilt = release * v("tilt", 0.6) * TAU;
    let fall = size.y * v("gravity", 0.5) * release * release;
    let seed = v("seed", 0.) as u32;
    let width = v("crackWidth", 1.5) * g.unit;
    let cracks = v("cracks", 1.);
    let brightness = v("crackBright", 0.85);
    let edges = v("edges", 0.5);
    let reach = progress * size.length() * 7.;
    let edge = |i: i32| {
        let index = i.rem_euclid(count);
        let angle = TAU * (index as f32 + fx::noise(index, 11, seed) * 0.6) / count as f32;
        Vec2::angled(angle)
    };
    let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
    let mut out = RgbaImage::new(src.width(), src.height());
    for i in 0..count {
        let random = |n| fx::noise(i, n, seed);
        let (a, b) = (edge(i), edge(i + 1));
        let axis = (a + b).normalized();
        let pivot = impact + axis * size.min_elem() * (0.2 + 0.2 * random(12));
        let offset = axis * travel * (0.3 + 0.9 * random(13)) + vec2(0., fall);
        let turn = Vec2::angled((random(14) * 2. - 1.) * spin);
        // Orthographic projection of a plane tilted about its local Y axis.
        let foreshorten = (tilt * (random(15) - 0.5)).cos();
        if foreshorten.abs() < 0.001 {
            continue;
        }
        for (x, y, dst) in out.enumerate_pixels_mut() {
            let p = vec2(x as f32, y as f32) - offset - pivot;
            let q = pivot + vec2(p.dot(turn) / foreshorten, -p.dot(turn.rot90()));
            let radial = q - impact;
            let distance = cross(a, radial).min(cross(radial, b));
            if distance < 0.
                || q.x < 0.
                || q.y < 0.
                || q.x >= src.width() as f32
                || q.y >= src.height() as f32
            {
                continue;
            }
            let c = straight(bytes(sample(src, q)));
            if c[3] == 0. {
                continue;
            }
            let crack = if width > 0. {
                cracks * ramp(width * 0.5 - distance, 1.) * ramp(reach - radial.length(), 2.)
            } else {
                0.
            };
            let highlight = edges * release.sqrt() * ramp(2. * g.unit - distance, 1.);
            let ink = map_rgb(c, |x, _| {
                mix(x * (0.7 + 0.3 * foreshorten.abs()), brightness, crack) + highlight
            });
            *dst = color(ink);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::filter_chart;
    use eframe::egui::{Pos2, Rect};
    use serde_json::json;

    fn chart() -> RgbaImage {
        RgbaImage::from_fn(64, 64, |x, y| {
            Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255])
        })
    }

    #[test]
    fn local_puppet() {
        let src = chart();
        let still = filter_chart("puppet", json!({"move4":[0,0]}), &src, 0.);
        assert_eq!(src, still);
        let moved = filter_chart("puppet", json!({"move4":[10,0]}), &src, 0.);
        assert!(moved[(42, 32)][0] + 24 < src[(42, 32)][0]);
        assert!(moved[(13, 13)][0].abs_diff(src[(13, 13)][0]) < 4);
    }

    #[test]
    fn local_ripple() {
        let src = chart();
        let args = json!({"amplitude":4,"wavelength":16,"speed":0,"center":[0.5078125,0.5078125]});
        let out = filter_chart("ripple", args.clone(), &src, 0.);
        assert_eq!(out[(36, 32)], src[(40, 32)]);
        assert_eq!(out[(28, 32)], src[(24, 32)]);
        assert_eq!(out, filter_chart("ripple", args, &src, 10.));
    }

    #[test]
    fn local_glitch() {
        let src = chart();
        let out = filter_chart("glitch", json!({"blockHeight":8}), &src, 0.);
        assert_eq!(out[(20, 0)][0], out[(20, 7)][0]);
        assert_ne!(
            out,
            filter_chart("glitch", json!({"blockHeight":8}), &src, 8.)
        );
        assert_eq!(
            src,
            filter_chart("glitch", json!({"intensity":0}), &src, 8.)
        );
    }

    #[test]
    fn local_beatglitch() {
        let src = chart();
        let args = json!({"bpm":120,"beats":1,"decay":0.05});
        assert_eq!(src, filter_chart("beatglitch", args.clone(), &src, 12.));
        assert_ne!(src, filter_chart("beatglitch", args, &src, 24.));
    }

    #[test]
    fn local_noisedisplace() {
        let src = chart();
        let still = filter_chart("noisedisplace", json!({"speed":0}), &src, 0.);
        assert_ne!(src, still);
        assert_eq!(
            still,
            filter_chart("noisedisplace", json!({"speed":0}), &src, 24.)
        );
        assert_ne!(
            still,
            filter_chart("noisedisplace", json!({"speed":1}), &src, 24.)
        );
    }

    #[test]
    fn local_tile() {
        let src = chart();
        let out = filter_chart("tile", json!({"scale":0.5}), &src, 0.);
        assert_eq!(out[(2, 8)], out[(34, 40)]);
        let mirrored = filter_chart("tile", json!({"scale":0.5,"mirror":true}), &src, 0.);
        assert_eq!(mirrored[(2, 8)], mirrored[(61, 55)]);
    }

    #[test]
    fn local_brokenglass() {
        let src = chart();
        assert_eq!(
            src,
            filter_chart("brokenglass", json!({"progress":0}), &src, 0.)
        );
        let out = filter_chart("brokenglass", json!({"progress":0.45}), &src, 0.);
        assert!(out.pixels().any(|p| p[3] == 0));
        assert!(out.pixels().any(|p| p[3] == 255));
    }

    #[test]
    fn local_vhs() {
        let src = chart();
        let out = filter_chart("vhs", json!({"saturation":0}), &src, 0.);
        assert!(out.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
        assert_ne!(out, filter_chart("vhs", json!({"saturation":0}), &src, 20.));
    }

    #[test]
    fn local_liquidglass() {
        let scene = chart();
        let mut mask = RgbaImage::from_fn(64, 64, |x, y| {
            if (12..52).contains(&x) && (12..52).contains(&y) {
                Rgba([255; 4])
            } else {
                Rgba([0; 4])
            }
        });
        let grid = Grid {
            canvas: Vec2::splat(64.),
            origin: Vec2::ZERO,
            content: Rect::from_min_size(Pos2::ZERO, Vec2::splat(64.)),
            unit: 1.,
            fps: 24.,
        };
        let effect:Effect=serde_json::from_value(json!({"id":"test","effect_type":"liquidglass","enabled":true,
            "parameters":{"blur":8,"refraction":6,"frost":0,"dispersion":0,"highlight":0,"tint":0}
        })).unwrap();
        super::super::background::filter(&mut mask, &scene, &effect, 0., grid);
        assert_eq!(mask[(32, 32)], scene[(32, 32)]);
        assert_eq!(mask[(2, 2)][3], 0);
        assert!(mask[(12, 32)][0] > scene[(12, 32)][0]);
    }
}
