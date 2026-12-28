//! Procedural layers in layer-local coordinates. The sample grid may include
//! transparent neighbors used by a later blur or transform.
use super::kernels::{blend, color, luminance, map_rgb, mix, ramp, sample, straight};
use super::patterns::smooth_noise3;
use super::{fx, Effect, Grid, RgbaImage};
use eframe::egui::{vec2, Vec2};
use std::f32::consts::TAU;

mod atmosphere;
mod grunge;
mod lights;

type Ink = [f32; 4];

fn gradient(a: Ink, b: Ink, t: f32) -> Ink {
    std::array::from_fn(|i| mix(a[i], b[i], t.clamp(0., 1.)))
}

fn paint(base: Ink, tint: Ink, opacity: f32, mode: i32) -> Ink {
    let a = (opacity * tint[3]).clamp(0., 1.);
    if mode == 12 {
        return [base[0], base[1], base[2], base[3] * (1. - a)];
    }
    map_rgb(base, |x, i| {
        let y = tint[i].clamp(0., 1.);
        let overlay = |x: f32, y: f32| {
            if x < 0.5 {
                2. * x * y
            } else {
                1. - 2. * (1. - x) * (1. - y)
            }
        };
        let value = match mode {
            3 => overlay(x, y),
            4 if y < 0.5 => x - (1. - 2. * y) * x * (1. - x),
            4 => {
                x + (2. * y - 1.)
                    * (if x < 0.25 {
                        ((16. * x - 12.) * x + 4.) * x
                    } else {
                        x.sqrt()
                    } - x)
            }
            5 => overlay(y, x),
            6 => (x + y).min(1.),
            7 => x.min(y),
            8 => x.max(y),
            9 => (x - y).abs(),
            10 => (x / (1. - y).max(1e-6)).min(1.),
            11 => 1. - ((1. - x) / y.max(1e-6)).min(1.),
            _ => blend(x, y, mode),
        };
        mix(x, value, a)
    })
}

struct Layer<'a> {
    src: &'a RgbaImage,
    e: &'a Effect,
    f: f32,
    g: Grid,
    side: f32,
    center: Vec2,
}
impl Layer<'_> {
    fn v(&self, id: &str, d: f32) -> f32 {
        fx::value(self.e, id, self.f, d)
    }
    fn yes(&self, id: &str) -> bool {
        self.v(id, 0.) >= 0.5
    }
    fn tint(&self, id: &str, d: u32) -> Ink {
        fx::tint(self.e, id, self.f, d)
    }
    fn pair(&self, id: &str, d: [f32; 2]) -> Vec2 {
        fx::pair(self.e, id, self.f, d).into()
    }
    fn uv(&self, id: &str, d: [f32; 2]) -> Vec2 {
        (self.pair(id, d) - Vec2::splat(0.5)) * self.g.content.size()
    }
    fn seed(&self) -> u32 {
        (self.v("seed", 0.) * 100_000.).round() as u32
    }
    fn draw(&self, fill_clear: bool, op: impl Fn(Vec2, Ink) -> Ink) -> RgbaImage {
        RgbaImage::from_fn(self.src.width(), self.src.height(), |x, y| {
            let source = self.src[(x, y)];
            let pos = vec2(x as f32 + 0.5, y as f32 + 0.5);
            if source[3] == 0 && !(fill_clear && self.g.content.contains(pos.to_pos2())) {
                source
            } else {
                color(op(pos - self.center, straight(source)))
            }
        })
    }
}

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let l = Layer {
        src,
        e,
        f,
        g,
        side: g.content.size().min_elem().max(1.),
        center: g.content.center().to_vec2(),
    };
    match fx::key(e) {
        "ominodiffusion" => diffusion(&l),
        "contourstrips" => contours(&l),
        "ribbon" => ribbon(&l),
        "radialrays" => rays(&l),
        "dots" => dots(&l),
        "scanlines" => {
            let pitch = l.v("spacing", 6.) * g.unit;
            let darkness = l.v("darkness", 0.4);
            let phase = l.v("roll_speed", 0.3) * f / g.fps.max(1.);
            l.draw(false, |p, c| {
                let wave = TAU * ((p.y + g.content.height() * 0.5) / pitch.max(0.01) - phase);
                map_rgb(c, |x, _| x * (1. - darkness * 0.5 * (1. + wave.cos())))
            })
        }
        "static" | "filmgrain" => {
            let film = fx::key(e) == "filmgrain";
            let amount = l.v("amount", if film { 0.5 } else { 0.4 });
            let pitch = g.unit
                * if film {
                    l.v("grainSize", 4.)
                } else {
                    l.v("grain", 2.)
                };
            let t = (f * if film { l.v("speed", 1.) } else { 1. }).floor() as i32;
            let seed = (t as u32).wrapping_mul(0x85ebca6b) ^ 0xe842b;
            l.draw(false, |p, c| {
                let q = ((p + g.content.size() * 0.5) / pitch.max(0.01)).floor();
                let random = |s| fx::noise(q.x as i32, q.y as i32, s);
                if film {
                    let delta = (random(seed) + random(seed ^ 0x34b8) - 1.) * amount * 0.55;
                    map_rgb(c, |x, _| x + delta)
                } else {
                    let grain = random(seed);
                    map_rgb(c, |x, _| mix(x, grain, amount))
                }
            })
        }
        "star" | "lensflare" => lights::star(&l),
        "lightning" => lights::lightning(&l),
        "energybeam" => lights::beam(&l),
        "iridescence" => atmosphere::iridescence(&l),
        "clouds" | "turbulence" => atmosphere::noise_field(&l),
        "volumetricclouds" => atmosphere::volume(&l),
        "starfield" | "simplestarfield" => atmosphere::stars(&l),
        "grunge" => grunge::render(&l),
        _ => unreachable!(),
    }
}

