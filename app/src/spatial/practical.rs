//! A native localized fill light with an editable, scene-relative power track.
use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub position: [f32; 3],
    pub color: [u8; 3],
    pub radius: f32,
    pub power: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            position: [0.2, -0.15, 0.3],
            color: [255, 183, 87],
            radius: 0.55,
            power: 0.8,
        }
    }
}
impl Settings {
    pub(crate) fn validate(self) -> Result<Self, String> {
        if self.position.iter().all(|x| (-5.0..=5.0).contains(x))
            && (0.02..=5.).contains(&self.radius)
            && (0.0..=2.0).contains(&self.power)
        {
            Ok(self)
        } else {
            Err("Practical light: position −5…5, radius 0.02…5, power 0…2".into())
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub(crate) struct Key {
    pub time: f32,
    pub power: f32,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct Light {
    pub settings: Settings,
    #[serde(default)]
    pub keys: Vec<Key>,
}
impl Light {
    pub(super) fn sample(&self, time: f32) -> f32 {
        let keys = &self.keys;
        let fallback = self.settings.power.clamp(0., 2.);
        if keys.is_empty() {
            return fallback;
        }
        let i = keys.partition_point(|k| k.time <= time);
        if i == 0 {
            return keys[0].power.clamp(0., 2.);
        }
        if i >= keys.len() {
            return keys[keys.len() - 1].power.clamp(0., 2.);
        }
        let (a, b) = (keys[i - 1], keys[i]);
        let t = ((time - a.time) / (b.time - a.time).max(1e-6)).clamp(0., 1.);
        // Smooth cue transitions, unless adjacent frames request a cut.
        let t = t * t * (3. - 2. * t);
        (a.power + (b.power - a.power) * t).clamp(0., 2.)
    }
    pub(super) fn key(&mut self, time: f32, power: f32) -> Result<(), String> {
        if !time.is_finite() || !(0.0..=2.0).contains(&power) {
            return Err("Invalid practical-light key".into());
        }
        if let Some(k) = self.keys.iter_mut().find(|k| (k.time - time).abs() < 1e-5) {
            k.power = power;
            return Ok(());
        }
        if self.keys.len() >= 600 {
            return Err("Practical-light track already has 600 keys".into());
        }
        self.keys.push(Key { time, power });
        self.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(())
    }
}
pub(super) fn controls(ui: &mut egui::Ui, light: &mut Option<Light>, time: f32) -> bool {
    let before = light.clone();
    let mut enabled = light.is_some();
    if ui.checkbox(&mut enabled, "Practical color light").changed() {
        *light = enabled.then(Light::default);
    }
    if let Some(l) = light {
        for (label, x) in ["Light X", "Light Y", "Light Z"]
            .into_iter()
            .zip(&mut l.settings.position)
        {
            ui.add(egui::Slider::new(x, -1.0..=1.0).text(label));
        }
        ui.color_edit_button_srgb(&mut l.settings.color);
        ui.add(egui::Slider::new(&mut l.settings.radius, 0.02..=3.).text("Radius"));
        let mut power = l.sample(time);
        if ui
            .add(egui::Slider::new(&mut power, 0.0..=2.0).text("Light power"))
            .changed()
        {
            if l.keys.is_empty() {
                l.settings.power = power;
            } else {
                let _ = l.key(time, power);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Key power at playhead").clicked() {
                let _ = l.key(time, power);
            }
            if ui.button("Clear power keys").clicked() {
                l.keys.clear();
                l.settings.power = power;
            }
            ui.small(format!("{} power keys", l.keys.len()));
        });
        ui.small("Localized world-space fill; no point-light shadow casting. Color and attenuation render in preview and export.");
    }
    before != *light
}
