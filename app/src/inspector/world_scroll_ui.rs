//! Compact editor for the native per-layer picture clock, shared by mobile
//! and desktop. Edits are a draft until Apply, then one undoable operation.
use super::*;
use crate::world_scroll::{self, Settings};

#[derive(Clone, Copy)]
struct Draft {
    settings: Settings,
    original: Option<Settings>,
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
    let key = egui::Id::unique(("world-scroll-panel", &s.project.id, &id));
    let mut draft = ui.ctx().data(|d| d.get_temp::<Draft>(key))
        .filter(|d| d.original == original)
        .unwrap_or(Draft { settings: original.unwrap_or_default(), original });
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
                let cfg = &mut draft.settings;
                ui.horizontal(|ui| {
                    let speed = cfg.rate.abs().max(0.1);
                    if ui.selectable_label(cfg.rate >= 0., "← Left").clicked() { cfg.rate = speed; }
                    if ui.selectable_label(cfg.rate < 0., "Right →").clicked() { cfg.rate = -speed; }
                });
                let sign = if cfg.rate < 0. { -1. } else { 1. };
                let mut speed = cfg.rate.abs();
                if super::compact::parameter_ruler(ui, "Speed", &mut speed, 0., world_scroll::MAX_RATE, 2, "tiles/s").changed() {
                    cfg.rate = sign * speed;
                }
                ui.horizontal_wrapped(|ui| {
                    for (name, v) in [("Still", 0.), ("Far", 0.08), ("Mid", 0.35), ("Near", 1.2)] {
                        if ui.small_button(name).clicked() { cfg.rate = sign * v; }
                    }
                });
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
                match world_scroll::configure(s, &id, Some(draft.settings), false) {
                    Ok(_) => { draft.original = Some(draft.settings); s.status = Some("World Scroll saved. Play or scrub to review.".into()); ui.ctx().request_repaint(); }
                    Err(e) => s.status = Some(e),
                }
            }
            if original.is_some() && ui.add_sized([ui.available_width(), 34.], egui::Button::new("Remove")).clicked() {
                match world_scroll::configure(s, &id, None, false) {
                    Ok(_) => { draft.original = None; draft.settings = Settings::default(); s.status = Some("World Scroll removed. Original picture restored.".into()); ui.ctx().request_repaint(); }
                    Err(e) => s.status = Some(e),
                }
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(key, draft));
}
