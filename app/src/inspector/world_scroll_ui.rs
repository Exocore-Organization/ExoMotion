//! Compact editor for the native per-layer picture clock, shared by mobile
//! and desktop. Edits are a draft until Apply, then one undoable operation.
use super::*;
use crate::world_scroll::{self, Settings};

#[derive(Clone)]
struct Draft {
    settings: Settings,
    original: Option<Settings>,
    rate_text: String,
}
impl Draft {
    fn format_rate(rate: f64) -> String {
        if rate.abs() >= 1e15 || (rate != 0. && rate.abs() < 1e-6) {
            format!("{rate:e}")
        } else {
            rate.to_string()
        }
    }
    fn new(original: Option<Settings>) -> Self {
        let settings = original.unwrap_or_default();
        Self { settings, original, rate_text: Self::format_rate(settings.rate) }
    }
    fn set_rate(&mut self, rate: f64) {
        self.settings.rate = rate;
        self.rate_text = Self::format_rate(rate);
    }
    fn parsed_rate(&self) -> Result<f64, &'static str> {
        let rate = self.rate_text.trim().parse::<f64>()
            .map_err(|_| "Enter a finite speed, e.g. 24 or -125.")?;
        if !rate.is_finite() {
            return Err("Enter a finite speed (no Infinity or NaN).");
        }
        Ok(rate)
    }
}

