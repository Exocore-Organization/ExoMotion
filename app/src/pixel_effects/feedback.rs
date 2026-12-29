//! Spatial feedback samples the same source repeatedly. The non-video
//! datamosh mode advects blocks from a deterministic field indexed by
//! clip-relative time, so random seeks match sequential rendering.
use super::{
    fx,
    kernels::{bytes, mix, sample},
    stage, Effect, Grid, Layer, RgbaImage, Stage,
};
use eframe::egui::{emath::Rot2, vec2, Vec2};

type Pixel = [f32; 4];

pub(super) fn render(src: &RgbaImage, layer: &Layer, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    match fx::key(e) {
        "videofeedback" if fx::value(e, "trails", f, 0.) >= 0.5 => trails(src, layer, e, f, g),
        "videofeedback" => feedback(src, e, f, g),
        "datamosh" => blocks(src, e, f, g),
        _ => unreachable!(),
    }
}

struct CopyStyle {
    alpha: f32,
    hue: [f32; 3],
}

impl CopyStyle {
    fn new(alpha: f32, angle: f32) -> Self {
        // Rodrigues rotation around the gray axis leaves neutrals fixed.
        let (s, c) = angle.sin_cos();
        let bias = (1. - c) / 3.;
        let spin = s / 3_f32.sqrt();
        Self {
            alpha,
            hue: [bias + c, bias - spin, bias + spin],
        }
    }

    fn over(&self, dst: &mut Pixel, src: Pixel, mode: u8) {
        let a = src[3] * self.alpha;
        let remaining = 1. - a / 255.;
        let alpha = a + dst[3] * remaining;
        let [u, v, w] = self.hue;
        for (i, c) in dst[..3].iter_mut().enumerate() {
            let value = src[i] * u + src[(i + 1) % 3] * v + src[(i + 2) % 3] * w;
            let top = value.clamp(0., src[3]) * self.alpha;
            *c = match mode {
                1 => (*c + top).min(alpha),
                2 => *c + top - *c * top / 255.,
                _ => *c * remaining + top,
            };
        }
        dst[3] = alpha;
    }
}

fn feedback(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let val = |k, d| fx::value(e, k, f, d);
    let delta = |k| Vec2::from(fx::pair(e, k, f, [0.; 2])) * g.unit;
    let count = val("copies", 24.).round().clamp(1., 64.) as usize;
    let zoom = val("zoom", 0.85).clamp(0.1, 1.5);
    let inverse = Vec2::angled(-val("rotation", 0.).to_radians()) / zoom;
    let offset = delta("offset");
    let pivot = if val("useLayerTransform", 1.) >= 0.5 {
        g.content.center().to_vec2()
    } else {
        g.canvas * 0.5 - g.origin
    };
    let center = pivot + delta("center") - Vec2::splat(0.5);
    let blend = val("blend", 0.) as u8;
    let hue = val("hueShift", 0.).to_radians();
    let fade = val("fade", 0.9).clamp(0., 1.);
    let styles: Vec<_> = (1..=count)
        .map(|i| CopyStyle::new(fade.powi(i as i32), hue * i as f32))
        .take_while(|p| p.alpha > 0.)
        .collect();
    let limit = vec2(src.width() as f32, src.height() as f32);
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let mut dst = src[(x, y)].0.map(f32::from);
        let mut uv = vec2(x as f32, y as f32);
        for style in &styles {
            let p = uv - center - offset;
            uv = center + inverse * p.x - inverse.rot90() * p.y;
            if uv.min_elem() <= -1. || (uv - limit).max_elem() >= 0. {
                break;
            }
            let tex = sample(src, uv);
            if tex[3] > 0. {
                style.over(&mut dst, tex, blend);
            }
        }
        bytes(dst)
    })
}

// A trail reuses the current texture at historical layer transforms. No
// decoder state or earlier video pixels are retained across preview seeks.
struct Trail {
    center: Vec2,
    x: Vec2,
    y: Vec2,
    style: CopyStyle,
    blend: u8,
}