fn ribbon(l: &Layer) -> RgbaImage {
    let axis = Vec2::angled(l.v("tilt", 0.).to_radians());
    let waves = l.v("waves", 3.);
    let width = l.v("width", 0.2) * l.side * 0.5;
    let shift = l.v("shift", 0.);
    let phase = l.v("phase", 0.);
    let magnitude = l.v("amplitude", 0.2);
    let smooth = (l.v("soften", 0.01) * l.side).max(1.);
    let punch = l.yes("punch");
    let ink = gradient(
        l.tint("color", 0xff2d1ef6),
        l.tint("tint", 0xff88ccff),
        l.v("tintAmount", 0.),
    );
    l.draw(false, |p, c| {
        if width <= 0. {
            return c;
        }
        let (s, t) = (TAU * (p.dot(axis) / l.side * waves + phase)).sin_cos();
        let distance = (p.dot(axis.rot90()) - l.side * (s * magnitude + shift)).abs();
        let mask = ramp(width * (0.06 + 0.94 * t.abs()) - distance, smooth);
        let face = map_rgb(ink, |x, _| x * (0.72 + 0.28 * t));
        paint(c, face, mask, if punch { 12 } else { 0 })
    })
}

fn rays(l: &Layer) -> RgbaImage {
    let center = l.uv("center", [0.5; 2]);
    let count = l.v("count", 5.).round().max(1.);
    let angle = l.v("angle", 0.).to_radians();
    let width = l.v("width", 0.5);
    let ink = l.tint("color", 0xff2d1ef6);
    let alpha = l.v("alpha", 1.);
    let mode = l.v("blendMode", 0.) as i32;
    let size = if l.yes("alight") {
        l.side
    } else {
        l.g.content.size().length() * 0.5
    };
    let inner = l.v("innerRadius", 0.) * size;
    let outer = l.v("outerRadius", 1.) * size;
    let bend = l.v("bendStrength", 0.);
    let freq = l.v("bendFrequency", 50.) / size.max(1.);
    let phase = l.v("bendPhase", 0.);
    let feather = l.v("feather", 1.) * l.g.unit;
    let radial = l.v("radialFeather", 1.) * l.g.unit;
    l.draw(false, |p, c| {
        let d = p - center;
        let r = d.length();
        let a = (d.angle() - angle + bend * (r * freq + phase).sin()) * count / TAU;
        let edge = (width * 0.5 - (a - a.round()).abs()) * TAU * r / count;
        let angular = if width <= 0. || width >= 1. {
            width
        } else {
            ramp(edge, feather)
        };
        let radial_mask = if outer <= inner {
            0.
        } else if inner == 0. {
            ramp(outer - r, radial)
        } else {
            ramp((r - inner).min(outer - r), radial)
        };
        paint(c, ink, alpha * angular * radial_mask, mode)
    })
}

