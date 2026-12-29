//! Sample turbulence in project pixels so preview zoom never changes the field.
use super::{shape_local_points, skew_point, world_point, Layer};
use crate::pixel_effects::turbulent::{outline, Field};
use crate::rig::Frame;
use eframe::egui::{Pos2, Rect, Vec2};

pub(super) fn displaced_outline(
    layer: &Layer,
    output: Vec2,
    frame: f32,
    rig: &Frame,
) -> Option<Vec<Pos2>> {
    let e = outline(layer, frame)?;
    if output.min_elem() <= 0. {
        return None;
    }
    let zoom = output.x / rig.width.max(1.);
    let canvas = (output / zoom).round();
    let size = canvas * Vec2::from(layer.scale).abs();
    let extent = size.min_elem();
    if extent <= 0. {
        return None;
    }
    let stage = Rect::from_min_size(Pos2::ZERO, canvas);
    let center = (Vec2::from(layer.position) * canvas).to_pos2();
    let field = Field::new(e, frame, extent, canvas);
    let displace = |p: Vec2| {
        let sample = if field.screen {
            let world = world_point(center, p.to_pos2(), layer.rotation);
            rig.map(layer, stage, skew_point(layer, center, world)) - stage.center()
        } else {
            p
        };
        field.map(p, sample, false, e.strength)
    };
    let points = shape_local_points(size, &layer.shape);
    if points.len() < 3 {
        return None;
    }
    let steps = 192usize.div_ceil(points.len());
    let mut result = Vec::with_capacity(points.len() * steps);
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        for i in 0..steps {
            let p = a.lerp(b, i as f32 / steps as f32);
            result.push((displace(p.to_vec2()) * zoom).to_pos2());
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LayerKind;
    use eframe::egui::Color32;
    use exomotion_shared::project::{Effect, Interpolation, Keyframe};
    use serde_json::json;

    fn shape() -> Layer {
        let mut layer = Layer::new(
            "Box".into(),
            LayerKind::Shape,
            "Rectangle",
            Color32::WHITE,
            0.,
            2.,
        );
        layer.scale = [0.5; 2];
        layer.effects.push(Effect {
            id: "test".into(),
            effect_type: "turbulentdisplace".into(),
            enabled: true,
            strength: 1.,
            parameters: Default::default(),
            keyframes: Default::default(),
        });
        layer
    }

    fn outline(layer: &Layer, frame: f32, zoom: f32) -> Vec<Pos2> {
        let mut rig = Frame::default();
        rig.width = 400.;
        displaced_outline(layer, Vec2::splat(400. * zoom), frame, &rig).unwrap()
    }

    #[test]
    fn turbulence_distinguishes_all_six_axes_and_constrains_sampling() {
        let mut layer = shape();
        let mut modes = Vec::new();
        for direction in 0..6 {
            layer.effects[0]
                .parameters
                .insert("direction".into(), direction.into());
            let points = outline(&layer, 0., 1.);
            assert!(!modes.contains(&points));
            let corner = points[0].to_vec2();
            match direction {
                1 => {
                    assert_eq!(corner.y, -100.);
                    let opposite = points[points.len() / 4];
                    assert!((opposite.x - corner.x - 200.).abs() < 0.001);
                    layer.effects[0]
                        .parameters
                        .insert("singleAxis".into(), false.into());
                    let unlocked = outline(&layer, 0., 1.);
                    assert_ne!(points, unlocked);
                    assert!(points.iter().zip(unlocked).all(|(a, b)| a.y == b.y));
                    layer.effects[0].parameters.remove("singleAxis");
                }
                2 => assert_eq!(corner.x, -100.),
                3 => assert_eq!(corner.x, corner.y),
                4 => assert!((corner.length() - 20000_f32.sqrt()).abs() < 0.001),
                _ => {}
            }
            modes.push(points);
        }
        assert_eq!(modes[5], outline(&shape(), 0., 1.));
    }

    #[test]
    fn turbulence_controls_change_the_field_and_match_preview_to_export() {
        let mut layer = shape();
        let base = outline(&layer, 0., 1.);
        for (id, value) in [
            ("parallax", json!([23, -41])),
            ("offset", json!([23, -41])),
            ("strength", json!(2.5)),
            ("evolution", json!(0.5)),
            ("scale", json!(50)),
            ("stretch", json!([0.5, 1.5])),
            ("seed", json!(0.17)),
            ("octaves", json!(1)),
            ("bias", json!(-0.5)),
            ("style", json!(0)),
        ] {
            layer.effects[0].parameters.insert(id.into(), value);
            assert_ne!(base, outline(&layer, 0., 1.), "{id}");
            layer.effects[0].parameters.remove(id);
        }
        layer.position = [0.6, 0.2];
        layer.rotation = 33.;
        assert_eq!(base, outline(&layer, 0., 1.));
        layer.effects[0]
            .parameters
            .insert("screenSpace".into(), true.into());
        let screen = outline(&layer, 0., 1.);
        assert_ne!(screen, base);
        for (p, q) in screen.iter().zip(outline(&layer, 0., 0.5)) {
            assert_eq!(p.to_vec2(), q.to_vec2() * 2.);
        }
        layer.position = [0.5, 0.5];
        assert_ne!(screen, outline(&layer, 0., 1.));
    }

    #[test]
    fn turbulence_keyframes_are_seekable_and_zero_strength_bypasses() {
        let mut layer = shape();
        layer.effects[0].keyframes.insert(
            "offset".into(),
            [0, 20]
                .into_iter()
                .map(|frame| Keyframe {
                    curve: None,
                    frame,
                    value: json!([frame, 0]),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        let middle = outline(&layer, 10., 1.);
        assert_ne!(middle, outline(&layer, 20., 1.));
        assert_eq!(middle, outline(&layer, 10., 1.));
        layer.effects[0].keyframes.clear();
        layer.effects[0]
            .parameters
            .insert("offset".into(), json!([10, 0]));
        assert_eq!(middle, outline(&layer, 0., 1.));
        layer.effects[0]
            .parameters
            .insert("strength".into(), 0.into());
        assert!(displaced_outline(&layer, Vec2::splat(400.), 0., &Frame::default()).is_none());
    }
}
