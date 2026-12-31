//! Short screens keep selection, tools and values in fixed rows. Only the
//! secondary actions and object list scroll, independently of the timeline.
use super::*;
use crate::{
    theme,
    widgets::{self, Icon},
};

// One phone toolbar above the selected tool. Folding it gives precisely
// the height of the closed fields back to the timeline.
const PHONE_HEADER: f32 = 52.;
const PHONE_TRANSFORM: f32 = PHONE_HEADER + 4. + 39. + 4. + 40.;
const TOOLS: [(Tool, &str); 7] = [
    (Tool::Move, "Move"),
    (Tool::Rotate, "Rotate"),
    (Tool::Scale, "Scale"),
    (Tool::Material, "Color"),
    (Tool::Light, "Light"),
    (Tool::Sky, "Sky"),
    (Tool::Text, "Text"),
];

impl Studio {
    pub(super) fn layout(&self, area: Rect) -> (Rect, Option<Rect>, Rect) {
        if !self.kit.selected.is_empty() || self.lanes.expanded || (self.compact && self.seq.graph)
        {
            let mut view = area;
            let mut tracks = area;
            if area.width() > area.height() * 1.45 && area.width() >= 570. {
                view.max.x = area.left() + area.width() * 0.42;
                tracks.min.x = view.right();
            } else {
                let height = if self.seq.graph {
                    (area.height() * 0.6)
                        .min(368.)
                        .min(area.width() * 0.83 + 48.)
                } else {
                    area.height() * 0.6
                };
                view.max.y = area.bottom() - height;
                tracks.min.y = view.bottom();
            }
            return (view, None, tracks);
        }
        let inspector_height: f32 = if self.seq.camera {
            if self.views.aim {
                161.
            } else {
                (area.height() * 0.38).clamp(200., 264.)
            }
        } else if self.tool == Tool::Sky {
            258.
        } else if matches!(self.tool, Tool::Text | Tool::Light | Tool::Material) {
            207.
        } else {
            138.
        };
        // With a short landscape screen, stack tools and tracks on the
        // right. The model gets the full height, even when editing text.
        if self.compact && area.width() >= 568. && area.height() < 495. {
            let width = if self.panel {
                (area.width() * 0.49).clamp(310., 426.)
            } else {
                298.
            };
            let mut view = area;
            view.max.x -= width;
            let mut tracks = area;
            tracks.min.x = view.right();
            let panel = self.panel.then(|| {
                let mut panel = tracks;
                let available = if self.seq.camera {
                    (area.height() - 113.).max(140.).min(area.height() * 0.6)
                } else {
                    (area.height() - 141.).max(134.).min(area.height() * 0.55)
                };
                let height = if self.phone && !self.seq.camera {
                    if self.folded {
                        PHONE_HEADER
                    } else if self.adjusting() {
                        PHONE_HEADER + 4. + 39.
                    } else {
                        inspector_height - 40.
                    }
                } else {
                    inspector_height
                };
                panel.max.y = panel.top() + height.min(available);
                tracks.min.y = panel.bottom();
                panel
            });
            return (view, panel, tracks);
        }
        if self.phone && self.panel && !self.seq.camera {
            let open = match self.tool {
                Tool::Sky => 225.,
                Tool::Light | Tool::Text => 167.,
                Tool::Material => 167.,
                _ => PHONE_TRANSFORM,
            };
            // Keep the original preview height, rounded to a whole visible
            // track. Never take room out of the touch targets on short phones.
            let h = area.height();
            let normal = (h * 0.30).clamp(154., 258.) + 182. - PHONE_TRANSFORM;
            let rows = ((normal - 82.) / 29.).round().max(1.);
            let preview = (h - PHONE_TRANSFORM - 82. - rows * 29.)
                .max(110.)
                .min(h * 0.59);
            let mut view = area;
            view.max.y = area.top() + preview;
            let mut panel = area;
            panel.min.y = view.bottom();
            let height = if self.folded { PHONE_HEADER } else { open };
            panel.max.y = panel.top()
                + height
                    .min((h - preview - 110.).max(PHONE_HEADER))
                    .min(h - preview);
            let mut tracks = area;
            tracks.min.y = panel.bottom();
            return (view, Some(panel), tracks);
        }
        let mut tracks = area;
        let h = if !self.compact {
            (area.height() * 0.29).clamp(122., 255.)
        } else if self.panel {
            (area.height() * 0.30).clamp(154., 258.)
        } else {
            (area.height() * 0.38).clamp(170., 320.)
        };
        tracks.min.y = area.bottom() - h.min(area.height() * 0.46);
        let mut view = area;
        view.max.y = tracks.top();
        let panel = self.panel.then(|| {
            let mut panel = view;
            if !self.compact {
                panel.min.x = area.right() - 300.;
                view.max.x = panel.left();
            } else {
                let height = if !self.seq.camera && self.adjusting() {
                    182.0_f32
                } else {
                    inspector_height
                };
                panel.min.y =
                    view.bottom() - height.min((view.height() - 96.).max(view.height() * 0.47));
                view.max.y = panel.top();
            }
            panel
        });
        (view, panel, tracks)
    }

