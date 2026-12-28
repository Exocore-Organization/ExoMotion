//! Local shutter integration and spatially varying blur. Each pass samples the
//! previous result. No history buffer is needed on seeks or reverse playback.
use super::{
    fx,
    kernels::{bytes, rotate, sample},
    stage, Effect, Grid, Layer, RgbaImage, Stage,
};
use eframe::egui::{vec2, Vec2};

pub(super) struct Velocity {
    pan: Vec2,
    spin: f32,
    growth: Vec2,
    orientation: f32,
}

pub(super) fn velocity(
    layer: &Layer,
    e: &Effect,
    frame: f32,
    fps: f32,
    canvas: Vec2,
    unit: f32,
) -> Velocity {
    let v = |key| fx::value(e, key, frame, 1.);
    let span = v("tune").clamp(0., 4.) * 0.5;
    let pose =
        |f: f32| {
            let t = (f / fps.max(1.)).clamp(0., (layer.end_sec - layer.start_sec).max(0.));
            let p = layer.pose_at(layer.start_sec + t);
            let mut add = fx::PoseDelta::default();
            for other in layer.effects.iter().filter(|e| {
                e.enabled && e.strength > 0. && stage(fx::key(e)) == Some(Stage::Transform)
            }) {
                add.add(other, t, fps, canvas / unit.max(0.00001));
            }
            (
                (Vec2::from(p.position) + Vec2::from(add.position)) * canvas,
                Vec2::from(p.scale) * Vec2::from(add.scale),
                (p.rotation + add.rotation).to_radians(),
            )
        };
    let (a, sa, ra) = pose(frame - span);
    let (b, sb, rb) = pose(frame + span);
    let enabled = |key| v(key) >= 0.5;
    Velocity {
        pan: if enabled("usePos") { b - a } else { Vec2::ZERO },
        spin: if enabled("useAngle") { rb - ra } else { 0. },
        growth: if enabled("useScale") {
            ((sb - sa) * 2. / (sa.abs() + sb.abs()).max(Vec2::splat(0.0001)))
                .clamp(Vec2::splat(-1.95), Vec2::splat(1.95))
        } else {
            Vec2::ZERO
        },
        orientation: layer.rotation.to_radians(),
    }
}
impl Velocity {
    pub(super) fn margin(&self, size: Vec2) -> Vec2 {
        self.pan.abs() * 0.5
            + Vec2::splat(
                size.length() * 0.25 * (self.spin.abs().min(4.) + self.growth.abs().max_elem()),
            )
    }
    pub(super) fn integrate(&self, src: &RgbaImage, g: Grid, sample_limit: usize) -> RgbaImage {
        let n = ((self.margin(g.content.size()).max_elem() * 2.).round() as usize)
            .clamp(3, sample_limit);
        // Hoist the inverse affine shutter transform out of the pixel loop.
        let mut taps = [(Vec2::ZERO, Vec2::ZERO, Vec2::ZERO); 32];
        for (i, tap) in taps[..n].iter_mut().enumerate() {
            let t = (i as f32 + 0.5) / n as f32 - 0.5;
            let inverse = |d| {
                rotate(
                    rotate(d, -self.spin * t - self.orientation)
                        / (Vec2::splat(1.) + self.growth * t),
                    self.orientation,
                )
            };
            *tap = (inverse(Vec2::X), inverse(Vec2::Y), inverse(-self.pan * t));
        }
        let center = g.content.center().to_vec2() - Vec2::splat(0.5);
        exomotion_raster::filters::shutter(src, center, &taps[..n])
    }
}
fn average(src: &RgbaImage, n: usize, at: impl Fn(usize) -> Vec2) -> image::Rgba<u8> {
    let mut total = [0.; 4];
    for i in 0..n {
        let c = sample(src, at(i));
        for j in 0..4 {
            total[j] += c[j];
        }
    }
    bytes(total.map(|x| x / n as f32))
}

/// Derivative of a seeded, smooth lattice field. Reuse corner values for both axes.
fn gradient(p: Vec2, seed: u32) -> Vec2 {
    let pos = p.floor();
    let u = p - pos;
    let f = u * u * (Vec2::splat(3.) - u * 2.);
    let slope = u * (Vec2::splat(1.) - u) * 6.;
    let at = |x: i32, y: i32| {
        fx::noise(
            (pos.x as i32).wrapping_add(x),
            (pos.y as i32).wrapping_add(y),
            seed,
        )
    };
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    vec2(
        (b - a) * (1. - f.y) + (d - c) * f.y,
        (c - a) * (1. - f.x) + (d - b) * f.x,
    ) * slope
}

