//! Handle positions are normalized so a saved curve is independent of panel size.
use super::*;
use exomotion_shared::easing::{ease, Easing, EasingType};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Motion {
    Bounce,
    Elastic,
    Wave,
    Noise,
    Steps,
    SpringSteps,
}

impl Motion {
    pub fn curve(self) -> Curve {
        let handle = match self {
            Self::Bounce => [0.28, 0.20],
            Self::Elastic => [0.22, 0.65],
            Self::Wave => [0.32, 0.5],
            Self::Noise => [0.36, 0.7],
            Self::Steps => [0.25, 0.],
            Self::SpringSteps => [0.25, 0.65],
        };
        Curve::Motion {
            mode: self,
            handle,
            reversed: false,
        }
    }

    pub fn is_steps(self) -> bool {
        matches!(self, Self::Steps | Self::SpringSteps)
    }

    pub fn sample(self, handle: [f32; 2], t: f32) -> f32 {
        let x = handle[0].clamp(0.04, 1.);
        let y = handle[1].clamp(0., 1.);
        let mut e = Easing::default();
        let (kind, params) = match self {
            Self::Bounce => {
                // First trough is at (length * (1+b)/2, 1-b).
                let b = (1. - y).clamp(0.08, 0.98);
                (EasingType::Bounce, [2. * x / (1. + b), b, 0., 0.])
            }
            Self::Elastic => (EasingType::Elastic, [x, 0., 0.24, y]),
            Self::Wave => (EasingType::Cyclic, [x, 0., y.clamp(0.05, 0.95), 1.]),
            Self::Noise => (EasingType::Random, [x, y * 0.6, 0.37, 0.5]),
            Self::Steps | Self::SpringSteps => {
                let n = (1. / x).round().clamp(1., 24.);
                let phase = t * n;
                let mut v = phase.fract();
                if self == Self::Steps {
                    v = if y == 0. {
                        0.
                    } else {
                        ((v - 1. + y) / y).clamp(0., 1.)
                    };
                    v = v * v * (3. - 2. * v);
                } else {
                    e.kind = EasingType::Elastic;
                    e.parameters[..4].copy_from_slice(&[0.36 - 0.25 * y, 0., 0.3, y]);
                    v = ease(&e, v);
                }
                return (phase.floor() + v) / n;
            }
        };
        e.kind = kind;
        e.count = 4;
        e.parameters[..4].copy_from_slice(&params);
        ease(&e, t)
    }
}

impl Curve {
    pub fn reversed(self) -> Self {
        match self {
            Self::Motion {
                mode,
                handle,
                reversed,
            } => Self::Motion {
                mode,
                handle,
                reversed: !reversed,
            },
            Self::Cubic([a, b, c, d]) => Self::Cubic([1. - c, 1. - d, 1. - a, 1. - b]),
            Self::Preset(BorderShadowEasing::EaseIn) => Self::Preset(BorderShadowEasing::EaseOut),
            Self::Preset(BorderShadowEasing::EaseOut) => Self::Preset(BorderShadowEasing::EaseIn),
            _ => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn easing_modes_are_deterministic_reversible_and_serializable() {
        for mode in [
            Motion::Steps,
            Motion::SpringSteps,
            Motion::Bounce,
            Motion::Elastic,
            Motion::Noise,
            Motion::Wave,
        ] {
            let c = mode.curve();
            let saved: Curve = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
            assert_eq!(saved, c);
            assert_eq!(saved.sample(0.), 0.);
            assert_eq!(saved.sample(1.), 1.);
            for i in 1..64 {
                let t = i as f32 / 64.;
                assert!(c.sample(t).is_finite());
                assert_eq!(c.reversed().sample(t), 1. - saved.sample(1. - t));
            }
        }
        let bounce = Motion::Bounce.curve();
        assert!((bounce.sample(0.28) - 0.20).abs() < 0.001);
        assert!(bounce.sample(0.155) > 0.98);
        assert_eq!(Motion::Steps.curve().sample(0.49), 0.25);
        assert_eq!(Motion::Steps.curve().sample(0.50), 0.5);
        assert!(Motion::Elastic.curve().sample(0.22) > 1.);
    }

    #[test]
    fn style_keys_sample_independently_and_legacy_markers_do_not_change_values() {
        use crate::state::{BorderShadowKeyframe, BorderShadowTab::*, LayerKind};
        let mut layer = Layer::new(
            "Test".into(),
            LayerKind::Shape,
            "Circle",
            Color32::WHITE,
            0.,
            2.,
        );
        let old: BorderShadowKeyframe =
            serde_json::from_str(r#"{"time_sec":0,"tab":"stroke"}"#).unwrap();
        layer.border_shadow_keyframes.push(old);
        let width = layer.stroke_width;
        for t in [0., 1.] {
            layer.border_width = 4. + 8. * t;
            layer.shadow_alpha = 80. * t;
            for tab in [Border, Shadow] {
                let mut k = BorderShadowKeyframe::capture(&layer, tab, t);
                if tab == Border {
                    k.curve = Some(Motion::Steps.curve());
                }
                layer.border_shadow_keyframes.push(k);
            }
        }
        let mut opened: Layer =
            serde_json::from_slice(&serde_json::to_vec(&layer).unwrap()).unwrap();
        opened.sample(0.375, 1., 60.);
        assert_eq!(opened.border_width, 6.);
        assert_eq!(opened.shadow_alpha, 30.);
        assert_eq!(opened.stroke_width, width);
    }
}