fn dots(l: &Layer) -> RgbaImage {
    let density = l.v("density", 12.).clamp(1., 13.);
    let pitch = (l.side * l.v("zoom", 1.) * 2f32.powf(-density / 3.)).max(0.02);
    let radius = l.v("dotRadius", 0.2);
    let feather = (radius * l.v("feather", 0.1)).max((0.75 / pitch).min(0.5));
    // Cell coordinates are integers, so only the two adjacent time samples
    // of the 3D field contribute to a dot's jitter.
    let phase = l.v("phase", 0.);
    let frame = phase.floor() as i32;
    let t = ramp(phase - phase.floor() - 0.5, 1.);
    let seed = l.seed();
    let offset = l.pair("offset", [0.; 2]) * l.g.unit;
    let slack = l.v("slack", 1.);
    let ink = l.tint("color1", 0xffffffff);
    let bg = l.tint("color2", 0xff000000);
    let fill = l.v("fill", 1.);
    let alpha = l.v("alpha", 1.);
    let mode = l.v("blend", 0.) as i32;
    l.draw(false, |p, c| {
        let q = (p - offset) / pitch;
        let cell = q.floor();
        let mut d2 = f32::MAX;
        for i in -1..=1 {
            for j in -1..=1 {
                let at = cell + vec2(i as f32, j as f32);
                let sample = |s| {
                    let plane = |z: i32| {
                        fx::noise(
                            at.x as i32,
                            at.y as i32,
                            s ^ (z as u32).wrapping_mul(0x85eb_ca6b),
                        )
                    };
                    mix(plane(frame), plane(frame.wrapping_add(1)), t) - 0.5
                };
                let pos =
                    at + Vec2::splat(0.5) + vec2(sample(seed), sample(seed ^ 0xee87df)) * slack;
                d2 = d2.min((q - pos).length_sq());
            }
        }
        let mask = if radius > 0. {
            ramp(radius - d2.sqrt(), feather)
        } else {
            0.
        };
        let background = paint(c, bg, fill, mode);
        gradient(
            c,
            gradient(background, paint(c, ink, 1., mode), mask),
            alpha,
        )
    })
}

fn contours(l: &Layer) -> RgbaImage {
    let pitch = l.side / l.v("count", 10.).clamp(0.5, 200.);
    let height = l.v("height", 1.).clamp(0., 15.);
    let phase = l.v("phase", 0.).rem_euclid(1.);
    let normal = Vec2::angled(l.v("angle", 0.).to_radians() + TAU * 0.25);
    let thickness = l.v("thickness", 0.005) * l.side;
    let invert = l.yes("invert");
    let mask = l.v("mask", 1.) >= 0.5;
    let luma = l.v("map", 1.) >= 0.5;
    let stacked = l.yes("style");
    let alternating = l.yes("alight");
    let edge = l.tint("edgeColor", 0xff223355);
    let a = l.tint("color1", 0xffff9933);
    let b = l.tint("color2", 0xffaa3399);
    let light = l.tint("light", 0xffffffff);
    let angle = l.v("lightAngle", 0.).to_radians();
    let power = l.v("strength", 0.3);
    let elevation = |p: Vec2| {
        let v = sample(l.src, p + l.center - Vec2::splat(0.5));
        let z = if luma { luminance(v) } else { v[3] } / 255.;
        if invert {
            1. - z
        } else {
            z
        }
    };
    l.draw(!mask, |p, c| {
        let y = p.dot(normal);
        let index = (y / pitch + height - phase).floor();
        // Walk from the front until the elevated rim covers this sample.
        for i in 0..=height.ceil() as i32 + 1 {
            let row = index - i as f32;
            let delta = (row + phase) * pitch - y;
            let q = p + normal * delta;
            let z = elevation(q);
            let depth = z * height * pitch - delta;
            if depth < 0. {
                continue;
            }
            let slope = (elevation(q + normal.rot90()) - z) * height * pitch;
            let highlight = (angle.cos() - slope * angle.sin()) / (1. + slope * slope).sqrt();
            let t = if alternating {
                row.rem_euclid(2.)
            } else {
                depth / pitch
            };
            let paper = gradient(a, b, t);
            let face = map_rgb(paper, |x, j| {
                let shade = if stacked {
                    1. - 0.55 * (-depth / pitch * 4.).exp()
                } else {
                    1.
                };
                (x + power * highlight * light[j] * light[3] * (1. - x)) * shade
            });
            let mut ink = gradient(
                face,
                edge,
                if thickness > 0. {
                    ramp(thickness - depth, 1.)
                } else {
                    0.
                },
            );
            if mask {
                ink[3] *= c[3];
            }
            return ink;
        }
        c
    })
}