pub(super) fn warp(src: &RgbaImage, e: &Effect, frame: f32, g: Grid) -> RgbaImage {
    let v = |k, default| fx::value(e, k, frame, default);
    let pair = |k, d| Vec2::from(fx::pair(e, k, frame, [d; 2]));
    let delta = pair("position", 0.) * g.unit;
    let drift = pair("parr", 0.) * g.unit;
    let center = if v("screenSpace", 0.) >= 0.5 {
        g.canvas * 0.5 - g.origin
    } else {
        g.content.center().to_vec2()
    };
    let scale = pair("stretch", 1.).max(Vec2::splat(0.01))
        * (g.canvas.min_elem() * 0.25 * v("scale", 1.).max(0.01));
    let intensity = v("intensity", 0.25) * g.canvas.min_elem() * 0.1;
    let octaves = v("octaves", 6.).round().clamp(1., 9.) as u32;
    let phase = vec2(0.73, 0.47) * v("evolution", 0.);
    let seed = v("seed", 0.).to_bits();
    let dir = v("direction", 4.) as u8;
    let bias = v("offs", 0.);
    let lock = v("singleAxis", 1.) >= 0.5;
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32);
        let d = p + Vec2::splat(0.5) - center - delta;
        let mut field = Vec2::ZERO;
        let mut freq = 1.;
        for j in 0..octaves {
            let q = (d * freq + drift) / scale + phase;
            field += gradient(q, seed.wrapping_add(j)) / freq;
            freq *= 2.;
        }
        let radial = d.normalized();
        let axis = match dir {
            0 => Vec2::X,
            1 => Vec2::Y,
            3 => radial,
            5 => radial.rot90(),
            _ => Vec2::ZERO,
        };
        let flow = if dir == 4 {
            radial * field.x + radial.rot90() * field.y
        } else if dir == 2 {
            field
        } else if lock {
            axis * field.dot(axis)
        } else {
            axis * field.dot(axis) + axis.rot90() * field.dot(axis.rot90()) * 0.5
        };
        let vector = flow * (intensity / flow.length().max(1.));
        let n = (vector.length().ceil() as usize).clamp(1, 32);
        average(src, n, |i| {
            p + vector * ((i as f32 + 0.5) / n as f32 - 0.5 + 0.5 * bias)
        })
    })
}

/// A channel-dependent shutter path. Alpha covers the union of the colored
/// fringes, with a separate mask/luma mode for the angular operation.
pub(super) fn spectral(src: &RgbaImage, e: &Effect, frame: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, frame, d);
    let zoom = fx::key(e) == "chromaticzoomblur";
    let center = g.content.center().to_vec2() - Vec2::splat(0.5)
        + Vec2::from(fx::pair(e, "centerPoint", frame, [0.; 2])) * g.unit;
    let strength = v("strength", 0.15);
    let radius = (v("radius", 0.3) * g.canvas.min_elem()).max(0.001);
    let shift = v("colorAberration", 0.15);
    let central = v("centerChannel", 1.) as usize;
    let mode = v("mode", 2.) as u8;
    let adaptive = v("adaptive", 1.) >= 0.5;
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32);
        let d = p - center;
        let r = d.length();
        let amount = if zoom {
            strength * if adaptive { r } else { g.canvas.y }
        } else {
            strength * std::f32::consts::TAU * r * (1. - r / radius).max(0.).powi(2)
        };
        if amount.abs() < 0.01 || r < 0.01 {
            return src[(x, y)];
        }
        let n = (amount.abs().ceil() as usize + 1).clamp(3, 24);
        let mut rgb = [0.; 4];
        let mut a = [0.; 3];
        for k in 0..3 {
            let index = ((k + 4 - central.min(2)) % 3) as f32 - 1.;
            let offset = if zoom { index * 0.5 } else { index * shift };
            for i in 0..n {
                let t = ((i as f32 + 0.5) / n as f32 - 0.5 + offset) * amount / r;
                let at = if zoom {
                    p + d * t
                } else {
                    center + rotate(d, t)
                };
                let c = sample(src, at);
                rgb[k] += c[k] / n as f32;
                a[k] += c[3] / n as f32;
            }
        }
        rgb[3] = if zoom {
            a.into_iter().fold(0., f32::max)
        } else {
            match mode {
                0 => a[central.min(2)],
                1 => 0.299 * a[0] + 0.587 * a[1] + 0.114 * a[2],
                3 => a.into_iter().fold(255., f32::min),
                _ => a.into_iter().fold(0., f32::max),
            }
        };
        bytes(rgb)
    })
}