impl Trail {
    fn extent(&self, half: Vec2) -> Vec2 {
        self.x.abs() * half.x + self.y.abs() * half.y
    }
}

fn history(layer: &Layer, e: &Effect, frame: f32, canvas: Vec2, fps: f32, unit: f32) -> Vec<Trail> {
    let fps = fps.max(1.);
    let pose = |f: f32| {
        let t = f / fps;
        let p = layer.pose_at(layer.start_sec + t);
        let mut motion = fx::PoseDelta::default();
        for other in layer.effects.iter().filter(|other| {
            other.enabled && other.strength > 0. && stage(fx::key(other)) == Some(Stage::Transform)
        }) {
            motion.add(other, t, fps, canvas / unit.max(1e-5));
        }
        (
            (Vec2::from(p.position) + Vec2::from(motion.position)) * canvas,
            (Vec2::from(p.scale) * Vec2::from(motion.scale)).abs(),
            Rot2::from_angle((p.rotation + motion.rotation).to_radians()),
        )
    };
    let count = fx::value(e, "copies", frame, 24.).round().clamp(1., 64.) as usize;
    let mut taps = Vec::with_capacity(count);
    let (position, scale, rotation) = pose(frame);
    let unrotate = rotation.inverse();
    let screen = (Vec2::splat(0.5) - Vec2::from(layer.position)) * canvas;
    let mut at = frame;
    let mut transform = Rot2::IDENTITY;
    let mut translation = Vec2::ZERO;
    let mut alpha = 1.;
    let mut hue = 0.;
    for _ in 0..count {
        at -= (fx::value(e, "delay", at, 0.).clamp(0., 1.) * fps).max(1.);
        if at < -1e-4 {
            break;
        }
        at = at.max(0.);
        let val = |id, d| fx::value(e, id, at, d);
        let delta = |id| Vec2::from(fx::pair(e, id, at, [0.; 2])) * unit;
        alpha *= val("fade", 0.9).clamp(0., 1.);
        if alpha < 0.5 / 255. {
            break;
        }
        hue += val("hueShift", 0.).to_radians();
        let (prior, size, angle) = pose(at);
        let shift = prior - position;
        let ratio = size / scale.max(Vec2::splat(1e-6));
        let pivot = if val("useLayerTransform", 1.) >= 0.5 {
            shift
        } else {
            screen
        } + delta("center");
        let step =
            Rot2::from_angle(val("rotation", 0.).to_radians()) * val("zoom", 0.85).clamp(0.1, 1.5);
        // Nest the older adjustment inside all more recent copies. The pose
        // itself is relative to the current frame, so movement is applied once.
        translation += transform * (pivot + delta("offset") - step * pivot);
        transform = transform * step;
        if transform.length_squared() < 1e-12 {
            break;
        }
        let direction = |v| transform * (angle * (ratio * (unrotate * v)));
        taps.push(Trail {
            center: translation + transform * shift,
            x: direction(Vec2::X),
            y: direction(Vec2::Y),
            style: CopyStyle::new(alpha, hue),
            blend: val("blend", 0.) as u8,
        });
    }
    taps
}

pub(super) fn padding(
    layer: &Layer,
    e: &Effect,
    frame: f32,
    canvas: Vec2,
    fps: f32,
    unit: f32,
    half: Vec2,
) -> Vec2 {
    if fx::value(e, "trails", frame, 0.) < 0.5 {
        return Vec2::ZERO;
    }
    let mut bounds = half;
    for tap in history(layer, e, frame, canvas, fps, unit) {
        bounds = bounds.max(tap.center.abs() + tap.extent(half));
    }
    (bounds - half).min(canvas)
}

