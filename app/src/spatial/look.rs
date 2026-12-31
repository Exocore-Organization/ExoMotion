//! Optional native scene look. Legacy projects keep the exact old render until
//! the user enables it. All fields are editable and persist with scene geometry.
use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Look {
    pub shadow: f32,
    pub occlusion: f32,
    pub softness: f32,
    pub haze: f32,
    pub warmth: f32,
    pub vignette: f32,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            shadow: 0.76,
            occlusion: 0.55,
            softness: 0.,
            haze: 0.15,
            warmth: 0.25,
            vignette: 0.2,
        }
    }
}
impl Look {
    pub(crate) const PRESET_NAMES: [(&'static str, &'static str); 4] = [
        ("warm_interior", "Warm interior"),
        ("cool_outdoors", "Cool outdoors"),
        ("neutral", "Neutral"),
        ("soft_classroom", "Luminous classroom"),
    ];
    pub(crate) fn preset(id: &str) -> Option<Self> {
        Some(match id {
            "warm_interior" => Self {
                shadow: 0.8,
                occlusion: 0.6,
                softness: 0.5,
                haze: 0.08,
                warmth: 0.56,
                vignette: 0.22,
            },
            "cool_outdoors" => Self {
                shadow: 0.7,
                occlusion: 0.42,
                softness: 0.5,
                haze: 0.32,
                warmth: -0.22,
                vignette: 0.1,
            },
            "neutral" => Self {
                shadow: 0.7,
                occlusion: 0.45,
                softness: 0.25,
                haze: 0.,
                warmth: 0.,
                vignette: 0.,
            },
            "soft_classroom" => Self {
                shadow: 0.48,
                occlusion: 0.27,
                softness: 0.64,
                haze: 0.015,
                warmth: 0.28,
                vignette: 0.045,
            },
            _ => return None,
        })
    }
    pub(crate) fn validate(self) -> Result<Self, String> {
        if [
            self.shadow,
            self.occlusion,
            self.haze,
            self.vignette,
            self.softness,
        ]
        .iter()
        .all(|x| (0.0..=1.).contains(x))
            && (-1.0..=1.).contains(&self.warmth)
        {
            Ok(self)
        } else {
            Err("Scene look settings must be finite: shadow, occlusion, haze and vignette 0–1; warmth -1–1".into())
        }
    }
    pub(super) fn raster(self) -> exomotion_raster::cinematic::Settings {
        exomotion_raster::cinematic::Settings {
            shadow: self.shadow,
            occlusion: self.occlusion,
            softness: self.softness,
            haze: self.haze,
            warmth: self.warmth,
            vignette: self.vignette,
        }
    }
}
pub(super) fn controls(ui: &mut egui::Ui, look: &mut Option<Look>) -> bool {
    let before = *look;
    let mut enabled = look.is_some();
    if ui.checkbox(&mut enabled, "Cinematic lighting").changed() {
        *look = enabled.then(Look::default);
    }
    if let Some(l) = look.as_mut() {
        ui.horizontal_wrapped(|ui| {
            for (id, label) in Look::PRESET_NAMES {
                if ui.button(label).clicked() {
                    if let Some(preset) = Look::preset(id) {
                        *l = preset;
                    }
                }
            }
        });
        ui.add(egui::Slider::new(&mut l.shadow, 0.0..=1.0).text("Cast shadows"));
        ui.add(egui::Slider::new(&mut l.softness, 0.0..=1.0).text("Soft shadow PCF"));
        ui.add(egui::Slider::new(&mut l.occlusion, 0.0..=1.0).text("Contact shading"));
        ui.add(egui::Slider::new(&mut l.haze, 0.0..=1.0).text("Depth haze"));
        ui.add(egui::Slider::new(&mut l.warmth, -1.0..=1.0).text("Warmth"));
        ui.add(egui::Slider::new(&mut l.vignette, 0.0..=1.0).text("Vignette"));
        ui.small("Shadows use native solid mesh geometry; transparent media planes do not cast shadows. Preview and export share the same renderer.");
    }
    before != *look
}
