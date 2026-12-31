//! Shared preview controls for the portrait and landscape transports.
use crate::{
    state::{EditorState, InspectorTab, Layer, LayerKind},
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Shape, Stroke, Vec2};

pub fn camera_icon(active: bool) -> Icon {
    if active {
        Icon::CameraFilled
    } else {
        Icon::CameraOff
    }
}

pub fn button(ui: &mut egui::Ui, state: &mut EditorState, rect: Rect) {
    let p = theme::palette();
    let response = ui.interact(rect, ui.make_persistent_id("preview-tools"), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 5., p.surface_hover);
    }
    widgets::paint_icon(
        ui.painter(),
        Icon::Preview(state.stage_tools),
        Rect::from_center_size(rect.center(), Vec2::splat(21.)),
        p.text,
    );
    if response.on_hover_text("Preview tools").clicked() {
        state.stage_tools = !state.stage_tools;
        ui.ctx().request_repaint();
    }
    if !state
        .selected()
        .is_some_and(|l| l.kind == LayerKind::Camera)
    {
        state.camera_hint_until = None;
        return;
    }
    if state.stage_tools || state.camera_view {
        state.camera_hint_until = Some(0.);
        return;
    }
    if !state.inspector_open
        || state.is_multi()
        || state.playing
        || !matches!(state.tab, InspectorTab::Camera | InspectorTab::LayerActions)
    {
        return;
    }
    let now = ui.input(|i| i.time);
    let remaining = *state.camera_hint_until.get_or_insert(now + 7.) - now;
    if remaining > 0. {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        camera_hint(ui, rect);
    }
}

fn camera_hint(ui: &egui::Ui, button: Rect) {
    let p = theme::palette();
    let paint = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        ui.make_persistent_id("camera-hint"),
    ));
    let right = button.right() - 2.;
    let width = (right - ui.max_rect().left() - 5.).min(220.);
    if width < 146. {
        return;
    }
    let text = paint.layout(
        "To see from the camera's point of view, open this panel and turn on Active Camera View."
            .into(),
        theme::font_regular(12.),
        p.text,
        width - 32.,
    );
    let tip = button.center_top();
    let height = text.size().y + 64.;
    let card = Rect::from_min_size(
        Pos2::new(right - width, tip.y - height - 9.),
        Vec2::new(width, height),
    );
    if card.top() < ui.ctx().content_rect().top() {
        return;
    }
    paint.rect_filled(card.translate(Vec2::Y * 2.), 6., p.shadow_color);
    paint.rect_filled(card, 6., p.card);
    paint.add(Shape::convex_polygon(
        vec![tip, tip + Vec2::new(-6., -10.), tip + Vec2::new(6., -10.)],
        p.card,
        Stroke::NONE,
    ));
    for (i, (icon, size, color)) in [
        (Icon::Preview(false), 21., p.text),
        (Icon::Play, 17., p.text_muted),
        (Icon::CameraOff, 28., p.text),
        (Icon::Play, 17., p.text_muted),
        (Icon::CameraFilled, 28., p.accent),
    ]
    .into_iter()
    .enumerate()
    {
        let center = card.center_top() + Vec2::new((i as f32 - 2.) * (width / 7.), 28.);
        widgets::paint_icon(
            &paint,
            icon,
            Rect::from_center_size(center, Vec2::splat(size)),
            color,
        );
    }
    paint.galley(card.min + Vec2::new(16., 52.), text, p.text);
}