    pub(super) fn zoom_at(&mut self, factor: f32, anchor: Vec2) {
        let before = self.zoom;
        self.zoom = (before * factor).clamp(0.02, 100.);
        if self.zoom == before {
            return;
        }
        self.pan = anchor + (self.pan - anchor) * (self.zoom / before);
    }

    // Fit the projected vertices of the selected part. Do this on demand,
    // without changing any transform keys or the render camera.
    #[cfg(test)]
    pub(crate) fn set_sample_folded(&mut self, folded: bool) {
        self.folded = folded;
    }

    #[cfg(test)]
    pub(crate) fn focus_sample(&mut self, name: &str) {
        self.compact = true;
        self.select(
            self.model
                .parts
                .iter()
                .position(|p| p.name == name)
                .unwrap(),
        );
        self.focus(Projection::new(self.view, 1.));
    }

    fn focus(&mut self, proj: Projection) {
        let part = &self.model.parts[self.active];
        let world = self.inspection_world();
        let mut bounds = Rect::NOTHING;
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for (i, matrix) in world.iter().enumerate() {
            if i != self.active
                && !(part.group && self.model.members_path(i).any(|j| j == self.active))
            {
                continue;
            }
            for (face, _) in &self.model.faces[self.model.parts[i].start..self.model.end(i)] {
                for &v in face {
                    let point = matrix.point(v);
                    for j in 0..3 {
                        lo[j] = lo[j].min(point[j]);
                        hi[j] = hi[j].max(point[j]);
                    }
                    let [x, y, z] = proj.rotate(point);
                    let w = 1. - z * proj.lens;
                    if w > 0.1 {
                        bounds.extend_with(Pos2::new(x, y) * (proj.zoom / w));
                    }
                }
            }
        }
        if !bounds.is_finite() {
            self.message = "Rotate the view to see this object".into();
            return;
        }
        if part.hidden {
            self.message = "Choose Show before focusing this object".into();
            return;
        }
        self.message.clear();
        let coverage = if self.model.shot.is_some() {
            0.26
        } else {
            0.54
        };
        self.zoom = (coverage / bounds.size().max_elem().max(0.001)).clamp(0.02, 100.);
        self.focus_point = Some(std::array::from_fn(|j| (lo[j] + hi[j]) * 0.5));
        self.pan = Vec2::ZERO;
        self.dirty = true;
    }

    pub(super) fn overlay(ui: &mut egui::Ui, label: &str) -> egui::Response {
        ui.add(
            egui::Button::new(egui::RichText::new(label).color(Color32::WHITE).size(12.5))
                .fill(Color32::from_black_alpha(172))
                .stroke(Stroke::new(1., Color32::from_white_alpha(38)))
                .corner_radius(9.)
                .min_size(Vec2::splat(34.)),
        )
    }
    fn dropdown(ui: &egui::Ui, response: &egui::Response, color: Color32) {
        let c = response.rect.right_center() - Vec2::X * 13.;
        ui.painter().add(egui::Shape::line(
            vec![
                c + Vec2::new(-4., -2.),
                c + Vec2::Y * 2.,
                c + Vec2::new(4., -2.),
            ],
            Stroke::new(1.6, color),
        ));
    }

