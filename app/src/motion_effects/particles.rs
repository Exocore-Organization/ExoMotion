//! Stateless particle motion in composition pixels. Birth indices, including
//! negative ones for prewarm, keep identities stable across seeks and loops.
use super::{noise, pair, tint, value, Effect, Layer};
use crate::viewport::{paths::Guide, shape_local_points};
use eframe::egui::{ecolor::Hsva, Color32, Pos2, Vec2};
use std::f32::consts::{PI, TAU};

#[derive(Debug, PartialEq)]
pub(crate) struct Particle {
    pub offset: Vec2,
    pub angle: f32,
    /// Radius in composition pixels, or scale for a copy of the source.
    pub size: f32,
    pub color: Color32,
    z: f32,
}

pub(crate) struct Field {
    pub kind: u8,
    pub order: u8,
    pub blend: u8,
    pub tint: f32,
    pub path: Vec<Pos2>,
    pub particles: Vec<Particle>,
}

fn glyph(kind: u8) -> Vec<Pos2> {
    match kind {
        1 => shape_local_points(Vec2::new(2., 0.34), "Rectangle"),
        2 => shape_local_points(Vec2::new(2., 1.15), "Rectangle"),
        5 => shape_local_points(Vec2::splat(2.), "Heart"),
        6 => shape_local_points(Vec2::splat(2.), "Star"),
        7 => (0..20)
            .map(|i| {
                let (s, c) = (i as f32 * TAU / 20.).sin_cos();
                Pos2::new(c, 0.54 * s * (1. + 0.45 * c))
            })
            .collect(),
        _ => vec![],
    }
}

pub(crate) fn field(layer: &Layer, frame: f32, seconds: f32, size: Vec2) -> Option<Field> {
    let e = super::active(layer, "particles")?;
    let kind = value(e, "kind", frame, 0.) as u8;
    let mut outlines = Vec::new();
    if value(e, "emitter", frame, 1.) as u8 == 3 {
        let paths = layer
            .vector
            .as_ref()
            .map(|v| v.outlines(size))
            .unwrap_or_else(|| vec![shape_local_points(size, &layer.shape)]);
        for path in paths {
            let closed = path.len() > 2;
            if let Some(guide) = Guide::new(path.into_iter().map(Pos2::to_vec2).collect(), closed) {
                outlines.push(guide);
            }
        }
    }
    Some(Field {
        kind,
        order: value(e, "layer", frame, 0.) as u8,
        blend: value(e, "blend", frame, 0.) as u8,
        tint: value(e, "tint", frame, 0.).clamp(0., 1.),
        path: glyph(kind),
        particles: simulate(e, frame, seconds, size, &outlines, kind),
    })
}