fn label_button(ui: &egui::Ui, rect: Rect, id: &str, label: &str, active: bool) -> egui::Response {
    let r = ui.interact(rect, ui.make_persistent_id(id), Sense::click());
    let p = theme::palette();
    if active || r.hovered() {
        ui.painter().rect_filled(
            rect.shrink(1.),
            6.,
            if active {
                p.accent_soft
            } else {
                p.surface_hover
            },
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::font_semibold(if label.starts_with("Null") { 10. } else { 12. }),
        if active { p.accent } else { p.text },
    );
    r
}

impl EditorState {
    // A selected child previews its nearest Null. Never guess between
    // multiple independent rigs, or change the selection to start playback.
    pub(crate) fn preview_controller(&self) -> Option<&Layer> {
        let layers = self.active_layers();
        if let Some(mut layer) = self.selected() {
            for _ in 0..layers.len() {
                if layer.kind == LayerKind::Null {
                    return Some(layer);
                }
                let parent = layer.binding.as_ref()?.parent_id.as_ref()?;
                layer = layers.iter().find(|l| l.id == *parent)?;
            }
            return None;
        }
        let mut nulls = layers.iter().filter(|l| l.kind == LayerKind::Null);
        let first = nulls.next()?;
        nulls.next().is_none().then_some(first)
    }

    // Follow real parent links, including chains through a second Null or
    // an ordinary layer. A malformed imported cycle must never hang preview.
    pub(crate) fn follows_null(&self, layer: &Layer, id: &str) -> bool {
        let layers = self.active_layers();
        let mut node = layer;
        for _ in 0..layers.len() {
            let Some(parent) = node.binding.as_ref().and_then(|b| b.parent_id.as_deref()) else {
                break;
            };
            if parent == id {
                return true;
            }
            let Some(next) = layers.iter().find(|l| l.id == parent) else {
                break;
            };
            node = next;
        }
        false
    }

    fn null_art<'a>(&'a self, controller: &'a Layer) -> impl Iterator<Item = &'a Layer> {
        self.active_layers().iter().filter(move |l| {
            l.kind != LayerKind::Null
                && !crate::audio::is_audio(l)
                && self.follows_null(l, &controller.id)
        })
    }

    pub(crate) fn null_range(&self) -> Option<std::ops::Range<i64>> {
        if !self.null_preview {
            return None;
        }
        let controller = self.preview_controller()?;
        let mut first = self.last_frame() + 1;
        let mut end = 0;
        for layer in self.null_art(controller).filter(|l| l.visible) {
            let start = self.frame(controller.start_sec.max(layer.start_sec));
            let stop = self
                .frame(controller.end_sec.min(layer.end_sec))
                .min(self.last_frame() + 1);
            if start < stop {
                first = first.min(start);
                end = end.max(stop);
            }
        }
        // A full-length controller can animate just a single transition.
        // Include the final key, even when it falls on a frame boundary.
        let mut keys = controller
            .transform_keyframes
            .iter()
            .map(|k| self.frame(k.time_sec));
        if let Some(start) = keys.next() {
            let (a, b) = keys.fold((start, start), |(a, b), k| (a.min(k), b.max(k)));
            if a < b && b >= first && a < end {
                first = first.max(a);
                end = end.min(b.saturating_add(1));
            }
        }
        (first < end).then_some(first..end)
    }

    pub(crate) fn focus_null(&mut self) {
        self.playing = false;
        self.timeline_offset_sec = 0.;
        if let Some(range) = self.null_range() {
            let frame = self.frame(self.playhead_sec);
            if !range.contains(&frame) {
                self.seek_frame(range.start);
            }
        }
    }

    pub(crate) fn exit_null_preview(&mut self) {
        if self.null_preview {
            self.null_preview = false;
            self.null_solo = false;
            self.playing = false;
            self.timeline_offset_sec = 0.;
        }
    }

    fn replay_null(&mut self) {
        self.playing = false;
        if let Some(range) = self.null_range() {
            self.seek(range.start as f32 / self.fps());
            self.playing = true;
        }
    }
}

/// Keep comparison controls outside the composition. A held comparison is
/// transient, so pointer cancellation immediately restores the normal frame.
pub(crate) fn null_bar(ui: &egui::Ui, state: &mut EditorState, rect: Rect) -> bool {
    let p = theme::palette();
    ui.painter().rect_filled(rect, 0., p.panel);
    let controller = state.preview_controller();
    let missing = controller.is_none();
    let count = controller.map_or(0, |l| state.null_art(l).count());
    let mut before = false;
    let mut replay = false;
    let mut toggle_solo = false;
    let mut label = rect.shrink2(Vec2::new(6., 0.));
    let playable = count > 0 && state.null_range().is_some();
    let has_art =
        controller.is_some_and(|n| state.null_art(n).any(|l| l.kind != LayerKind::Camera));
    if !has_art {
        state.null_solo = false;
    }
    if playable {
        let cell = |i: f32| {
            Rect::from_center_size(
                rect.right_center() - Vec2::X * (31. + i * 60.),
                Vec2::new(58., rect.height() - 2.),
            )
        };
        replay = label_button(ui, cell(0.), "null-replay", "Replay", false).clicked();
        let response = label_button(ui, cell(1.), "null-before", "Before", false)
            .on_hover_text("Hold to compare without this Null's motion");
        before = response.is_pointer_button_down_on() && ui.input(|i| i.focused);
        if has_art {
            toggle_solo = label_button(ui, cell(2.), "null-solo", "Solo", state.null_solo)
                .on_hover_text("Isolate linked layers. Turn off to see the full composition.")
                .clicked();
        }
        label.max.x = cell(if has_art { 2. } else { 1. }).left() - 3.;
    }
    let text = if missing {
        "Select a Null or a linked layer".to_owned()
    } else if count == 0 {
        "No links · Use Link layers".to_owned()
    } else if !playable {
        "No visible layers in this range".to_owned()
    } else if before {
        "Before Null".to_owned()
    } else {
        format!("{count} linked")
    };
    ui.painter().with_clip_rect(label).text(
        label.left_center(),
        Align2::LEFT_CENTER,
        text,
        theme::font_semibold(11.),
        p.text,
    );
    if toggle_solo {
        state.null_solo = !state.null_solo;
    }
    if replay {
        state.replay_null();
    } else if before {
        state.playing = false;
        state.timeline_offset_sec = 0.;
    }
    before
}

pub(crate) fn null_frame(state: &EditorState, before: bool) -> crate::rig::Frame {
    if before {
        if let Some(controller) = state.preview_controller() {
            return crate::rig::Frame::before_null(state, &controller.id);
        }
    }
    crate::rig::Frame::preview(state)
}

pub fn view_modes(ui: &mut egui::Ui, state: &mut EditorState, null: Rect, badge: Rect) {
    if label_button(ui, null, "null-preview", "Null ▶", state.null_preview)
        .on_hover_text(if state.null_preview {
            "Exit Null preview"
        } else {
            "Preview the result of this Null in the composition"
        })
        .clicked()
    {
        if state.null_preview {
            state.exit_null_preview();
        } else {
            state.null_preview = true;
            state.viewport_drag = None;
            state.pinch = None;
            state.focus_null();
        }
        ui.ctx().request_repaint();
    }
    use crate::playback::Quality;
    let mode = ui
        .ctx()
        .data(|d| d.get_temp::<Quality>(egui::Id::unique("preview-mode")))
        .unwrap_or_default();
    let r =
        label_button(ui, badge, "quality", mode.name(), false).on_hover_text("Preview resolution");
    egui::Popup::menu(&r).show(|ui| {
        ui.label("Preview resolution");
        for q in [
            Quality::Auto,
            Quality::Full,
            Quality::Half,
            Quality::Quarter,
        ] {
            let [w, h] = if q == Quality::Auto {
                crate::playback::resolution(ui.ctx()).unwrap_or_default()
            } else {
                q.dimensions([state.project.width, state.project.height], 0)
            };
            let label = if q == Quality::Auto && mode != q {
                "Auto · Adaptive".into()
            } else {
                format!("{}  ·  {w} × {h}", q.name())
            };
            if ui
                .add_sized([158., 34.], egui::Button::selectable(mode == q, label))
                .clicked()
            {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::unique("requested-mode"), q));
                ui.close();
            }
        }
    });
}

