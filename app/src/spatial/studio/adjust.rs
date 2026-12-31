//! Shared object controls. Only committed values reach the animation track.
use super::*;
use crate::theme;

#[derive(Default)]
pub(super) struct Adjust {
    axis: usize,
    xy: bool,
    camera_axis: usize,
    entry: Option<Entry>,
}

struct Entry {
    camera: bool,
    original: f32,
    text: String,
    replace: bool,
    part: usize,
    tool: Tool,
    axis: usize,
}

const LABELS: [&str; 3] = ["X", "Y", "Z"];

impl Tool {
    fn limits(self) -> (f32, f32, f32, f32) {
        // Minimum, maximum, tap increment and units per point of travel.
        match self {
            Tool::Rotate => (-360., 360., 1., 0.5),
            Tool::Scale => (0.01, 5., 0.01, 0.005),
            _ => (-1., 1., 0.001, 0.001),
        }
    }

    fn values(self, part: &mut Part) -> &mut Point {
        match self {
            Tool::Rotate => &mut part.angles,
            Tool::Scale => &mut part.scale,
            _ => &mut part.offset,
        }
    }
}

impl Studio {
    pub(super) fn adjusting(&self) -> bool {
        !self.seq.camera && matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale)
    }

    pub(super) fn entering(&self) -> bool {
        self.adjust.entry.is_some()
    }

    fn type_value(&mut self) {
        self.seq.playing = None;
        let axis = if self.seq.camera {
            self.adjust.camera_axis
        } else {
            self.adjust.axis
        };
        let v = if self.seq.camera {
            *self.camera_component(axis)
        } else {
            self.tool.values(&mut self.model.parts[self.active])[axis]
        };
        self.adjust.entry = Some(Entry {
            camera: self.seq.camera,
            original: v,
            text: format!("{v:.3}"),
            replace: true,
            part: self.active,
            tool: self.tool,
            axis,
        });
    }

    // Measure from the press, never integrate rounded changes from previous
    // frames. A drag back to the origin restores the exact starting value.
    fn swipe(&mut self, response: &egui::Response, axis: Option<usize>) {
        let id = response.id.with("pose-at-press");
        let (min, max, _, gain) = self.tool.limits();
        let values = self.tool.values(&mut self.model.parts[self.active]);
        if response.drag_started() {
            self.seq.playing = None;
            if let Some(origin) = response.ctx.input(|i| i.pointer.press_origin()) {
                // Keep the initial direction for diagonal finger movement.
                let delta = response.interact_pointer_pos().unwrap_or(origin) - origin;
                let vertical = delta.y.abs() > delta.x.abs();
                response
                    .ctx
                    .data_mut(|d| d.insert_temp(id, (origin, *values, vertical)));
            }
        }
        if response.dragged() || response.drag_stopped() {
            if let (Some((origin, start, vertical)), Some(pos)) = (
                response.ctx.data(|d| d.get_temp::<(Pos2, Point, bool)>(id)),
                response.interact_pointer_pos(),
            ) {
                let delta = pos - origin;
                let before = *values;
                if let Some(j) = axis {
                    let distance = if vertical { -delta.y } else { delta.x };
                    values[j] = (start[j] + distance * gain).clamp(min, max);
                } else {
                    values[0] = (start[0] + delta.x * gain).clamp(min, max);
                    values[1] = (start[1] + delta.y * gain).clamp(min, max);
                }
                if before != *values {
                    self.record(false);
                }
            }
        }
        if response.drag_stopped() {
            response
                .ctx
                .data_mut(|d| d.remove::<(Pos2, Point, bool)>(id));
        }
    }

    pub(super) fn transform_fields(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let values = *self.tool.values(&mut self.model.parts[self.active]);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let w = (ui.available_width() - 10.) / 3.;
            for (j, v) in values.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 39.), Sense::hover());
                let response = ui.interact(
                    r,
                    ui.make_persistent_id(("object-field", self.active, self.tool as u8, j)),
                    Sense::click_and_drag(),
                );
                let selected =
                    self.adjust.axis == j && !(self.tool == Tool::Move && self.adjust.xy);
                let ink = if selected { p.accent } else { p.text };
                ui.painter()
                    .rect_filled(r, 8., if selected { p.accent_soft } else { p.input_bg });
                if selected {
                    ui.painter().rect_stroke(
                        r,
                        8.,
                        Stroke::new(1., p.accent),
                        egui::StrokeKind::Inside,
                    );
                }
                ui.painter().rect_filled(
                    Rect::from_center_size(r.left_center() + Vec2::X * 6., Vec2::new(3., 14.)),
                    1.5,
                    AXES[j],
                );
                ui.painter().text(
                    r.left_center() + Vec2::X * 17.,
                    Align2::CENTER_CENTER,
                    LABELS[j],
                    theme::font_semibold(12.),
                    ink,
                );
                let text = if self.tool == Tool::Rotate {
                    format!("{:.2}°", v)
                } else {
                    format!("{:.3}", v)
                };
                ui.painter().text(
                    r.center() + Vec2::X * 10.,
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(if w < 88. { 11. } else { 13. }),
                    ink,
                );
                if response.clicked() || response.drag_started() {
                    self.adjust.axis = j;
                    self.adjust.xy = false;
                    if response.clicked() && selected {
                        self.type_value();
                    }
                }
                self.swipe(&response, Some(j));
                response.on_hover_text("Drag to adjust. Tap the active value to type.");
            }
        });
    }

    pub(super) fn adjustment_bar(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let axis = self.adjust.axis;
        let (min, max, step, _) = self.tool.limits();
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 3.;
            ui.spacing_mut().item_spacing.x = 4.;
            let h = 40.;
            let button = |ui: &mut egui::Ui, label: &str, w: f32| {
                ui.add_sized([w, h], egui::Button::new(label)).clicked()
            };
            if self.tool == Tool::Move
                && ui
                    .add_sized([40., h], egui::Button::selectable(self.adjust.xy, "XY"))
                    .clicked()
            {
                self.adjust.xy ^= true;
            }
            let xy = self.tool == Tool::Move && self.adjust.xy;
            let minus = !xy && button(ui, "−", 40.);
            let w = ui.available_width() - if xy { 0. } else { 98. };
            let (r, _) = ui.allocate_exact_size(Vec2::new(w.max(35.), h), Sense::hover());
            let response = ui.interact(
                r,
                ui.make_persistent_id(("swipe-object", self.active, self.tool as u8, axis, xy)),
                Sense::click_and_drag(),
            );
            ui.painter().rect_filled(
                r,
                8.,
                if response.dragged() {
                    p.accent_soft
                } else {
                    p.input_bg
                },
            );
            let label = if xy {
                "Swipe to move X / Y"
            } else {
                ["Swipe X", "Swipe Y", "Swipe Z"][axis]
            };
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                theme::font_semibold(12.),
                p.text,
            );
            if r.width() > 85. {
                for sign in [-1., 1.] {
                    let c = r.center() + Vec2::X * sign * (r.width() / 2. - 10.);
                    ui.painter().add(egui::Shape::line(
                        vec![
                            c - Vec2::new(sign * 4., 4.),
                            c,
                            c - Vec2::new(sign * 4., -4.),
                        ],
                        Stroke::new(1.5, p.text_muted),
                    ));
                }
            }
            self.swipe(&response, (!xy).then_some(axis));
            if xy {
                return;
            }
            let plus = button(ui, "+", 40.);
            if minus || plus {
                let v = &mut self.tool.values(&mut self.model.parts[self.active])[axis];
                let next = (*v + if plus { step } else { -step }).clamp(min, max);
                if next != *v {
                    *v = next;
                    self.record(false);
                }
            }
            if button(ui, "Type", 50.) {
                self.type_value();
            }
        });
    }

    pub(super) fn number_pad(&mut self, ctx: &egui::Context) {
        let Some(mut entry) = self.adjust.entry.take() else {
            return;
        };
        if entry.part != self.active || entry.tool != self.tool || entry.camera != self.seq.camera {
            return;
        }
        let (min, max, _, _) = entry.tool.limits();
        let mut apply = false;
        let mut cancel = false;
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    egui::Event::Paste(t) => {
                        let value = t.trim().replace(',', ".");
                        if value.len() <= 12 && value.parse::<f32>().is_ok_and(f32::is_finite) {
                            entry.text = value;
                            entry.replace = false;
                        }
                    }
                    egui::Event::Text(t) => {
                        for c in t.chars().take(16) {
                            entry.input(c);
                        }
                    }
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => match key {
                        egui::Key::Backspace => entry.input('⌫'),
                        egui::Key::Delete => entry.input('C'),
                        egui::Key::Enter => apply = true,
                        egui::Key::Escape | egui::Key::BrowserBack => cancel = true,
                        _ => {}
                    },
                    _ => {}
                }
            }
        });
        let p = theme::palette();
        let screen = ctx.content_rect();
        let modal = egui::Modal::new(egui::Id::unique("studio-number-pad")).show(ctx, |ui| {
            let w = (screen.width() - 40.).clamp(200., 300.);
            let h = ((screen.height() - 112.) / 5.).clamp(26., 47.);
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::splat(5.);
            ui.spacing_mut().interact_size.y = h;
            let title = match entry.tool {
                Tool::Rotate => "Rotate",
                Tool::Scale => "Scale",
                _ => "Move",
            };
            ui.horizontal(|ui| {
                if entry.camera {
                    ui.strong(format!("Camera · {}", CAMERA[entry.axis]));
                } else {
                    ui.strong(format!("{title} {}", LABELS[entry.axis]));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if entry.camera {
                        ui.small(if entry.axis == 3 { "Lens %" } else { "Degrees" });
                    } else {
                        ui.small(format!("{min} to {max}"));
                    }
                });
            });
            let valid = entry.value().is_some();
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 38.), Sense::hover());
            ui.painter()
                .rect_filled(r, 7., if valid { p.input_bg } else { p.accent_soft });
            ui.painter().text(
                r.right_center() - Vec2::X * 10.,
                Align2::RIGHT_CENTER,
                if entry.text.is_empty() {
                    "…"
                } else {
                    &entry.text
                },
                FontId::monospace(19.),
                if valid { p.text } else { p.danger },
            );
            for row in [
                ["7", "8", "9", "Del"],
                ["4", "5", "6", "Clear"],
                ["1", "2", "3", "±"],
            ] {
                ui.horizontal(|ui| {
                    for label in row {
                        if ui
                            .add_sized([(w - 15.) / 4., h], egui::Button::new(label))
                            .clicked()
                        {
                            entry.input(match label {
                                "Del" => '⌫',
                                "Clear" => 'C',
                                _ => label.chars().next().unwrap(),
                            });
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                for label in ["0", ".", "Cancel", "Apply"] {
                    let btn = if label == "Apply" && valid {
                        egui::Button::new(egui::RichText::new(label).strong().color(p.ink))
                            .fill(p.mint)
                    } else {
                        egui::Button::new(label)
                    };
                    if ui
                        .add_enabled(
                            label != "Apply" || valid,
                            btn.min_size(Vec2::new((w - 15.) / 4., h)),
                        )
                        .clicked()
                    {
                        match label {
                            "Cancel" => cancel = true,
                            "Apply" => apply = true,
                            _ => entry.input(label.chars().next().unwrap()),
                        }
                    }
                }
            });
        });
        if cancel || modal.should_close() {
            return;
        }
        if let Some(v) = entry.value().filter(|_| apply) {
            if entry.camera {
                self.set_camera(entry.axis, v);
                return;
            }
            let value = &mut entry.tool.values(&mut self.model.parts[entry.part])[entry.axis];
            if *value != v {
                *value = v;
                self.record(false);
            }
        } else {
            self.adjust.entry = Some(entry);
        }
    }
}