    pub(super) fn mobile_overlay(&mut self, ui: &mut egui::Ui, r: Rect, proj: Projection) {
        let old = (self.view, self.ortho);
        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(8.)), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.horizontal(|ui| {
                let view = Self::overlay(
                    ui,
                    if self.ortho {
                        "Ortho      "
                    } else {
                        "Perspective      "
                    },
                );
                Self::dropdown(ui, &view, Color32::WHITE);
                egui::Popup::menu(&view).show(|ui| {
                    ui.set_min_width(170.);
                    ui.horizontal(|ui| {
                        ui.toggle_value(&mut self.grid, "Grid");
                        ui.toggle_value(&mut self.xray, "X-ray");
                    });
                    if self.kit.level.is_none() && ui.button("Use view").clicked() {
                        self.use_view();
                        ui.close();
                    }
                    if ui.button("Reset view").clicked() {
                        self.view = self.pose;
                        self.ortho = false;
                        self.zoom = 1.;
                        self.pan = Vec2::ZERO;
                        self.focus_point = None;
                        ui.close();
                    }
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(185.)
                        .show(ui, |ui| self.view_choices(ui));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let response = Self::overlay(ui, " ");
                    widgets::paint_icon(
                        ui.painter(),
                        if self.panel && !self.lanes.expanded {
                            Icon::Preview(true)
                        } else {
                            Icon::Transform
                        },
                        Rect::from_center_size(response.rect.center(), Vec2::splat(18.)),
                        Color32::WHITE,
                    );
                    if response
                        .on_hover_text(if self.panel && !self.lanes.expanded {
                            "Hide tools"
                        } else {
                            "Show tools"
                        })
                        .clicked()
                    {
                        if self.lanes.expanded {
                            self.toggle_tracks();
                            self.panel = true;
                        } else {
                            self.panel ^= true;
                        }
                    }
                    if self.kit.level.is_none() && Self::overlay(ui, "Camera").clicked() {
                        self.select_camera();
                    }
                });
            });
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    if Self::overlay(ui, "−").clicked() {
                        self.zoom_at(0.8, Vec2::ZERO);
                    }
                    if Self::overlay(ui, &format!("{:.0}%", self.zoom * 100.)).clicked() {
                        self.zoom = 1.;
                        self.pan = Vec2::ZERO;
                        self.focus_point = None;
                    }
                    if Self::overlay(ui, "+").clicked() {
                        self.zoom_at(1.25, Vec2::ZERO);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if Self::overlay(ui, "Focus").clicked() {
                            self.focus(proj);
                        }
                    });
                });
                if !self.message.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&self.message)
                                .size(12.)
                                .color(Color32::WHITE)
                                .background_color(Color32::from_black_alpha(190)),
                        )
                        .truncate(),
                    );
                }
            });
        });
        self.dirty |= old != (self.view, self.ortho);
    }

    fn picker(&mut self, ui: &mut egui::Ui, reserve: f32) {
        let p = theme::palette();
        let part = &self.model.parts[self.active];
        let width = (ui.available_width() - reserve).max(64.);
        let padding = ui.spacing().button_padding.x;
        ui.spacing_mut().button_padding.x = if self.phone { 17. } else { 23. };
        let response = ui.add_sized(
            [width, if self.phone { 40. } else { 36. }],
            egui::Button::new(
                egui::RichText::new(format!("{}   {}", self.active + 1, part.name)).strong(),
            )
            .truncate()
            .fill(p.input_bg)
            .stroke(Stroke::NONE),
        );
        ui.spacing_mut().button_padding.x = padding;
        Self::dropdown(ui, &response, p.text_muted);
        let mut pick = None;
        egui::Popup::menu(&response)
            .width(width.max(212.))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Find object")
                        .desired_width(ui.available_width()),
                );
                let filter = self.search.trim().to_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("find-scene-part")
                    .max_height(196.)
                    .show(ui, |ui| {
                        for (j, part) in self.model.parts.iter().enumerate() {
                            if part.owner != self.kit.level {
                                continue;
                            }
                            if !filter.is_empty() && !part.name.to_lowercase().contains(&filter) {
                                continue;
                            }
                            let name = format!("{}   {}", j + 1, part.name);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 34.],
                                    egui::Button::selectable(self.active == j, name).truncate(),
                                )
                                .clicked()
                            {
                                pick = Some(j);
                                ui.close();
                            }
                        }
                    });
            });
        if let Some(j) = pick {
            self.select(j);
            self.search.clear();
        }
    }

    fn more(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let response = if self.phone {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(40.), Sense::click());
            widgets::paint_icon(
                ui.painter(),
                Icon::More,
                Rect::from_center_size(rect.center(), Vec2::splat(21.)),
                p.text,
            );
            response.on_hover_text("More object settings")
        } else {
            ui.add_sized([44., 36.], egui::Button::new("More").frame(false))
        };
        egui::Popup::menu(&response)
            .width(240.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().interact_size.y = 34.;
                ui.strong("Object settings");
                if self.phone {
                    let part = &mut self.model.parts[self.active];
                    if ui
                        .button(if part.hidden {
                            "Show object"
                        } else {
                            "Hide object"
                        })
                        .clicked()
                    {
                        part.hidden ^= true;
                        self.dirty = true;
                        ui.close();
                    }
                }
                if ui.button("Reset transform").clicked() {
                    let obj = &mut self.model.parts[self.active];
                    obj.offset = [0.; 3];
                    obj.angles = [0.; 3];
                    obj.scale = [1.; 3];
                    self.record(false);
                    ui.close();
                }
                self.parent_picker(ui);
                ui.label("Rotation pivot");
                self.dirty |= Self::axis_fields(
                    ui,
                    &mut self.model.parts[self.active].pivot,
                    -2.0..=2.,
                    0.002,
                );
                ui.separator();
                ui.small(format!(
                    "{} objects · {} triangles",
                    self.model.parts.len(),
                    self.model.faces.len()
                ));
                if ui
                    .add_enabled(
                        self.model.parts.iter().all(|part| part.keys.is_empty()),
                        egui::Button::new("Fit scene"),
                    )
                    .clicked()
                {
                    self.fit_objects();
                    ui.close();
                }
            });
    }

    pub(super) fn axis_fields(
        ui: &mut egui::Ui,
        values: &mut Point,
        range: std::ops::RangeInclusive<f32>,
        step: f64,
    ) -> bool {
        let p = theme::palette();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let w = (ui.available_width() - 10.) / 3.;
            for (j, value) in values.iter_mut().enumerate() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 37.), Sense::hover());
                ui.painter().rect_filled(r, 8., p.input_bg);
                ui.painter().rect_filled(
                    Rect::from_min_size(r.left_center() + Vec2::new(5., -7.), Vec2::new(3., 14.)),
                    1.5,
                    AXES[j],
                );
                ui.painter().text(
                    r.left_center() + Vec2::X * 17.,
                    Align2::CENTER_CENTER,
                    ["X", "Y", "Z"][j],
                    theme::font_semibold(12.),
                    p.text,
                );
                let field = Rect::from_min_max(r.min + Vec2::X * 24., r.max);
                let response = ui.put(
                    field,
                    egui::DragValue::new(value)
                        .range(range.clone())
                        .speed(step)
                        .max_decimals(3),
                );
                changed |= response.changed();
            }
        });
        changed
    }

    fn phone_toolbar(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let has_text = self.model.parts[self.active].text.is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            // Tool, settings and fold buttons plus three gaps.
            self.picker(ui, 86. + 40. + 40. + 12.);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(86., 40.), Sense::click());
            let name = TOOLS.iter().find(|(t, _)| *t == self.tool).unwrap().1;
            ui.painter().rect_filled(rect, 7., p.accent_soft);
            ui.painter().text(
                rect.center() - Vec2::X * 7.,
                Align2::CENTER_CENTER,
                name,
                theme::font_semibold(13.),
                p.accent,
            );
            Self::dropdown(ui, &response, p.accent);
            egui::Popup::menu(&response).width(180.).show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.);
                for pair in TOOLS.chunks(2) {
                    ui.horizontal(|ui| {
                        for &(tool, label) in pair {
                            if tool == Tool::Text && !has_text {
                                continue;
                            }
                            if ui
                                .add_sized(
                                    [86., 42.],
                                    egui::Button::selectable(self.tool == tool, label),
                                )
                                .clicked()
                            {
                                self.tool = tool;
                                self.track_reveal |= self.folded;
                                self.folded = false;
                                ui.close();
                            }
                        }
                    });
                }
            });
            self.more(ui);
            let (rect, fold) = ui.allocate_exact_size(Vec2::splat(40.), Sense::click());
            let c = rect.center();
            let d = if self.folded { -1. } else { 1. };
            ui.painter().rect_filled(rect, 7., p.input_bg);
            ui.painter().add(egui::Shape::line(
                vec![
                    c + Vec2::new(-6., d * 3.),
                    c - Vec2::Y * d * 3.,
                    c + Vec2::new(6., d * 3.),
                ],
                Stroke::new(1.8, p.text),
            ));
            if fold
                .on_hover_text(if self.folded {
                    "Show controls"
                } else {
                    "Fold controls"
                })
                .clicked()
            {
                self.folded ^= true;
                self.track_reveal |= !self.folded;
            }
        });
    }

    pub(super) fn mobile_panel(&mut self, ui: &mut egui::Ui, inline_strip: bool) {
        let p = theme::palette();
        ui.spacing_mut().item_spacing = Vec2::new(5., 4.);
        ui.spacing_mut().interact_size.y = 34.;
        if self.seq.camera {
            egui::ScrollArea::vertical()
                .id_salt("mobile-camera")
                .show(ui, |ui| self.camera_controls(ui));
            return;
        }
        if self.phone {
            self.phone_toolbar(ui);
            if self.folded {
                return;
            }
        } else {
            ui.horizontal(|ui| {
                self.picker(ui, 115.);
                let part = &mut self.model.parts[self.active];
                if ui
                    .add_sized(
                        [54., 36.],
                        egui::Button::new(if part.hidden { "Show" } else { "Hide" }).frame(false),
                    )
                    .clicked()
                {
                    part.hidden ^= true;
                    self.dirty = true;
                }
                self.more(ui);
            });
            let text = self.model.parts[self.active].text.is_some();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                ui.spacing_mut().button_padding.x = 2.;
                let w = ui.available_width() / if text { 7. } else { 6. };
                for (tool, name) in TOOLS {
                    if tool == Tool::Text && !text {
                        continue;
                    }
                    let active = self.tool == tool;
                    let label = egui::RichText::new(name)
                        .size(if w < 49. { 11. } else { 12.5 })
                        .color(if active { p.accent } else { p.text_muted })
                        .strong();
                    let button = ui.add_sized([w, 34.], egui::Button::new(label).frame(false));
                    if active {
                        ui.painter().rect_filled(
                            Rect::from_center_size(
                                button.rect.center_bottom() - Vec2::Y * 2.,
                                Vec2::new(w * 0.64, 2.5),
                            ),
                            1.,
                            p.accent,
                        );
                    }
                    if button.clicked() {
                        self.tool = tool;
                    }
                }
            });
        }
        ui.spacing_mut().slider_width = (ui.available_width() - 148.).max(60.);
        if ui.available_height() >= if inline_strip { 83. } else { 39. }
            && matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale)
        {
            self.properties(ui, inline_strip);
        } else {
            egui::ScrollArea::vertical()
                .id_salt(("mobile-props", self.tool as u8))
                .show(ui, |ui| self.properties(ui, inline_strip));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_sky_phone_toolbar_and_picker_are_real_actions() {
        let mut st = Studio::new("Sky picker".into(), Model::cube());
        st.compact = true;
        st.phone = true;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let size = Vec2::new(390., 740.);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let run = |s: &mut Studio, events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    s.begin_input(&ctx);
                    s.phone_toolbar(ui);
                    if !s.folded {
                        s.properties(ui, true);
                    }
                    s.end_input(&ctx);
                },
            )
        };
        fn label(out: &egui::FullOutput, text: &str) -> Pos2 {
            out.shapes
                .iter()
                .find_map(|shape| {
                    if let egui::Shape::Text(t) = &shape.shape {
                        if t.galley.text() == text {
                            return Some(Rect::from_min_size(t.pos, t.galley.size()).center());
                        }
                    }
                    None
                })
                .unwrap_or_else(|| panic!("Missing UI text {text}"))
        }
        let tap = |s: &mut Studio, point: Pos2| {
            run(
                s,
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            )
            .drop_without_applying_deltas();
            run(
                s,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            )
            .drop_without_applying_deltas();
        };
        let screen = run(&mut st, vec![]);
        let tool = label(&screen, "Move");
        screen.drop_without_applying_deltas();
        tap(&mut st, tool);
        let screen = run(&mut st, vec![]);
        let sky = label(&screen, "Sky");
        screen.drop_without_applying_deltas();
        tap(&mut st, sky);
        assert!(st.tool == Tool::Sky);
        let screen = run(&mut st, vec![]);
        let preset = label(&screen, "Cloud banks");
        screen.drop_without_applying_deltas();
        tap(&mut st, preset);
        assert_eq!(st.model.sky.as_ref().unwrap().preset, "essential-cloud");
        st.restore(false);
        assert!(
            st.model.sky.is_none(),
            "Sky edits participate in native undo"
        );
    }

    #[test]
    #[ignore = "Set EXO_SKY_3D_PROOF_DIR to capture actual native Studio UI"]
    fn scene_sky_studio_mobile_desktop_capture() {
        use std::{collections::HashMap, sync::Arc};
        let folder = std::path::PathBuf::from(std::env::var_os("EXO_SKY_3D_PROOF_DIR").unwrap());
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            if size.x < 500. {
                ctx.set_os(egui::os::OperatingSystem::Android);
            }
            crate::theme::apply(&ctx);
            let mut state = crate::export::effect_checks::fixture(400, 260, None);
            state.layers.clear();
            state.project.tracks.clear();
            let mut model = bridge::build(&serde_json::json!({"preset":"park"})).unwrap();
            model.sky = Some(crate::spatial::environment::Environment {
                preset: "supreme-cumulus".to_owned(),
                rotation: 0.,
                ambient: 0.24,
            });
            crate::spatial::insert(&mut state, "Sky environment", model);
            crate::spatial::edit(&mut state);
            let st = state.studio.as_mut().unwrap();
            st.tool = Tool::Sky;
            st.folded = false;
            st.view = [-8., -10., 55.];
            let mut controls = FlyControls::default();
            let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
            for i in 0..4 {
                let frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        time: Some(i as f64 * 0.1),
                        ..Default::default()
                    },
                    |ui| workspace(ui, &mut state, &mut controls),
                );
                for (&id, deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im) = &delta.image;
                        if let Some([x, y]) = delta.pos {
                            if let Some(dst) = textures.get_mut(&id) {
                                let dst = Arc::make_mut(dst);
                                for j in 0..im.height() {
                                    for k in 0..im.width() {
                                        dst[(x + k, y + j)] = im[(k, j)];
                                    }
                                }
                            }
                        } else {
                            textures.insert(id, im.clone());
                        }
                    }
                }
                if i == 3 {
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                    exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    image::DynamicImage::ImageRgba8(pixels)
                        .to_rgb8()
                        .save(folder.join(format!("3D-sky-studio-{}.jpg", size.x as u32)))
                        .unwrap();
                }
                frame.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    fn compact_layout_preserves_the_view_tools_and_tracks() {
        let mut st = Studio::new("Object".into(), Model::cube());
        st.compact = true;
        for size in [
            Vec2::new(320., 568.),
            Vec2::new(360., 740.),
            Vec2::new(518., 790.),
            Vec2::new(740., 360.),
        ] {
            let bounds = Rect::from_min_max(Pos2::new(0., 44.), size.to_pos2());
            let (view, panel, tracks) = st.layout(bounds);
            let panel = panel.unwrap();
            assert!(panel.height() >= 137. && panel.width() >= 295.);
            assert!(view.height() > 175. && view.width() > 270.);
            assert!(view.intersect(panel).area() <= 0.);
            assert_eq!(tracks.bottom(), bounds.bottom());
            assert!(tracks.intersect(view).area() <= 0. && tracks.top() >= panel.bottom());
            if size.x > size.y {
                assert!(tracks.height() >= 170. && view.height() >= 310.);
            }
            st.panel = false;
            let (expanded, _, _) = st.layout(bounds);
            assert!(expanded.area() > view.area());
            st.panel = true;
        }
    }

    #[test]
    fn focus_renders_small_offset_parts_without_mutating_the_scene() {
        let mut st = Studio::new("Part".into(), Model::cube());
        st.compact = true;
        st.view = [0.; 3];
        st.model.parts[0].scale = [0.04; 3];
        st.model.parts[0].offset = [0.28, -0.21, 0.];
        let original = st.model.parts.clone();
        let pose = st.pose;
        let ctx = egui::Context::default();
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(320.));
        let draw = |s: &mut Studio| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(r),
                    ..Default::default()
                },
                |ui| s.viewport(ui, r),
            )
            .drop_without_applying_deltas();
        };
        draw(&mut st);
        assert_eq!(st.ids[160 * 320 + 160], u16::MAX);
        st.focus(Projection::new(st.view, 1.));
        assert!(st.zoom > 20.);
        draw(&mut st);
        assert_eq!(st.ids.len(), 320 * 320);
        assert_eq!(st.ids[160 * 320 + 160], 0);
        assert!(st.ids.iter().filter(|&&v| v == 0).count() > 20000);
        st.zoom_at(0.8, Vec2::ZERO);
        draw(&mut st);
        assert_eq!(st.ids[160 * 320 + 160], 0);
        st.view = [-18., 38., 20.];
        st.dirty = true;
        draw(&mut st);
        assert_eq!(st.ids[160 * 320 + 160], 0, "orbit must preserve focus");
        st.select_camera();
        draw(&mut st);
        assert_eq!(
            st.ids[160 * 320 + 160],
            u16::MAX,
            "camera must keep its own framing"
        );
        assert!(st.ids.contains(&0));
        assert_eq!(st.model.parts, original);
        assert_eq!(pose, st.pose);
    }
}