fn trails(src: &RgbaImage, layer: &Layer, e: &Effect, frame: f32, g: Grid) -> RgbaImage {
    let mut out = src.clone();
    let origin = g.content.center().to_vec2() - Vec2::splat(0.5);
    let limit = vec2(src.width() as f32, src.height() as f32);
    let half = (origin + Vec2::splat(1.)).max(limit - origin);
    for tap in history(layer, e, frame, g.canvas, g.fps, g.unit) {
        let det = tap.x.x * tap.y.y - tap.x.y * tap.y.x;
        if !det.is_finite() || det.abs() < 1e-9 {
            continue;
        }
        let dx = vec2(tap.y.y, -tap.x.y) / det;
        let dy = vec2(-tap.y.x, tap.x.x) / det;
        let center = origin + tap.center;
        // Restrict each pass to its projected rectangle. A later copy can
        // return to the canvas after a previous pose was entirely outside.
        let extent = tap.extent(half);
        let lo = (center - extent).floor().max(Vec2::ZERO);
        let hi = (center + extent).ceil().min(limit);
        for y in lo.y as u32..hi.y as u32 {
            let row = origin + dy * (y as f32 - center.y);
            for x in lo.x as u32..hi.x as u32 {
                let tex = sample(src, row + dx * (x as f32 - center.x));
                if tex[3] > 0. {
                    let pixel = &mut out[(x, y)];
                    let mut dst = pixel.0.map(f32::from);
                    tap.style.over(&mut dst, tex, tap.blend);
                    *pixel = bytes(dst);
                }
            }
        }
    }
    out
}