fn diffusion(l: &Layer) -> RgbaImage {
    let angle = Vec2::angled(l.v("angle", 0.).to_radians());
    let jump = angle * l.v("strength", 1.) * l.g.unit;
    let steps = l.v("steps", 35.).round().clamp(1., 200.) as i32;
    let weight = l.v("weight", 0.75);
    let falloff = l.v("falloff", 0.);
    let alpha = l.v("alpha", 1.);
    let mode = l.v("blend", 0.) as i32;
    let palette = l.v("palette", 2.) as usize;
    let custom: [Ink; 6] = std::array::from_fn(|i| l.tint(&format!("color{}", i + 1), 0xff000000));
    let black = [0., 0., 0., 1.];
    let white = [1.; 4];
    let cyan = [0., 1., 1., 1.];
    let magenta = [1., 0., 1., 1.];
    let entries: &[Ink] = match palette {
        6 => &[black, [0., 1., 0., 1.], [1., 0., 0., 1.], [1., 1., 0., 1.]],
        7 => &[black, cyan, magenta, white],
        8 => &[[0., 0., 1., 1.], cyan, magenta, white],
        10.. => &custom[..(palette - 8).min(6)],
        _ => &[],
    };
    let quantize = |c: Ink| {
        let quant = |x: f32, n: f32| (x.clamp(0., 1.) * n).round() / n;
        match palette {
            0 | 4 | 5 => {
                let y = quant(
                    luminance(c),
                    if palette == 0 {
                        1.
                    } else {
                        (palette - 2) as f32
                    },
                );
                [y, y, y, 1.]
            }
            1..=3 => map_rgb(white, |_, i| quant(c[i], palette as f32)),
            9 => map_rgb(white, |_, i| quant(2. * c[i] - luminance(c), 3.)),
            _ => {
                let dist = |ink: Ink| (0..3).map(|i| (c[i] - ink[i]).powi(2)).sum::<f32>();
                entries
                    .iter()
                    .copied()
                    .min_by(|a, b| dist(*a).total_cmp(&dist(*b)))
                    .unwrap_or(black)
            }
        }
    };
    l.draw(false, |p, c| {
        let mut err = [0.; 3];
        for i in (1..=steps).rev() {
            let at = l.center + p - jump * i as f32 - Vec2::splat(0.5);
            let v = sample(l.src, at);
            if v[3] <= 0. {
                err = [0.; 3];
                continue;
            }
            let value = map_rgb(v, |x, k| x / v[3] + err[k]);
            let q = quantize(value);
            err = std::array::from_fn(|k| {
                ((value[k] - q[k]) * weight * (1. - falloff) * v[3] / 255.).clamp(-2., 2.)
            });
        }
        let target = quantize(map_rgb(c, |x, i| x + err[i]));
        paint(c, target, alpha, mode)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::filter_chart;
    use image::Rgba;
    use serde_json::json;

    fn gray(v: u8) -> RgbaImage {
        RgbaImage::from_pixel(65, 65, Rgba([v, v, v, 255]))
    }

    #[test]
    fn ominodiffusion_semantics() {
        let src = gray(90);
        let out = filter_chart("ominodiffusion", json!({"palette":0,"weight":1}), &src, 0.);
        assert!(out.pixels().all(|p| matches!(p[0], 0 | 255)));
        assert!(out.pixels().any(|p| p[0] == 255));
        let flat = filter_chart("ominodiffusion", json!({"palette":0,"weight":0}), &src, 0.);
        assert_eq!(flat, gray(0));
    }

    #[test]
    fn contourstrips_semantics() {
        let mut src = gray(145);
        src[(31, 31)] = Rgba([0; 4]);
        let masked = filter_chart("contourstrips", json!({"mask":true}), &src, 0.);
        let solid = filter_chart("contourstrips", json!({"mask":false}), &src, 0.);
        assert_eq!(masked[(31, 31)][3], 0);
        assert_eq!(solid[(31, 31)][3], 255);
        assert_ne!(solid[(32, 32)], solid[(32, 34)]);
    }

    #[test]
    fn ribbon_semantics() {
        let src = gray(128);
        let out = filter_chart("ribbon", json!({"punch":true}), &src, 0.);
        assert_eq!(out[(32, 32)], Rgba([0; 4]));
        assert_eq!(out[(32, 0)], src[(32, 0)]);
    }

    #[test]
    fn lensflare_semantics() {
        let src = gray(0);
        let out = filter_chart("lensflare", json!({"center":[0.5,0.5]}), &src, 0.);
        assert!(out[(32, 32)][2] > out[(2, 2)][2]);
        assert_eq!(
            filter_chart("lensflare", json!({"brightness":0}), &src, 0.),
            src
        );
    }

    #[test]
    fn scanlines_semantics() {
        let src = gray(180);
        let out = filter_chart("scanlines", json!({"spacing":6,"roll_speed":1}), &src, 0.);
        assert_eq!(out[(0, 0)], out[(22, 6)]);
        assert_ne!(out[(0, 0)], out[(0, 3)]);
        let moved = filter_chart("scanlines", json!({"spacing":6,"roll_speed":1}), &src, 12.);
        assert_eq!(moved[(0, 0)], out[(0, 3)]);
    }

    #[test]
    fn star_semantics() {
        let src = gray(0);
        let out = filter_chart("star", json!({"position":[0.5,0.5],"points":4}), &src, 0.);
        assert!(out[(32, 32)][2] > out[(32, 24)][2]);
        assert!(out[(32, 24)][2] > out[(26, 26)][2]);
    }

    #[test]
    fn dots_semantics() {
        let src = gray(84);
        let out = filter_chart("dots", json!({"slack":0,"fill":0,"density":6}), &src, 0.);
        assert_eq!(out[(32, 32)], src[(32, 32)]);
        assert_eq!(out[(40, 40)][0], 255);
    }

    #[test]
    fn radialrays_semantics() {
        let src = gray(0);
        let out = filter_chart(
            "radialrays",
            json!({"innerRadius":0.25,"width":1,"color":"#ff0000"}),
            &src,
            0.,
        );
        assert_eq!(out[(32, 32)], src[(32, 32)]);
        assert_eq!(out[(55, 32)], Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn lightning_semantics() {
        let src = gray(0);
        let out = filter_chart("lightning", json!({"jag":0,"glow":0,"count":1}), &src, 0.);
        assert!(out[(32, 32)][2] > 150);
        assert_eq!(out[(5, 32)], src[(5, 32)]);
    }

    #[test]
    fn energybeam_semantics() {
        let src = gray(0);
        let out = filter_chart(
            "energybeam",
            json!({"from":[-24,0],"to":[24,0],"progress":0.5,"wiggle":0,"halo":0,"glow":0}),
            &src,
            0.,
        );
        assert!(out[(18, 32)][2] > 150);
        assert_eq!(out[(52, 32)], src[(52, 32)]);
    }

    #[test]
    fn iridescence_semantics() {
        let src = gray(0);
        let out = filter_chart("iridescence", json!({"saturation":0}), &src, 0.);
        assert!(out.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
        let color = filter_chart("iridescence", json!({}), &src, 0.);
        assert!(color.pixels().any(|p| p[0] != p[1]));
    }

    #[test]
    fn starfield_semantics() {
        let src = gray(0);
        let dim = filter_chart("starfield", json!({"brightness":0.001}), &src, 0.);
        let bright = filter_chart("starfield", json!({"brightness":0.01}), &src, 0.);
        assert!(dim.pixels().zip(bright.pixels()).all(|(a, b)| a[2] <= b[2]));
        assert_ne!(dim, bright);
    }

    #[test]
    fn simplestarfield_semantics() {
        let src = gray(0);
        assert_eq!(
            filter_chart("simplestarfield", json!({"amount":0}), &src, 0.),
            src
        );
        let out = filter_chart(
            "simplestarfield",
            json!({"amount":80,"color":"#ff0000"}),
            &src,
            0.,
        );
        assert!(out.pixels().any(|p| p[0] > 0));
        assert!(out.pixels().all(|p| p[1] == 0 && p[2] == 0));
    }

    #[test]
    fn filmgrain_semantics() {
        let src = gray(110);
        let still = filter_chart("filmgrain", json!({"speed":0}), &src, 0.);
        assert_eq!(
            still,
            filter_chart("filmgrain", json!({"speed":0}), &src, 7.)
        );
        assert_ne!(
            still,
            filter_chart("filmgrain", json!({"speed":1}), &src, 7.)
        );
        assert!(still.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
    }

    #[test]
    fn grunge_semantics() {
        let src = gray(125);
        assert_eq!(filter_chart("grunge", json!({"strength":0}), &src, 0.), src);
        let out = filter_chart(
            "grunge",
            json!({"c1active":true,"fillColor":"#00ff00","fillColorBlend":1,"strength":1}),
            &src,
            0.,
        );
        assert!(out.pixels().all(|p| p.0 == [0, 255, 0, 255]));
    }

    #[test]
    fn turbulence_semantics() {
        let src = gray(0);
        let out = filter_chart("turbulence", json!({"bias":1}), &src, 0.);
        assert_eq!(out, gray(255));
        assert_eq!(
            filter_chart("turbulence", json!({"bias":-1}), &src, 0.),
            src
        );
    }

    #[test]
    fn clouds_semantics() {
        let src = gray(0);
        let out = filter_chart(
            "clouds",
            json!({"color1":"#0000ff","color2":"#00ff00"}),
            &src,
            0.,
        );
        assert!(out
            .pixels()
            .all(|p| p[0] == 0 && p[1].abs_diff(255 - p[2]) <= 1));
        assert!(out.pixels().any(|p| p[1] > p[2]));
        assert!(out.pixels().any(|p| p[1] < p[2]));
    }

    #[test]
    fn static_semantics() {
        let src = gray(0);
        let out = filter_chart("static", json!({"grain":4,"amount":1}), &src, 0.);
        assert_eq!(out[(0, 0)], out[(3, 3)]);
        assert_ne!(
            out,
            filter_chart("static", json!({"grain":4,"amount":1}), &src, 1.)
        );
    }

    #[test]
    fn volumetricclouds_semantics() {
        let src = gray(0);
        let out = filter_chart(
            "volumetricclouds",
            json!({"camera":[0,100,-100],"densityParam":0.2}),
            &src,
            0.,
        );
        let moved = filter_chart(
            "volumetricclouds",
            json!({"camera":[0,100,40],"densityParam":0.2}),
            &src,
            0.,
        );
        assert_ne!(out, moved);
        assert_eq!(
            out,
            filter_chart(
                "volumetricclouds",
                json!({"camera":[0,100,-100],"densityParam":0.2}),
                &src,
                24.
            )
        );
    }
}
