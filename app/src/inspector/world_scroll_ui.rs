//! Compact editor for the native per-layer picture clock, shared by mobile
//! and desktop. Presets apply immediately; custom edits use one undoable Apply.
use super::*;
use crate::world_scroll::{self, Settings};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpeedUnit {
    Widths,
    Tiles,
}

#[derive(Clone)]
struct Draft {
    settings: Settings,
    original: Option<Settings>,
    rate_text: String,
    unit: SpeedUnit,
    preset_target: Option<(f64, f64)>,
}
impl Draft {
    fn format_rate(rate: f64) -> String {
        if rate.abs() >= 1e15 || (rate != 0. && rate.abs() < 1e-6) {
            format!("{rate:e}")
        } else {
            rate.to_string()
        }
    }

    fn display_rate(rate: f64) -> String {
        if rate.abs() >= 1e5 || (rate != 0. && rate.abs() < 0.005) {
            format!("{rate:.2e}")
        } else {
            format!("{rate:.2}")
        }
    }

    fn field_rate(&self) -> f64 {
        match self.unit {
            SpeedUnit::Widths => self.settings.rate / f64::from(self.settings.tiles.max(1)),
            SpeedUnit::Tiles => self.settings.rate,
        }
    }

    fn new(original: Option<Settings>) -> Self {
        let settings = original.unwrap_or_default();
        let mut draft = Self {
            settings,
            original,
            rate_text: String::new(),
            unit: SpeedUnit::Widths,
            preset_target: None,
        };
        draft.set_rate(settings.rate);
        draft
    }

    fn set_rate(&mut self, rate: f64) {
        self.settings.rate = rate;
        self.rate_text = Self::format_rate(self.field_rate());
    }

    fn parsed_rate(&self) -> Result<f64, &'static str> {
        // Preserve the exact saved f64, including tiny and extreme values,
        // when switching units or reapplying an unchanged field.
        if self.rate_text == Self::format_rate(self.field_rate()) {
            return Ok(self.settings.rate);
        }
        let rate = self.rate_text.trim().parse::<f64>()
            .map_err(|_| "Enter a finite speed, e.g. 4 or -8.")?;
        let rate = match self.unit {
            SpeedUnit::Widths => rate * f64::from(self.settings.tiles.max(1)),
            SpeedUnit::Tiles => rate,
        };
        if !rate.is_finite() {
            return Err("Enter a finite speed (no Infinity or NaN).");
        }
        Ok(rate)
    }

    fn set_unit(&mut self, unit: SpeedUnit) -> Result<(), &'static str> {
        let rate = self.parsed_rate()?;
        self.unit = unit;
        self.set_rate(rate);
        Ok(())
    }

    fn widths_per_sec(&self) -> Result<f64, &'static str> {
        Ok(self.parsed_rate()? / f64::from(self.settings.tiles.max(1)))
    }

    fn set_widths_per_sec(&mut self, widths: f64) -> Result<(), &'static str> {
        let rate = widths * f64::from(self.settings.tiles.max(1));
        if !rate.is_finite() {
            return Err("Speed is outside the finite numeric range.");
        }
        self.set_rate(rate);
        Ok(())
    }

    fn set_tiles(&mut self, tiles: u8, preserve_width_speed: bool) -> Result<(), &'static str> {
        let rate = self.parsed_rate()?;
        let desired = if preserve_width_speed {
            rate / f64::from(self.settings.tiles.max(1)) * f64::from(tiles)
        } else {
            rate
        };
        if !desired.is_finite() {
            return Err("This tile count would exceed the finite speed range.");
        }
        self.settings.tiles = tiles;
        self.set_rate(desired);
        Ok(())
    }

    fn visible_preset_speed(&self, fps: f64, target: f64, cycles_per_frame: f64) -> f64 {
        if fps > 0. && fps.is_finite() {
            target.abs().min(fps * cycles_per_frame / f64::from(self.settings.tiles.max(1)))
                .copysign(target)
        } else {
            target
        }
    }

    fn set_preset(&mut self, fps: f64, target: f64, cycles_per_frame: f64) {
        let visible = self.visible_preset_speed(fps, target, cycles_per_frame);
        self.set_widths_per_sec(visible).expect("finite preset");
        self.preset_target = (visible.abs() + 1e-9 < target.abs()).then_some((target, cycles_per_frame));
    }

    fn faster_preset_tiles(&self, fps: f64) -> Option<u8> {
        let (target, cycles_per_frame) = self.preset_target?;
        let repeats = (fps * cycles_per_frame / target.abs()).floor() as u8;
        (repeats > 0 && repeats < self.settings.tiles).then_some(repeats)
    }

    fn apply_preset_target(&mut self, tiles: u8) {
        if let Some((target, _)) = self.preset_target.take() {
            self.settings.tiles = tiles;
            self.set_widths_per_sec(target).expect("finite preset");
        }
    }

    fn aliases_at(&self, fps: f64) -> bool {
        fps > 0. && self.parsed_rate().is_ok_and(|rate| rate.abs() / fps >= 0.5)
    }

    fn safer_tiles(&self, fps: f64) -> u8 {
        let width_speed = self.widths_per_sec().unwrap_or(0.).abs();
        if width_speed == 0. || fps <= 0. {
            return self.settings.tiles;
        }
        // A conservative 0.45 tile/frame avoids the half-cycle Nyquist
        // boundary. Never change the repeat count without explicit action.
        let count = ((fps * 0.45 / width_speed).floor() as u8).max(1);
        count.min(self.settings.tiles)
    }
}