pub fn rail(ui: &mut egui::Ui, state: &mut EditorState, side: Rect) {
    let p = theme::palette();
    ui.painter().rect_filled(side, 0., p.surface_hover);
    ui.interact(
        side,
        ui.make_persistent_id("preview-background"),
        Sense::click(),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("preview-rail")
            .max_rect(side),
        |ui| {
            ui.set_clip_rect(side.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let h = side.height().max(270.);
                    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(side.width(), h));
                    ui.set_min_size(rect.size());
                    let step = ((h - 8.) / 9.).min(33.);
                    let zoom = Rect::from_min_max(
                        rect.left_bottom() + Vec2::new(4., -3. * step - 4.),
                        rect.right_bottom() - Vec2::splat(4.),
                    );
                    let stride = ((zoom.top() - rect.top() - 4.) / 6.).min(52.);
                    let tool = |i: usize, icon: Icon, active: bool, label: &str| {
                        let center = rect.center_top() + Vec2::Y * ((i as f32 + 0.5) * stride);
                        let cell = Rect::from_center_size(center, Vec2::new(side.width(), stride));
                        let res = ui.interact(cell, ui.make_persistent_id(label), Sense::click());
                        if res.hovered() {
                            ui.painter().rect_filled(cell.shrink(2.), 5., p.card);
                        }
                        widgets::paint_icon(
                            ui.painter(),
                            icon,
                            Rect::from_center_size(center, Vec2::splat([26., 20., 26., 28.][i])),
                            if active { p.accent } else { p.text },
                        );
                        res.on_hover_text(label).clicked()
                    };
                    if tool(0, Icon::Mask, false, "Fit composition") {
                        crate::viewport::reset_canvas(state);
                    }
                    if tool(1, Icon::Grid, state.show_grid, "Grid") {
                        state.show_grid = !state.show_grid;
                    }
                    if tool(2, Icon::Layers, state.is_multi(), "Multi-select") {
                        if state.is_multi() {
                            state.multi_select_mode = false;
                            state.select_layer(state.selected_layer.clone());
                        } else {
                            state.multi_select_mode = true;
                            state.inspector_open = false;
                        }
                        state.ms_align_open = false;
                    }
                    if tool(
                        3,
                        camera_icon(state.camera_view && !state.null_preview),
                        state.camera_view && !state.null_preview,
                        "Active Camera View",
                    ) {
                        state.camera_view = state.null_preview || !state.camera_view;
                        state.exit_null_preview();
                    }
                    let cell = |index: f32| {
                        Rect::from_center_size(
                            rect.center_top() + Vec2::Y * ((index + 0.5) * stride),
                            Vec2::new(side.width(), stride),
                        )
                    };
                    view_modes(ui, state, cell(4.), cell(5.));
                    ui.painter().rect_filled(zoom, 4., p.panel);
                    for (i, (label, title)) in [
                        ("+".to_owned(), "Zoom in"),
                        (format!("{}%", state.zoom_pct), "Reset zoom"),
                        ("−".to_owned(), "Zoom out"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let center = zoom.center_top() + Vec2::Y * ((i as f32 + 0.5) * step);
                        let cell = Rect::from_center_size(center, Vec2::new(side.width(), step));
                        let res = ui.interact(cell, ui.make_persistent_id(title), Sense::click());
                        ui.painter().text(
                            center,
                            Align2::CENTER_CENTER,
                            label,
                            theme::font_regular(if i == 1 { 10. } else { 17. }),
                            if res.hovered() { p.accent } else { p.text },
                        );
                        if res.on_hover_text(title).clicked() && !state.canvas_locked {
                            state.zoom_pct = match i {
                                0 => (state.zoom_pct + 10).min(800),
                                1 => 100,
                                _ => state.zoom_pct.saturating_sub(10).max(40),
                            };
                            if state.zoom_pct <= 100 {
                                state.canvas_pan = [0., 0.];
                            }
                        }
                    }
                });
        },
    );
}
