//! One project-space field for the polygon outline and the inverse pixel map.
use super::{active, background, fx, kernels, Effect, Grid, Layer, LayerKind, RgbaImage};
use crate::state::FillMode;
use eframe::egui::{emath::Rot2, vec2, Vec2};
use exomotion_shared::easing::simplex_noise2;

// The outline can replace only the first pixel operation on a plain fill.
// Repeated displacements need the same undistorted origin and extent in all passes.
pub(crate) fn outline(layer: &Layer, frame: f32) -> Option<&Effect> {
    if layer.kind != LayerKind::Shape
        || layer.fill_mode != FillMode::Solid
        || layer.vector.is_some()
        || layer.stroke_enabled
        || (layer.border_added && layer.border_enabled)
        || layer.shadow_enabled
        || fx::active(layer, "turbulentdisplace").is_none()
        || fx::active(layer, "particles").is_some()
        || background::needed(layer)
    {
        return None;
    }
    let mut effects = layer.effects.iter().filter(|e| active(e, frame));
    let first = effects.next()?;
    (fx::key(first) == "turbulentdisplace" && !effects.any(|e| fx::key(e) == "turbulentdisplace"))
        .then_some(first)
}

pub(crate) struct Field {
    pub(crate) screen: bool,
    extent: f32,
    span: f32,
    offset: Vec2,
    wavelength: Vec2,
    drift: Vec2,
    seed: Vec2,
    phase: Vec2,
    direction: u8,
    constrain: bool,
    standard: bool,
    octaves: u32,
    bias: f32,
    amount: f32,
}

impl Field {
    pub(crate) fn new(e: &Effect, frame: f32, extent: f32, canvas: Vec2) -> Self {
        let value = |id, default| fx::value(e, id, frame, default);
        let pair = |id, default| Vec2::from(fx::pair(e, id, frame, [default; 2]));
        let screen = value("screenSpace", 0.) >= 0.5;
        let span = if screen { canvas.min_elem() } else { extent };
        let stretch = pair("stretch", 1.).clamp(Vec2::splat(0.01), Vec2::splat(10.));
        let wavelength = stretch * (span * value("scale", 1.).clamp(0.01, 50.) / 3.);
        Self {
            screen,
            extent,
            span,
            wavelength,
            offset: pair("offset", 0.),
            drift: pair("parallax", 0.) / wavelength,
            direction: value("direction", 5.).round() as u8,
            constrain: value("singleAxis", 1.) >= 0.5,
            bias: value("bias", 0.).clamp(-1., 1.),
            octaves: value("octaves", 6.).round().clamp(1., 9.) as u32,
            seed: value("seed", 0.) * vec2(13., -6.5),
            phase: value("evolution", 0.) * vec2(0.73, 0.47),
            standard: value("style", 1.) >= 0.5,
            amount: value("strength", 0.25).clamp(0., 2.5),
        }
    }

    // The outline moves vertices forward. For pixels evaluate the field at the
    // destination and undo its translation, rotation and dilation. Constrained
    // rows, columns, rays and rings keep their sampling coordinate unchanged.
    pub(crate) fn map(&self, p: Vec2, sample: Vec2, inverse: bool, strength: f32) -> Vec2 {
        let sample = sample - self.offset;
        let q = if self.constrain {
            match self.direction {
                1 => vec2(0., sample.y),
                2 => vec2(sample.x, 0.),
                3 => sample.normalized() * (self.span * 0.5),
                4 => vec2(sample.length(), 0.),
                _ => sample,
            }
        } else {
            sample
        } / self.wavelength;
        let noise = |channel: Vec2| {
            let mut sum = 0.;
            let mut weight = 0.;
            let mut freq = 1.;
            for _ in 0..self.octaves {
                // Offset travels with all detail. Parallax shifts finer octaves less.
                let v = q * freq + self.drift + self.phase + self.seed + channel;
                sum += simplex_noise2(v.x as f64, v.y as f64, self.standard) as f32 / freq;
                weight += 1. / freq;
                freq *= 2.;
            }
            (sum / weight + self.bias) * (self.amount * strength)
        };
        let x = || noise(Vec2::ZERO);
        let y = || noise(vec2(37.1, 91.7));
        let sign = if inverse { -1. } else { 1. };
        let distance = self.extent * 0.14 * sign;
        match self.direction {
            0 => p + vec2(x(), y()) * distance,
            1 => p + Vec2::X * (x() * distance),
            2 => p + Vec2::Y * (y() * distance),
            _ => {
                let radial = if self.direction == 4 {
                    1.
                } else {
                    (1. + x() * 0.28).max(0.)
                };
                let scale = if inverse {
                    radial.max(1e-6).recip()
                } else {
                    radial
                };
                let angle = if self.direction == 3 {
                    0.
                } else {
                    sign * y() * 0.28
                };
                self.offset + kernels::rotate(p - self.offset, angle) * scale
            }
        }
    }
}