fn commit_draft(s: &mut EditorState, id: &str, draft: &mut Draft) {
    let result = draft.parsed_rate().map_err(str::to_owned).and_then(|rate| {
        draft.settings.rate = rate;
        world_scroll::configure(s, id, Some(draft.settings), false)
    });
    match result {
        Ok(_) => {
            draft.original = Some(draft.settings);
            draft.set_rate(draft.settings.rate);
            s.status = Some("World Scroll saved. Play or scrub to review.".into());
        }
        Err(e) => s.status = Some(e),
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
                ui.horizontal(|ui| {
                    let rate = draft.parsed_rate().unwrap_or(draft.settings.rate);
                    let speed = rate.abs();
                    if ui.selectable_label(!rate.is_sign_negative(), "← Left").clicked() { draft.set_rate(speed); draft.preset_target = None; }
                    if ui.selectable_label(rate.is_sign_negative(), "Right →").clicked() { draft.set_rate(-speed); draft.preset_target = None; }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Travel unit");
                    if ui.selectable_label(draft.unit == SpeedUnit::Widths, "Widths/s").clicked() {
                        if let Err(e) = draft.set_unit(SpeedUnit::Widths) { s.status = Some(e.into()); }
                    }
                    if ui.selectable_label(draft.unit == SpeedUnit::Tiles, "Tiles/s").clicked() {
                        if let Err(e) = draft.set_unit(SpeedUnit::Tiles) { s.status = Some(e.into()); }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Speed");
                    let width = (ui.available_width() - 65.).max(64.);
                    if ui.add_sized([width, 34.], egui::TextEdit::singleline(&mut draft.rate_text)
                        .id(key.with("precise-rate")).char_limit(64)
                        .hint_text("Signed speed")).changed() {
                        draft.preset_target = None;
                    }
                    ui.label(if draft.unit == SpeedUnit::Widths { "widths/s" } else { "tiles/s" });
                });
                if let Ok(rate) = draft.parsed_rate() {
                    let widths = rate / f64::from(draft.settings.tiles.max(1));
                    ui.label(egui::RichText::new(format!("{} layer widths/s  •  {} tile cycles/s",
                        Draft::display_rate(widths.abs()), Draft::display_rate(rate.abs())))
                        .small().color(p.text_muted));
                } else if let Err(e) = draft.parsed_rate() {
                    ui.label(egui::RichText::new(e).small().color(Color32::from_rgb(220, 96, 88)));
                }
                ui.label(egui::RichText::new("Quick speed · tap to apply").small().color(p.text_muted));
                ui.horizontal_wrapped(|ui| {
                    let sign = if draft.parsed_rate().unwrap_or(draft.settings.rate).is_sign_negative() { -1. } else { 1. };
                    // Preset travel targets are layer widths per second.
                    // They choose visible frame-to-frame cadence without
                    // changing repeat count or exceeding the alias threshold.
                    for (name, target, max_cycles_per_frame) in [
                        ("Still", 0., 0.1), ("Far", 0.25, 0.1), ("Mid", 0.65, 0.16),
                        ("Near", 1.2, 0.22), ("Fast", 2., 0.28),
                        ("Very fast", 4., 0.40), ("Turbo", 8., 0.46),
                    ] {
                        let visible = draft.visible_preset_speed(fps, target, max_cycles_per_frame);
                        if ui.small_button(name).on_hover_text(format!("{} layer widths/s at this tile count and FPS", Draft::display_rate(visible))).clicked() {
                            draft.set_preset(fps, sign * target, max_cycles_per_frame);
                            commit_draft(s, &id, &mut draft);
                            ui.ctx().request_repaint();
                        }
                    }
                });
                if let Some((target, _)) = draft.preset_target {
                    ui.label(egui::RichText::new(format!("For {} widths/s at this FPS, use wider repeats to keep the motion visible.", Draft::display_rate(target.abs())))
                        .small().color(p.text_muted));
                    if let Some(tiles) = draft.faster_preset_tiles(fps) {
                        if ui.button(format!("Reach {} widths/s with {tiles} repeats", Draft::display_rate(target.abs())))
                            .on_hover_text("Explicitly widen the repeating art and apply the requested preset speed.").clicked() {
                            draft.apply_preset_target(tiles);
                            commit_draft(s, &id, &mut draft);
                            ui.ctx().request_repaint();
                        }
                    } else {
                        ui.label(egui::RichText::new("Raise the project FPS for the full preset speed; manual values are still uncapped.").small().color(p.text_muted));
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Tiles across layer");
                    let mut tiles = draft.settings.tiles;
                    if ui.add(egui::DragValue::new(&mut tiles).range(1..=world_scroll::MAX_TILES).speed(0.1)).changed() {
                        if let Err(e) = draft.set_tiles(tiles, draft.unit == SpeedUnit::Widths) { s.status = Some(e.into()); }
                        else { draft.preset_target = None; }
                    }
                });
                ui.checkbox(&mut draft.settings.camera_extend, "Extend past camera")
                    .on_hover_text("Repeat this scenery horizontally when the active camera pans beyond the layer. Height and original scale stay fixed.");
                if draft.aliases_at(fps) {
                    ui.label(egui::RichText::new(format!("At {fps} fps, this speed crosses half a repeated tile each frame. It may look slow, still or reversed (internal image patterns can also alias)."))
                        .small().color(Color32::from_rgb(224, 149, 73)));
                    let safer = draft.safer_tiles(fps);
                    if safer < draft.settings.tiles {
                        if ui.button(format!("Reduce repeats to {safer}")).on_hover_text("Explicitly change tile size but keep the travel speed.").clicked() {
                            match draft.set_tiles(safer, true) {
                                Ok(()) => { draft.preset_target = None; commit_draft(s, &id, &mut draft); ui.ctx().request_repaint(); }
                                Err(e) => s.status = Some(e.into()),
                            }
                        }
                    } else {
                        ui.label(egui::RichText::new("Use a lower speed or higher project FPS for visible motion.")
                            .small().color(p.text_muted));
                    }
                }
                ui.label(egui::RichText::new("Widths/s = how far the picture travels across its displayed layer. No fixed speed cap; negative = right. Changing repeats while in Widths/s keeps the travel speed.")
                    .small().color(p.text_muted));
                let cfg = &mut draft.settings;
                let mut phase = cfg.phase * 100.;
                if super::compact::parameter_ruler(ui, "Starting phase", &mut phase, 0., 100., 1, "%").changed() {
                    cfg.phase = phase / 100.;
                }
                ui.checkbox(&mut cfg.pixel_snap, "Pixel-step scrolling")
                    .on_hover_text("Quantize horizontal movement to the source pixel grid. Use integer-scaled pixel art for crisp footage.");
                ui.label(egui::RichText::new("For a seamless loop, match the left and right edges of your art. Enable Extend past camera for continuous scenery in Active Camera View and exports; disable it to keep the original box.")
                    .small().color(p.text_muted));
            });
        ui.horizontal(|ui| {
            let bw = if original.is_some() { (ui.available_width() - 6.) * 0.65 } else { ui.available_width() };
            if ui.add_sized([bw, 34.], egui::Button::new(egui::RichText::new("Apply scroll").color(p.accent).font(theme::font_bold(12.)))
                .fill(p.nav_active_bg).stroke(Stroke::new(1., p.accent_dark))).clicked() {
                commit_draft(s, &id, &mut draft);
                ui.ctx().request_repaint();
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
        draft.set_unit(SpeedUnit::Tiles).unwrap();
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
    #[test]
    fn world_scroll_width_speed_is_uncapped_and_keeps_repeat_count() {
        let mut draft = Draft::new(Some(Settings {
            rate: 0.5, tiles: 5, ..Settings::default()
        }));
        assert_eq!(draft.widths_per_sec().unwrap(), 0.1);
        draft.set_widths_per_sec(4.).unwrap();
        assert_eq!(draft.settings.tiles, 5);
        assert_eq!(draft.parsed_rate().unwrap(), 20.);
        assert!(draft.aliases_at(30.));
        assert_eq!(draft.safer_tiles(30.), 3);
        draft.set_tiles(3, true).unwrap();
        assert_eq!(draft.settings.tiles, 3);
        assert_eq!(draft.widths_per_sec().unwrap(), 4.);
        assert_eq!(draft.parsed_rate().unwrap(), 12.);
        assert!(!draft.aliases_at(30.));
        draft.set_unit(SpeedUnit::Tiles).unwrap();
        assert_eq!(draft.rate_text, "12");
        draft.set_unit(SpeedUnit::Widths).unwrap();
        assert_eq!(draft.rate_text, "4");
        draft.rate_text = "-125.75".into();
        assert_eq!(draft.parsed_rate().unwrap(), -377.25);
        draft.set_tiles(6, true).unwrap();
        assert_eq!(draft.widths_per_sec().unwrap(), -125.75);
        assert_eq!(draft.settings.tiles, 6);
        assert_eq!(draft.settings.rate, -754.5);
    }

    #[test]
    fn world_scroll_quick_presets_are_visible_with_five_tiles() {
        let mut draft = Draft::new(Some(Settings {
            rate: 0.5, tiles: 5, ..Settings::default()
        }));
        let mut previous = 0.;
        for (target, ratio) in [(2., 0.28), (4., 0.40), (8., 0.46)] {
            draft.set_preset(30., target, ratio);
            let speed = draft.widths_per_sec().unwrap();
            assert!(speed > previous);
            assert_eq!(draft.settings.tiles, 5);
            assert!(!draft.aliases_at(30.));
            previous = speed;
        }
        draft.set_preset(30., 4., 0.40);
        assert_eq!(draft.parsed_rate().unwrap(), 12.);
        assert_eq!(draft.faster_preset_tiles(30.), Some(3));
        draft.apply_preset_target(3);
        assert_eq!(draft.widths_per_sec().unwrap(), 4.);
        assert_eq!(draft.settings.tiles, 3);
        assert!(!draft.aliases_at(30.));
        assert!(draft.preset_target.is_none());
    }

    #[test]
    fn world_scroll_width_unit_preserves_exact_existing_extreme_rate() {
        let mut draft = Draft::new(Some(Settings {
            rate: f64::MAX, tiles: 16, ..Settings::default()
        }));
        assert_eq!(draft.parsed_rate().unwrap().to_bits(), f64::MAX.to_bits());
        draft.set_unit(SpeedUnit::Tiles).unwrap();
        draft.set_unit(SpeedUnit::Widths).unwrap();
        assert_eq!(draft.parsed_rate().unwrap().to_bits(), f64::MAX.to_bits());
        assert_eq!(draft.safer_tiles(30.), 1);
        assert!(draft.aliases_at(30.));
    }

    #[test]
    fn world_scroll_mobile_quick_speed_button_commits_visible_travel() {
        use exomotion_shared::project::{FrameRate, Project};
        let mut state = EditorState::new(Project::new("speed", "Speed", 720, 405,
            FrameRate { numerator: 30, denominator: 1 }), None);
        let mut l = Layer::new("Ground".into(), LayerKind::Media, "media",
            Color32::WHITE, 0., 5.);
        l.source = Some("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAFElEQVR4nGNkaPj/n4GBgYGJAQoAJRkCgp9o0gYAAAAASUVORK5CYII=".into());
        l.media_display.world_scroll = Some(Settings { rate: 0.5, tiles: 5, ..Settings::default() });
        let id = l.id.clone();
        state.layers.push(l);
        state.select_layer(Some(id.clone()));
        state.tab = InspectorTab::WorldScroll;
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(360., 780.));
        let mut clock = 0.;
        let mut render = |state: &mut EditorState, events: Vec<egui::Event>| {
            clock += 0.12;
            let out = ctx.run_ui(egui::RawInput { screen_rect: Some(rect),
                time: Some(clock), events, ..Default::default() }, |ui| {
                super::super::draw(ui, state);
            });
            let labels = out.shapes.iter().filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => {
                    let bounds = Rect::from_min_size(text.pos, text.galley.size());
                    bounds.intersects(shape.clip_rect)
                        .then(|| (text.galley.text().to_owned(), bounds.intersect(shape.clip_rect).center()))
                }
                _ => None,
            }).collect::<Vec<_>>();
            out.drop_without_applying_deltas();
            labels
        };
        let mut tap = |state: &mut EditorState, label: &str| {
            let labels = render(state, vec![]);
            let pos = labels.iter().find(|(name, _)| name == label)
                .unwrap_or_else(|| panic!("Missing native button {label}: {labels:?}")).1;
            for pressed in [true, false] {
                render(state, vec![egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary,
                        pressed, modifiers: egui::Modifiers::NONE }]);
            }
            render(state, vec![]);
        };
        tap(&mut state, "Very fast");
        let settings = state.layers[0].media_display.world_scroll.unwrap();
        assert_eq!(settings.rate, 12.);
        assert_eq!(settings.tiles, 5, "Speed alone never changes the art scale");
        tap(&mut state, "Reach 4.00 widths/s with 3 repeats");
        let settings = state.layers[0].media_display.world_scroll.unwrap();
        assert_eq!(settings.rate, 12.);
        assert_eq!(settings.tiles, 3);
        assert_eq!(settings.rate / f64::from(settings.tiles), 4.);
    }

}