pub(crate) fn draw(ui: &mut egui::Ui, s: &mut EditorState) {
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    let Some(l) = s.selected().filter(|l| world_scroll::usable(l)) else {
        ui.label("Select an embedded 2D image or GIF.");
        if ui.button("Back").clicked() { s.tab = InspectorTab::LayerActions; }
        return;
    };
    let id = l.id.clone();
    let original = l.media_display.world_scroll;
    let fps = f64::from(s.fps());
    let key = egui::Id::unique(("world-scroll-panel", &s.project.id, &id));
    let mut draft = ui.ctx().data(|d| d.get_temp::<Draft>(key))
        .filter(|d| d.original == original)
        .unwrap_or_else(|| Draft::new(original));
    let p = theme::palette();
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
        ui.horizontal(|ui| {
            if mobile && ui.button("‹").on_hover_text("Back to layer tools").clicked() {
                s.tab = InspectorTab::LayerActions;
            }
            ui.label(egui::RichText::new("World Scroll").font(theme::font_bold(13.)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(egui::RichText::new(if original.is_some() { "ACTIVE" } else { "OFF" })
                    .font(theme::font_mono_semibold(10.)).color(if original.is_some() { p.accent } else { p.text_muted }));
            });
        });
        let body = (ui.available_height() - 43.).max(45.);
        egui::ScrollArea::vertical().id_salt(key.with("body"))
            .max_height(body).auto_shrink([false, false]).show(ui, |ui| {
                ui.label(egui::RichText::new("Repeat the image horizontally without moving its layer. Keep the character centered; use slower rates for distant scenery.")
                    .small().color(p.text_muted));
                ui.horizontal(|ui| {
                    let rate = draft.parsed_rate().unwrap_or(draft.settings.rate);
                    let speed = rate.abs();
                    if ui.selectable_label(!rate.is_sign_negative(), "← Left").clicked() { draft.set_rate(speed); }
                    if ui.selectable_label(rate.is_sign_negative(), "Right →").clicked() { draft.set_rate(-speed); }
                });
                // No fixed slider ceiling. This signed numeric field accepts
                // any finite f64, including scientific notation. Invalid text
                // remains visible and cannot silently replace a saved rate.
                ui.horizontal(|ui| {
                    ui.label("Speed");
                    let width = (ui.available_width() - 49.).max(64.);
                    ui.add_sized([width, 34.], egui::TextEdit::singleline(&mut draft.rate_text)
                        .id(key.with("precise-rate")).char_limit(64)
                        .hint_text("tiles/sec"));
                    ui.label("tiles/s");
                });
                let parsed = draft.parsed_rate();
                if let Ok(rate) = parsed {
                    draft.settings.rate = rate;
                } else if let Err(e) = parsed {
                    ui.label(egui::RichText::new(e).small().color(Color32::from_rgb(220, 96, 88)));
                }
                ui.horizontal_wrapped(|ui| {
                    let sign = if draft.settings.rate.is_sign_negative() { -1. } else { 1. };
                    // Fast presets scale to the composition FPS to reduce
                    // temporal aliasing while leaving free entry unrestricted.
                    for (name, v) in [("Still", 0.), ("Far", 0.08), ("Mid", 0.35), ("Near", 1.2),
                        ("Fast", fps * 0.30), ("Very fast", fps * 0.45)] {
                        if ui.small_button(name).clicked() { draft.set_rate(sign * v); }
                    }
                });
                ui.label(egui::RichText::new("No speed cap. Positive = left; negative = right. Very high speeds may alias at the project FPS.")
                    .small().color(p.text_muted));
                let cfg = &mut draft.settings;
                ui.horizontal(|ui| {
                    ui.label("Tiles across layer");
                    ui.add(egui::DragValue::new(&mut cfg.tiles).range(1..=world_scroll::MAX_TILES).speed(0.1));
                });
                let mut phase = cfg.phase * 100.;
                if super::compact::parameter_ruler(ui, "Starting phase", &mut phase, 0., 100., 1, "%").changed() {
                    cfg.phase = phase / 100.;
                }
                ui.checkbox(&mut cfg.pixel_snap, "Pixel-step scrolling")
                    .on_hover_text("Quantize horizontal movement to the source pixel grid. Use integer-scaled pixel art for crisp footage.");
                ui.label(egui::RichText::new("For a seamless loop, match the left and right edges of your art. The picture repeats inside the layer's existing bounds.")
                    .small().color(p.text_muted));
            });
        ui.horizontal(|ui| {
            let bw = if original.is_some() { (ui.available_width() - 6.) * 0.65 } else { ui.available_width() };
            if ui.add_sized([bw, 34.], egui::Button::new(egui::RichText::new("Apply scroll").color(p.accent).font(theme::font_bold(12.)))
                .fill(p.nav_active_bg).stroke(Stroke::new(1., p.accent_dark))).clicked() {
                let result = draft.parsed_rate().map_err(str::to_owned).and_then(|rate| {
                    draft.settings.rate = rate;
                    world_scroll::configure(s, &id, Some(draft.settings), false)
                });
                match result {
                    Ok(_) => { draft.original = Some(draft.settings); s.status = Some("World Scroll saved. Play or scrub to review.".into()); ui.ctx().request_repaint(); }
                    Err(e) => s.status = Some(e),
                }
            }
            if original.is_some() && ui.add_sized([ui.available_width(), 34.], egui::Button::new("Remove")).clicked() {
                match world_scroll::configure(s, &id, None, false) {
                    Ok(_) => { draft = Draft::new(None); s.status = Some("World Scroll removed. Original picture restored.".into()); ui.ctx().request_repaint(); }
                    Err(e) => s.status = Some(e),
                }
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(key, draft));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn world_scroll_precise_rate_field_keeps_manual_large_values() {
        let mut draft = Draft::new(None);
        for (text, expected) in [("125.75", 125.75), ("-987654321.125", -987654321.125),
            ("1e300", 1e300), (" -1.234567890123e26 ", -1.234567890123e26)] {
            draft.rate_text = text.to_owned();
            assert_eq!(draft.parsed_rate().unwrap(), expected);
        }
        for value in [f64::MAX, -f64::MAX, f64::MIN_POSITIVE] {
            draft.set_rate(value);
            assert!(draft.rate_text.len() < 64);
            assert_eq!(draft.parsed_rate().unwrap().to_bits(), value.to_bits());
        }
        for text in ["NaN", "inf", "-inf", "1e999", "-", "12oops"] {
            draft.rate_text = text.to_owned();
            assert!(draft.parsed_rate().is_err());
        }
    }
}