pub(super) fn padding(
    e: &Effect,
    frame: f32,
    size: Vec2,
    pad: Vec2,
    unit: f32,
    rotation: f32,
) -> Vec2 {
    let bound = fx::value(e, "strength", frame, 0.25).clamp(0., 2.5)
        * (1. + fx::value(e, "bias", frame, 0.).clamp(-1., 1.).abs());
    let axis = Vec2::angled(rotation.to_radians());
    let distance = size.min_elem() * 0.14 * bound;
    match fx::value(e, "direction", frame, 5.).round() as u8 {
        0 => (axis.abs() + axis.rot90().abs()) * distance,
        1 => axis.abs() * distance,
        2 => axis.rot90().abs() * distance,
        direction => {
            let offset = Vec2::from(fx::pair(e, "offset", frame, [0.; 2])) * unit;
            let radius = (size * 0.5 + pad).length() + offset.length();
            let dilation = if direction == 4 { 0. } else { 0.28 * bound };
            let chord = if direction == 3 {
                0.
            } else {
                2. * (0.14 * bound).sin()
            };
            Vec2::splat(radius * (dilation + chord))
        }
    }
}

pub(super) fn render(src: &RgbaImage, e: &Effect, frame: f32, g: Grid, rotation: f32) -> RgbaImage {
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let screen_center = g.canvas * 0.5 - g.origin - Vec2::splat(0.5);
    let field = Field::new(
        e,
        frame,
        g.content.size().min_elem() / g.unit,
        g.canvas / g.unit,
    );
    let forward = Rot2::from_angle(rotation.to_radians());
    let reverse = forward.inverse();
    let lookup = |at: Vec2| {
        let p = reverse * (at - center) / g.unit;
        let sample = if field.screen {
            (at - screen_center) / g.unit
        } else {
            p
        };
        // The raster stack mixes effect opacity once after this pass.
        let q = field.map(p, sample, true, 1.);
        forward * (q - p) * g.unit
    };
    let (w, h) = src.dimensions();
    // Locked rows and columns need a single field evaluation per line.
    let shifts = if field.constrain && rotation == 0. {
        match field.direction {
            1 => (0..h)
                .map(|y| lookup(vec2(0., y as f32)))
                .collect::<Vec<_>>(),
            2 => (0..w).map(|x| lookup(vec2(x as f32, 0.))).collect(),
            _ => vec![],
        }
    } else {
        vec![]
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let p = vec2(x as f32, y as f32);
        let delta = if shifts.is_empty() {
            lookup(p)
        } else {
            shifts[if field.direction == 1 { y } else { x } as usize]
        };
        kernels::bytes(kernels::sample(src, p + delta))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixel_effects::{needed, padding, process};
    use eframe::egui::{pos2, Color32, Rect};
    use exomotion_shared::project::{Interpolation, Keyframe};
    use image::Rgba;
    use serde_json::json;

    fn fixture() -> (Layer, Grid, RgbaImage) {
        let mut layer = Layer::new(
            "Source".into(),
            LayerKind::Media,
            "Rectangle",
            Color32::WHITE,
            0.,
            2.,
        );
        layer.effects.push(Effect {
            id: "warp".into(),
            effect_type: "turbulentdisplace".into(),
            enabled: true,
            strength: 1.,
            parameters: Default::default(),
            keyframes: Default::default(),
        });
        let g = Grid {
            canvas: Vec2::splat(96.),
            origin: Vec2::splat(16.),
            unit: 1.,
            fps: 24.,
            content: Rect::from_min_size(pos2(12., 16.), vec2(40., 32.)),
        };
        let src = RgbaImage::from_fn(64, 64, |x, y| {
            if (12..52).contains(&x) && (16..48).contains(&y) {
                Rgba([3 * x as u8, 2 * y as u8, 91, 180])
            } else {
                Rgba([0; 4])
            }
        });
        (layer, g, src)
    }

    #[test]
    fn turbulent_raster_warps_premultiplied_layer_pixels() {
        let (mut layer, g, src) = fixture();
        let mut modes = vec![];
        for direction in 0..6 {
            layer.effects[0]
                .parameters
                .insert("direction".into(), json!(direction));
            let mut out = src.clone();
            process(&mut out, &layer, 0., g);
            assert_ne!(out, src);
            assert!(!modes.contains(&out));
            assert!(out.pixels().all(|p| p.0[..3].iter().all(|&c| c <= p[3])));
            let margin = padding(&layer, 0., g.canvas, g.fps, g.content.size(), g.unit);
            assert!(margin.max_elem() > 0.);
            if direction == 1 {
                assert_eq!(margin.y, 0.);
                assert!(out
                    .enumerate_pixels()
                    .any(|(x, _, p)| !(12..52).contains(&x) && p[3] > 0));
                assert!(out
                    .enumerate_pixels()
                    .all(|(_, y, p)| (16..48).contains(&y) || p[3] == 0));
            }
            modes.push(out);
        }
        layer.effects[0].parameters.clear();
        for (kind, fill, vector) in [
            (LayerKind::Text, FillMode::Solid, false),
            (LayerKind::Shape, FillMode::Gradient, false),
            (LayerKind::Shape, FillMode::Media, false),
            (LayerKind::Shape, FillMode::Solid, true),
        ] {
            layer.kind = kind;
            layer.fill_mode = fill;
            layer.vector = vector.then(|| crate::vector::Path {
                contours: vec![],
                keys: vec![],
            });
            assert!(needed(&layer, 0.));
            let mut out = src.clone();
            process(&mut out, &layer, 0., g);
            assert_eq!(out, modes[5]);
        }
    }

    #[test]
    fn turbulent_outline_and_raster_respect_stack_order() {
        let (mut layer, g, src) = fixture();
        layer.kind = LayerKind::Shape;
        layer.fill_mode = FillMode::Solid;
        let mut out = src.clone();
        assert!(outline(&layer, 0.).is_some());
        assert!(!needed(&layer, 0.));
        assert_eq!(
            padding(&layer, 0., g.canvas, g.fps, g.content.size(), g.unit),
            Vec2::ZERO
        );
        process(&mut out, &layer, 0., g);
        assert_eq!(out, src);

        let warp = layer.effects[0].clone();
        let mut first = warp.clone();
        first.effect_type = "invert".into();
        layer.effects.push(first);
        process(&mut out, &layer, 0., g);
        let mut inverted = src.clone();
        let mut plain = layer.clone();
        plain.effects.remove(0);
        process(&mut inverted, &plain, 0., g);
        assert_eq!(out, inverted);

        layer.effects.swap(0, 1);
        assert!(outline(&layer, 0.).is_none());
        let mut out = src.clone();
        process(&mut out, &layer, 0., g);
        assert_eq!(out, render(&inverted, &warp, 0., g, 0.));

        layer.effects[0] = warp.clone();
        assert!(outline(&layer, 0.).is_none());
        let mut out = src.clone();
        process(&mut out, &layer, 0., g);
        let once = render(&src, &warp, 0., g, 0.);
        assert_ne!(out, once);
        assert_eq!(out, render(&once, &warp, 0., g, 0.));
    }

    #[test]
    fn turbulent_screen_space_and_strength_are_seekable() {
        let (mut layer, mut g, src) = fixture();
        layer.effects[0].keyframes.insert(
            "strength".into(),
            [0, 20]
                .into_iter()
                .map(|frame| Keyframe {
                    curve: None,
                    frame,
                    value: json!(frame as f32 / 20.),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        let apply = |layer: &Layer, frame, grid| {
            let mut out = src.clone();
            process(&mut out, layer, frame, grid);
            out
        };
        assert!(!needed(&layer, 0.));
        assert_eq!(apply(&layer, 0., g), src);
        let middle = apply(&layer, 10., g);
        assert_ne!(middle, apply(&layer, 20., g));
        g.origin.x += 17.;
        assert_eq!(middle, apply(&layer, 10., g));
        layer.effects[0]
            .parameters
            .insert("screenSpace".into(), true.into());
        let shifted = apply(&layer, 10., g);
        g.origin.x -= 17.;
        assert_ne!(shifted, apply(&layer, 10., g));
        layer.effects[0].enabled = false;
        assert_eq!(apply(&layer, 10., g), src);
    }
}