fn blocks(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let val = |k, d| fx::value(e, k, f, d);
    let fps = g.fps.max(1.);
    let start = val("start", 0.) * fps;
    let end = val("end", 2.) * fps;
    let intensity = val("intensity", 1.);
    if f <= start || f >= end || intensity <= 0. {
        return src.clone();
    }
    let elapsed = f - start;
    let decay = val("decay", 0.05).clamp(0., 1.);
    let retain = (1. - decay).powf(elapsed);
    let distance = if decay == 0. {
        elapsed
    } else {
        (1. - retain) / decay
    };
    let block = (val("block", 16.) * g.unit).max(1.);
    let glitch = val("glitch", 0.1);
    let bloom = val("bloom", 0.3);
    let epoch = (elapsed / 4.).floor() as u32;
    let origin = g.content.min.to_vec2();
    let mut previous = (i32::MIN, i32::MIN);
    let mut drag = Vec2::ZERO;
    let weight = (intensity * retain).min(1.);
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32);
        let q = ((p + Vec2::splat(0.5) - origin) / block).floor();
        let key = (q.x as i32, q.y as i32);
        if key != previous {
            previous = key;
            let random = |s| fx::noise(key.0, key.1, s);
            // Horizontal bursts imitate corrupted motion vectors. Ordinary
            // blocks carry a slower coherent drift shared by neighboring rows.
            let flow = fx::noise(key.0.div_euclid(4), key.1.div_euclid(2), 628);
            let mut velocity = vec2(
                flow - 0.5 + 0.45 * (random(43) - 0.5),
                0.6 * (random(59) - 0.5),
            );
            if random(1283 ^ epoch) < glitch {
                velocity.x += (random(65137 ^ epoch) - 0.5) * 5.;
            }
            drag = velocity * (distance * intensity * block * 0.23);
        }
        let base = src[(x, y)].0.map(f32::from);
        let mut moved = sample(src, p - drag);
        if bloom > 0. {
            let trail = sample(src, p - drag * 0.5);
            let behind = bloom * (1. - moved[3] / 255.);
            for i in 0..3 {
                moved[i] += trail[i] * bloom * (1. - moved[i] / 255.);
            }
            moved[3] += trail[3] * behind;
        }
        bytes(std::array::from_fn(|i| mix(base[i], moved[i], weight)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::filter_chart;
    use image::Rgba;
    use serde_json::json;
    #[test]
    fn local_videofeedback() {
        let mut src = RgbaImage::new(49, 49);
        src[(40, 24)] = Rgba([160, 0, 0, 160]);
        let a = filter_chart(
            "videofeedback",
            json!({"copies":2,"zoom":0.5,"fade":0.5,"hueShift":120}),
            &src,
            0.,
        );
        assert_eq!(a[(40, 24)], src[(40, 24)]);
        assert_eq!(a[(32, 24)].0, [0, 80, 0, 80]);
        assert_eq!(a[(28, 24)].0, [0, 0, 40, 40]);
        assert_eq!(a[(26, 24)][3], 0);
    }
    #[test]
    fn local_videofeedback_transform_trails() {
        use crate::state::{LayerKind, TransformKeyframe};
        use eframe::egui::{Color32, Pos2, Rect};
        use exomotion_shared::project::{Interpolation, Keyframe};
        let mut layer = Layer::new(
            "Marker".into(),
            LayerKind::Media,
            "Rectangle",
            Color32::WHITE,
            2.,
            4.,
        );
        layer.transform_keyframes = [(2., 0.25), (3., 0.5)]
            .map(|(time_sec, x)| TransformKeyframe {
                channel: Default::default(),
                curve: None,
                time_sec,
                shape: layer.shape.clone(),
                position: [x, 0.5],
                z: 0.,
                scale: [0.5; 2],
                rotation: 0.,
                orbit: [0.; 3],
                skew_x: 0.,
                skew_y: 0.,
                aspect_lock: true,
            })
            .to_vec();
        let mut e = Effect {
            id: "trail".into(),
            effect_type: "videofeedback".into(),
            enabled: true,
            strength: 1.,
            parameters: serde_json::from_value(
                json!({"trails":true,"delay":0.5,"copies":4,"zoom":1,"fade":0.5}),
            )
            .unwrap(),
            keyframes: Default::default(),
        };
        let mut src = RgbaImage::new(65, 65);
        src[(36, 32)] = Rgba([180, 80, 0, 200]);
        let g = Grid {
            fps: 8.,
            unit: 1.,
            origin: Vec2::splat(-0.5),
            canvas: Vec2::splat(64.),
            content: Rect::from_min_size(Pos2::ZERO, Vec2::splat(65.)),
        };
        let at = |layer: &Layer, e: &Effect, f| render(&src, layer, e, f, g);
        assert_eq!(at(&layer, &e, 3.), src);
        let last = at(&layer, &e, 8.);
        assert_eq!(last[(28, 32)][3], 100);
        assert_eq!(last[(20, 32)][3], 50);
        assert_eq!(last[(12, 32)][3], 0);
        assert_eq!(at(&layer, &e, 4.)[(20, 32)][3], 0);
        assert_eq!(last, at(&layer, &e, 8.));
        assert_eq!(
            padding(&layer, &e, 8., g.canvas, g.fps, 1., Vec2::splat(16.)),
            vec2(16., 0.)
        );
        e.parameters.insert("delay".into(), 0.into());
        assert_eq!(at(&layer, &e, 1.)[(34, 32)][3], 100);
        // At the in-point the marker was half as wide and rotated clockwise.
        // Its first feedback offset is sampled there too, not at the playhead.
        layer.transform_keyframes[0].rotation = 90.;
        layer.transform_keyframes[0].scale = [0.25, 0.5];
        e.parameters.insert("delay".into(), 1.into());
        e.keyframes.insert(
            "offset".into(),
            [0, 8]
                .into_iter()
                .map(|frame| Keyframe {
                    curve: None,
                    frame,
                    value: json!([frame, 0]),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        let rotated = at(&layer, &e, 8.);
        assert_eq!(rotated[(16, 34)][3], 100);
        assert_eq!(rotated[(24, 34)][3], 0);
    }

    #[test]
    fn local_datamosh() {
        let src = RgbaImage::from_fn(64, 64, |x, y| Rgba([x as u8, y as u8, 96, 160]));
        let at = |f| {
            filter_chart(
                "datamosh",
                json!({"start":0.5,"end":1.,"block":8,"glitch":0.,"bloom":0.,"decay":0.}),
                &src,
                f,
            )
        };
        assert_eq!(at(12.), src);
        let moved = at(18.);
        assert_ne!(moved, src);
        assert_ne!(moved, at(20.));
        assert_eq!(at(24.), src);
        assert_eq!(moved, at(18.));
        // A complete block translates together, preserving the ramp slope.
        assert_eq!(moved[(36, 36)][0] - moved[(33, 36)][0], 3);
        assert!(moved.pixels().all(|p| p.0[..3].iter().all(|&c| c <= p[3])));
    }
}