impl Entry {
    fn value(&self) -> Option<f32> {
        if self.replace {
            return Some(self.original);
        }
        let (min, max, _, _) = self.tool.limits();
        self.text
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && (self.camera || (min..=max).contains(v)))
    }
    fn input(&mut self, c: char) {
        if c == '±' {
            if self.text.starts_with('-') {
                self.text.remove(0);
            } else {
                self.text.insert(0, '-');
            }
            self.replace = false;
            return;
        }
        if !matches!(c, '0'..='9' | '.' | ',' | '-' | 'C' | '⌫') {
            return;
        }
        if self.replace && c != '⌫' {
            self.text.clear();
        }
        self.replace = false;
        match c {
            'C' => self.text.clear(),
            '⌫' => {
                self.text.pop();
            }
            '-' if self.text.is_empty() => self.text.push('-'),
            '.' | ',' if !self.text.contains('.') => self.text.push('.'),
            '0'..='9' if self.text.len() < 11 => self.text.push(c),
            _ => {}
        }
    }
}
const CAMERA: [&str; 4] = ["Tilt X", "Turn Y", "Roll Z", "Lens"];

impl Studio {
    fn camera_component(&mut self, i: usize) -> &mut f32 {
        match i {
            2 => &mut self.seq.roll,
            3 => &mut self.pose[2],
            _ => &mut self.pose[i],
        }
    }