fn simulate(
    e: &Effect,
    frame: f32,
    seconds: f32,
    size: Vec2,
    outlines: &[Guide],
    kind: u8,
) -> Vec<Particle> {
    let v = |id, d| value(e, id, frame, d);
    let unit = |id, d| v(id, d).clamp(0., 1.);
    let mode = v("emission", 0.) as u8;
    let rate = v("rate", 40.).clamp(0., 500.);
    let count = if mode == 0 {
        1
    } else {
        v("count", 100.).round().clamp(0., 1000.) as i32
    };
    let time = seconds - if mode == 1 { v("start", 0.) } else { 0. };
    if time < 0. || count == 0 || (mode == 0 && rate == 0.) || !time.is_finite() {
        return vec![];
    }
    let interval = match mode {
        1 => v("every", 0.).clamp(0., 60.),
        2 => 60. * (1 << (v("beats", 0.) as u8).min(2)) as f32 / v("bpm", 120.).clamp(20., 300.),
        _ => 1. / rate,
    };
    let last = if interval > 0. {
        (time / interval + 1e-5).floor() as i32
    } else {
        0
    };
    let prewarm = mode == 0 && v("prewarm", 1.) >= 0.5;
    let lifetime = v("lifetime", 10.).clamp(0.1, 30.);
    let life_var = unit("lifeVariation", 0.2);
    let emitter = v("emitter", 1.) as u8;
    let length: f32 = outlines.iter().map(Guide::length).sum();
    let origin = Vec2::from(pair(e, "position", frame, [0.; 2]));
    let extent = v("emitterSize", 1.).clamp(0., 10.);
    let direction = v("direction", 90.).to_radians();
    let spread = v("spread", 40.).to_radians();
    let speed = v("speed", 30.);
    let speed_var = unit("speedVariation", 0.5);
    let force = Vec2::new(v("wind", 0.), v("gravity", 300.));
    let drag = v("drag", 1.2).clamp(0., 20.);
    let swirl = v("swirl", 18.);
    let omega = v("swirlSpeed", 0.25) * TAU;
    let depth = v("depth", 0.) >= 0.5;
    let z_speed = v("zSpeed", 0.);
    let z_spread = v("zSpread", 0.);
    let perspective = v("perspective", 1.).clamp(0., 10.) / size.max_elem().max(1.);
    let follow = v("orientation", 0.) >= 0.5;
    let rotation = PI * unit("randomRotation", 1.);
    let spin = v("spin", 0.).to_radians();
    let spin_var = unit("spinVariation", 0.5);
    let scale = v("size", 1.).clamp(0., 10.);
    let size_var = unit("sizeVariation", 0.6);
    let end = v("endSize", 1.).clamp(0., 10.);
    let fade_in = unit("fadeIn", 0.05);
    let fade_out = unit("fadeOut", 0.15);
    let twinkle = unit("twinkle", 0.);
    let colors = [
        tint(e, "color", frame, 0xffffffff),
        tint(e, "color2", frame, 0xff8fd3ff),
    ];
    let color_mode = v("colorMode", 0.) as u8;
    let variation = unit("colorVariation", 0.);
    let seed = v("seed", 0.).to_bits() ^ 0x9e3779b9;
    let radius = match kind {
        1 => 10.,
        2 => 8.,
        3 => 20.,
        4 => 2.,
        5 | 6 => 16.,
        7 => 11.,
        8 => 1.,
        _ => 3.5,
    };
    let mut out = Vec::new();
    // Bound pathological repeated bursts even when all candidates have faded.
    let budget = if kind == 8 { 512 } else { 8192 };
    for index in 0..budget {
        let birth = last - index / count;
        let t = (time - birth as f32 * interval).max(0.);
        if (birth < 0 && !prewarm)
            || t >= lifetime * (1. + life_var)
            || (interval == 0. && birth < 0)
        {
            break;
        }
        let id = birth.wrapping_mul(1001).wrapping_add(index % count);
        let rand = |axis| noise(id, axis, seed);
        let signed = |axis| rand(axis) * 2. - 1.;
        let life = lifetime * (1. + signed(0) * life_var);
        if t >= life {
            continue;
        }
        let progress = t / life;
        let mut fade = e.strength.clamp(0., 1.);
        if fade_in > 0. {
            fade *= (progress / fade_in).min(1.);
        }
        if fade_out > 0. {
            fade *= ((1. - progress) / fade_out).min(1.);
        }
        fade *= 1. - twinkle * 0.5 * (1. + (TAU * rand(1) + t * (7. + rand(2) * 9.)).sin());
        let source = match emitter {
            1 => Vec2::new(signed(3) * size.x * 0.5, 0.),
            2 => Vec2::new(signed(3), signed(4)) * size * 0.5,
            3 => {
                let mut dist = rand(3) * length;
                outlines
                    .iter()
                    .find_map(|path| {
                        if dist <= path.length() {
                            Some(path.sample(dist / path.length()).0)
                        } else {
                            dist -= path.length();
                            None
                        }
                    })
                    .unwrap_or_default()
            }
            _ => Vec2::ZERO,
        };
        let launch = Vec2::angled(direction + signed(5) * spread * 0.5)
            * speed
            * (1. + signed(6) * speed_var);
        // Exact integration of dv/dt = force - drag*v with a stable zero-drag limit.
        let decay = (-drag * t).exp();
        let (travel, accel) = if drag * t < 0.001 {
            (t * (1. - drag * t * 0.5), t * t * (0.5 - drag * t / 6.))
        } else {
            let travel = -(-drag * t).exp_m1() / drag;
            (travel, (t - travel) / drag)
        };
        let phase = rand(7) * TAU;
        let orbit = Vec2::angled(phase + omega * t);
        let drift = (orbit - Vec2::angled(phase)) * swirl;
        let z = if depth {
            (z_speed + signed(8) * z_spread) * travel
        } else {
            0.
        };
        let plane = 1. - z * perspective;
        if plane <= 0.05 {
            continue;
        }
        let offset = (origin + source * extent + launch * travel + force * accel + drift) / plane;
        let base = if follow {
            (launch * decay + force * travel - orbit.rot90() * omega * swirl).angle()
        } else {
            signed(9) * rotation
        };
        let angle = base + t * spin * (1. + signed(10) * spin_var);
        let size =
            radius * scale * (1. + signed(11) * size_var) * (1. + progress * (end - 1.)) / plane;
        let mix = match color_mode {
            1 => rand(12),
            2 => progress,
            _ => 0.,
        };
        let [r, g, b, a] =
            std::array::from_fn(|i| colors[0][i] + (colors[1][i] - colors[0][i]) * mix);
        let rgb = if variation > 0. {
            let mut hsv = Hsva::from_rgb([r, g, b]);
            hsv.h = (hsv.h + signed(13) * variation * 0.5).rem_euclid(1.);
            hsv.to_rgb()
        } else {
            [r, g, b]
        };
        let [r, g, b] = rgb.map(|c| (255. * c).round() as u8);
        let color = Color32::from_rgba_unmultiplied(r, g, b, (255. * fade * a).round() as u8);
        if color.a() > 0 && size > 0. && offset.is_finite() {
            out.push(Particle {
                offset,
                angle,
                size,
                color,
                z,
            });
        }
    }
    if depth {
        out.sort_by(|a, b| a.z.total_cmp(&b.z));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn sample(parameters: Value, time: f32) -> Vec<Particle> {
        let e = Effect {
            id: "test".into(),
            effect_type: "particles".into(),
            enabled: true,
            strength: 1.,
            parameters: serde_json::from_value(parameters).unwrap(),
            keyframes: Default::default(),
        };
        simulate(&e, time * 24., time, Vec2::splat(100.), &[], 0)
    }

    #[test]
    fn prewarm_and_seek_preserve_birth_ids() {
        let mut p = json!({"rate":4,"lifetime":2,"lifeVariation":0,"fadeIn":0,"seed":3});
        let full = sample(p.clone(), 0.);
        assert_eq!(full.len(), 8);
        p["prewarm"] = false.into();
        let start = sample(p.clone(), 0.);
        assert_eq!(start, full[..1]);
        let later = sample(p.clone(), 0.5);
        assert_eq!(later.len(), 3);
        assert_eq!(later[2].size, start[0].size);
        assert_eq!(sample(p.clone(), 0.), start);
        p["rate"] = 0.into();
        assert!(sample(p, 0.).is_empty());
    }

    #[test]
    fn burst_repeat_and_beat_division() {
        let mut p =
            json!({"emission":1,"count":4,"start":2,"fadeIn":0,"lifetime":1,"lifeVariation":0});
        assert!(sample(p.clone(), 1.).is_empty());
        assert_eq!(sample(p.clone(), 2.).len(), 4);
        assert!(sample(p.clone(), 3.).is_empty());
        p["every"] = 0.5.into();
        assert_eq!(sample(p.clone(), 3.).len(), 8);
        p["emission"] = 2.into();
        p["beats"] = 1.into();
        p["bpm"] = 60.into();
        assert!(sample(p.clone(), 1.).is_empty());
        assert_eq!(sample(p, 2.).len(), 4);
    }

    #[test]
    fn ballistic_motion_color_and_perspective() {
        let mut p = json!({
            "emission":1,"count":1,"lifetime":2,"lifeVariation":0,"position":[1,2],
            "emitter":0,"speed":10,"speedVariation":0,"direction":0,"spread":0,
            "gravity":20,"wind":4,"drag":0,"swirl":0,"colorMode":2,
            "color":"#ff0000","color2":"#0000ff","orientation":1
        });
        let a = sample(p.clone(), 1.).remove(0);
        assert_eq!(a.offset, Vec2::new(13., 12.));
        assert!((a.angle - 20f32.atan2(14.)).abs() < 1e-5);
        assert_eq!(a.color, Color32::from_rgb(128, 0, 128));
        p["depth"] = true.into();
        p["zSpeed"] = 50.into();
        let b = sample(p, 1.).remove(0);
        assert_eq!(b.offset, 2. * a.offset);
        assert_eq!(b.size, 2. * a.size);
    }
}