    fn set_camera(&mut self, i: usize, v: f32) {
        if v.is_finite() && *self.camera_component(i) != v {
            *self.camera_component(i) = v;
            self.seq.camera_dirty = true;
            self.record(false);
        }
    }

    pub(super) fn camera_controls(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        ui.spacing_mut().item_spacing = Vec2::new(4., 4.);
        self.camera_tracking_controls(ui);
        ui.horizontal(|ui| {
            let w = ((ui.available_width() - 122.) / 2.).clamp(42., 74.);
            for (aim, label) in [(false, "Move"), (true, "Aim")] {
                let on = self.views.aim == aim;
                if ui
                    .add_sized(
                        [w, 34.],
                        egui::Button::new(egui::RichText::new(label).strong().color(if on {
                            p.accent
                        } else {
                            p.text_muted
                        }))
                        .fill(if on { p.accent_soft } else { p.input_bg })
                        .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    self.views.aim = aim;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_sized([116., 34.], egui::Button::new("Reset camera").frame(false))
                    .clicked()
                {
                    self.pose = [0.; 3];
                    self.seq.roll = 0.;
                    self.seq.eye = None;
                    self.seq.position = [0.; 2];
                    self.seq.camera_dirty = true;
                    self.record(false);
                }
            });
        });
        if !self.views.aim {
            let available = ui.clip_rect().bottom() - ui.cursor().top() - 5.;
            let short = available < 135. && ui.available_width() >= 268.;
            let width = ui.available_width();
            let gap = 4.;
            let h = if short {
                available.max(82.)
            } else {
                (available - 46.).clamp(90., width.clamp(120., 290.))
            };
            let (row, _) = ui.allocate_exact_size(
                Vec2::new(width, if short { h } else { h + 46. }),
                Sense::hover(),
            );
            let button = if short {
                Vec2::new(53., (h - gap) * 0.5)
            } else {
                Vec2::new((width - 3. * gap) * 0.25, 42.)
            };
            for (i, (name, d)) in [
                ("Left", -Vec2::X),
                ("Up", -Vec2::Y),
                ("Down", Vec2::Y),
                ("Right", Vec2::X),
            ]
            .into_iter()
            .enumerate()
            {
                let col = if short { i % 2 } else { i };
                let line = if short { i / 2 } else { 0 };
                let origin = row.min
                    + Vec2::new(
                        col as f32 * (button.x + gap),
                        line as f32 * (button.y + gap),
                    );
                if ui
                    .put(Rect::from_min_size(origin, button), egui::Button::new(name))
                    .clicked()
                {
                    self.move_camera(self.seq.position, d * 0.025);
                }
            }
            let pad = Rect::from_min_max(
                row.min
                    + if short {
                        Vec2::X * (button.x + gap) * 2.
                    } else {
                        Vec2::Y * 46.
                    },
                row.max,
            );
            let response = ui.interact(pad, ui.scope_id().with("camera-swipe"), Sense::drag());
            ui.painter().rect_filled(
                pad,
                8.,
                if response.dragged() {
                    p.accent_soft
                } else {
                    p.input_bg
                },
            );
            let border = pad.shrink(12.);
            let ink = if response.dragged() {
                p.accent
            } else {
                p.text_muted
            };
            ui.painter()
                .rect_stroke(pad, 8., Stroke::new(1., p.border), egui::StrokeKind::Inside);
            for corner in [
                border.left_top(),
                border.right_top(),
                border.left_bottom(),
                border.right_bottom(),
            ] {
                let delta = pad.center() - corner;
                let d = Vec2::new(delta.x.signum(), delta.y.signum()) * 14.;
                for v in [Vec2::X * d.x, Vec2::Y * d.y] {
                    ui.painter()
                        .line_segment([corner, corner + v], Stroke::new(1.6, ink));
                }
            }
            ui.painter().text(
                pad.center() - Vec2::Y * 9.,
                Align2::CENTER_CENTER,
                "Swipe to move camera",
                theme::font_semibold(13.),
                p.text,
            );
            let [x, y] = self.seq.position;
            ui.painter().text(
                pad.center() + Vec2::Y * 9.,
                Align2::CENTER_CENTER,
                format!("X {x:+.3}      Y {y:+.3}"),
                theme::font_mono(11.),
                p.text_muted,
            );
            let id = response.id.with("camera-xy");
            if response.drag_started() {
                if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                    ui.data_mut(|d| d.insert_temp(id, (origin, self.seq.position)));
                }
            }
            if response.dragged() || response.drag_stopped() {
                if let (Some(at), Some((origin, xy))) = (
                    response.interact_pointer_pos(),
                    ui.data(|d| d.get_temp::<(Pos2, [f32; 2])>(id)),
                ) {
                    self.move_camera(xy, (at - origin) * 0.0025);
                }
            }
            if response.drag_stopped() {
                ui.data_mut(|d| d.remove::<(Pos2, [f32; 2])>(id));
            }
            return;
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 12.) / 4.;
            for (i, label) in CAMERA.iter().enumerate() {
                let selected = i == self.adjust.camera_axis;
                let v = *self.camera_component(i);
                let suffix = if i == 3 { "%" } else { "°" };
                let (r, response) = ui.allocate_exact_size(Vec2::new(w, 48.), Sense::click());
                let painter = ui.painter();
                let color = if selected { p.accent } else { p.text };
                painter.rect_filled(r, 7., if selected { p.accent_soft } else { p.input_bg });
                if selected {
                    painter.rect_stroke(r, 7., Stroke::new(1., p.accent), egui::StrokeKind::Inside);
                }
                painter.text(
                    r.center() - Vec2::Y * 10.,
                    Align2::CENTER_CENTER,
                    *label,
                    theme::font_medium(12.),
                    color,
                );
                let text = format!("{v:.1}{suffix}");
                let font = theme::font_semibold((w * 1.5 / text.len() as f32).clamp(9., 14.));
                painter.with_clip_rect(r).text(
                    r.center() + Vec2::Y * 9.,
                    Align2::CENTER_CENTER,
                    text,
                    font,
                    color,
                );
                if response.clicked() {
                    self.adjust.camera_axis = i;
                    if selected {
                        self.type_value();
                    }
                }
            }
        });
        let i = self.adjust.camera_axis;
        ui.horizontal(|ui| {
            let step = if i == 3 { 1. } else { 0.5 };
            let button = |ui: &mut egui::Ui, name: &str, w: f32| {
                ui.add_sized([w, 42.], egui::Button::new(name)).clicked()
            };
            if button(ui, "−", 40.) {
                let v = *self.camera_component(i);
                self.set_camera(i, v - step);
            }
            let (r, drag) = ui.allocate_exact_size(
                Vec2::new((ui.available_width() - 103.).max(40.), 42.),
                Sense::drag(),
            );
            ui.painter().rect_filled(
                r,
                7.,
                if drag.dragged() {
                    p.accent_soft
                } else {
                    p.input_bg
                },
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                format!("Swipe {}", CAMERA[i]),
                theme::font_semibold(13.),
                p.text,
            );
            let id = drag.id.with(("camera", i));
            if drag.drag_started() {
                if let Some(start) = ui.input(|i| i.pointer.press_origin()) {
                    let v = *self.camera_component(i);
                    ui.data_mut(|d| d.insert_temp(id, (start, v)));
                }
            }
            if drag.dragged() || drag.drag_stopped() {
                if let (Some(pos), Some((start, value))) = (
                    drag.interact_pointer_pos(),
                    ui.data(|d| d.get_temp::<(Pos2, f32)>(id)),
                ) {
                    self.set_camera(i, value + (pos.x - start.x) * step * 0.5);
                }
            }
            if drag.drag_stopped() {
                ui.data_mut(|d| d.remove::<(Pos2, f32)>(id));
            }
            if button(ui, "+", 40.) {
                let v = *self.camera_component(i);
                self.set_camera(i, v + step);
            }
            if button(ui, "Type", 50.) {
                self.type_value();
            }
        });
    }
}
