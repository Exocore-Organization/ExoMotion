//! Non-destructive draft. One frame clock drives the camera and every part.
//! Only Done transfers the keys and marker edits to the editor.
use super::super::motion::{sample, Key, Pose};
use super::*;
use crate::{
    animation::{Channel, Curve},
    state::{BorderShadowEasing, TransformKeyframe},
};

pub(super) struct Sequence {
    pub fps: f32,
    pub origin: f32,
    pub first: i64,
    pub last: i64,
    pub base_last: i64,
    pub frame: i64,
    pub playing: Option<(f64, i64)>,
    pub camera: bool,
    pub camera_view: bool,
    pub camera_keys: Vec<Key>,
    pub camera_dirty: bool,
    pub roll: f32,
    pub eye: Option<Point>,
    pub position: [f32; 2],
    pub marks: Vec<f32>,
    pub graph: bool,
    pub view_start: i64,
    pub zoom: f32,
}
impl Default for Sequence {
    fn default() -> Self {
        Self {
            fps: 30.,
            origin: 0.,
            first: 0,
            last: 89,
            base_last: 89,
            frame: 0,
            playing: None,
            camera: false,
            camera_view: false,
            camera_keys: Vec::new(),
            camera_dirty: false,
            roll: 0.,
            eye: None,
            position: [0.; 2],
            marks: Vec::new(),
            graph: false,
            view_start: 0,
            zoom: 1.,
        }
    }
}
impl Sequence {
    fn jump(&self, forward: bool) -> i64 {
        let frame = |t: f32| (f64::from(t.max(0.)) * f64::from(self.fps)).round() as i64;
        let start = self.marks.partition_point(|&t| frame(t) < self.first);
        let end = self.marks.partition_point(|&t| frame(t) <= self.last);
        let marks = &self.marks[start..end];
        if marks.is_empty() {
            return (self.frame + if forward { 1 } else { -1 }).clamp(self.first, self.last);
        }
        if forward {
            let i = marks.partition_point(|&t| frame(t) <= self.frame);
            marks.get(i).map_or(self.last, |&t| frame(t))
        } else {
            let i = marks.partition_point(|&t| frame(t) < self.frame);
            marks[..i].last().map_or(self.first, |&t| frame(t))
        }
    }

    pub fn time(&self) -> f32 {
        self.frame as f32 / self.fps - self.origin
    }
    pub fn at(&self, t: f32) -> i64 {
        ((t + self.origin) * self.fps).round() as i64
    }
    pub fn write_camera(&self, l: &mut Layer, orbit: Point) {
        if !self.camera_dirty {
            return;
        }
        if let Some(model) = &mut l.model {
            let track = &mut Arc::make_mut(model).camera_move;
            track.clear();
            if self.camera_keys.is_empty() {
                if self.eye.is_some() || self.position != [0.; 2] {
                    track.push(Key {
                        time: 0.,
                        pose: Pose {
                            eye: self.eye,
                            offset: [self.position[0], self.position[1], 0.],
                            angles: [0.; 3],
                            scale: [1.; 3],
                        },
                        curve: Curve::Preset(BorderShadowEasing::Linear),
                    });
                }
            } else if self
                .camera_keys
                .iter()
                .any(|k| k.pose.eye.is_some() || k.pose.offset[..2] != [0.; 2])
            {
                track.extend_from_slice(&self.camera_keys);
            }
        }
        l.orbit = orbit;
        l.rotation = self.roll;
        l.transform_keyframes
            .retain(|k| k.channel != Channel::Rotation);
        for k in &self.camera_keys {
            l.transform_keyframes.push(TransformKeyframe {
                channel: Channel::Rotation,
                curve: Some(k.curve),
                time_sec: k.time + self.origin,
                orbit: k.pose.angles,
                rotation: k.pose.offset[2],
                shape: l.shape.clone(),
                position: l.position,
                z: l.z,
                scale: l.scale,
                skew_x: l.skew_x,
                skew_y: l.skew_y,
                aspect_lock: l.aspect_lock,
            });
        }
        l.transform_keyframes
            .sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    }
}
impl Studio {
    pub(super) fn initialize(&mut self, s: &EditorState) {
        let seq = &mut self.seq;
        seq.fps = s.fps();
        seq.marks = s.markers.clone();
        self.views.project = [s.project.width, s.project.height];
        self.views.custom = self.model.camera_frame.unwrap_or(self.views.project);
        seq.eye = sample(&self.model.camera_move, 0.).and_then(|p| p.eye);
        seq.position = self.model.camera_position(0.);
        let (start, end) = if let Some(l) = self.target.as_ref().and_then(|_| s.selected()) {
            seq.origin = l.model_origin_sec.unwrap_or(l.start_sec);
            seq.roll = l.rotation;
            let channel = if l
                .transform_keyframes
                .iter()
                .any(|k| k.channel == Channel::Rotation)
            {
                Channel::Rotation
            } else {
                Channel::All
            };
            for k in l
                .transform_keyframes
                .iter()
                .filter(|k| k.channel == channel)
            {
                let [x, y] = self.model.camera_position(k.time_sec - seq.origin);
                seq.camera_keys.push(Key {
                    time: k.time_sec - seq.origin,
                    pose: Pose {
                        eye: sample(&self.model.camera_move, k.time_sec - seq.origin)
                            .and_then(|p| p.eye),
                        offset: [x, y, k.rotation],
                        angles: k.orbit,
                        scale: [1.; 3],
                    },
                    curve: k.curve.unwrap_or(Curve::Preset(l.transform_easing)),
                });
            }
            seq.camera_keys.sort_by(|a, b| a.time.total_cmp(&b.time));
            (l.start_sec, l.end_sec)
        } else {
            seq.origin = s.playhead_sec;
            (s.playhead_sec, s.duration_sec.max(s.playhead_sec + 1.))
        };
        seq.first = s.frame(start);
        seq.view_start = seq.first;
        seq.last = (s.frame(end) - 1).max(seq.first);
        seq.base_last = seq.last;
        if self.target.is_none() {
            self.include_media();
        }
        self.seek(s.frame(s.playhead_sec));
        self.view = self.pose;
    }
    pub(super) fn include_media(&mut self) {
        if self.target.is_some() {
            return;
        }
        self.seq.last = self.seq.base_last;
        for (_, m) in self.model.surfaces() {
            if let Some(ms) = m.duration_ms.filter(|&ms| ms <= 86_400_000) {
                let count =
                    (((ms as f64 - 0.5) * f64::from(self.seq.fps) / 1000.).ceil() as i64).max(1);
                self.seq.last = self
                    .seq
                    .last
                    .max(self.seq.at(m.start).saturating_add(count - 1));
            }
        }
    }
    pub(super) fn seek(&mut self, frame: i64) {
        self.seq.frame = frame.clamp(self.seq.first, self.seq.last);
        let t = self.seq.time();
        for p in &mut self.model.parts {
            if let Some(pose) = sample(&p.keys, t) {
                p.set_pose(pose);
            }
        }
        if let Some(camera) = sample(&self.seq.camera_keys, t) {
            self.seq.eye = camera.eye;
            self.pose = camera.angles;
            self.seq.roll = camera.offset[2];
            self.seq.position = [camera.offset[0], camera.offset[1]];
        }
        self.dirty = true;
    }
    fn play(&mut self, now: f64) {
        self.dirty = true;
        if self.seq.playing.take().is_some() {
            return;
        }
        if self.seq.frame >= self.seq.last {
            self.seek(self.seq.first);
        }
        self.seq.playing = Some((now, self.seq.frame));
    }
    fn advance(&mut self, now: f64) {
        if let Some((start, frame)) = self.seq.playing {
            let at = frame + ((now - start).max(0.) * self.seq.fps as f64).floor() as i64;
            if at != self.seq.frame {
                self.seek(at);
            }
            if at >= self.seq.last {
                self.seq.playing = None;
            }
        }
    }
    pub(super) fn keys(&self) -> &[Key] {
        if self.seq.camera {
            &self.seq.camera_keys
        } else {
            &self.model.parts[self.active].keys
        }
    }
    pub(super) fn keys_mut(&mut self) -> &mut Vec<Key> {
        if self.seq.camera {
            self.seq.camera_dirty = true;
            &mut self.seq.camera_keys
        } else {
            &mut self.model.parts[self.active].keys
        }
    }
    pub(super) fn key_index(&self) -> Result<usize, usize> {
        self.keys()
            .binary_search_by_key(&self.seq.frame, |k| self.seq.at(k.time))
    }
    pub(super) fn record(&mut self, toggle: bool) {
        self.seq.playing = None;
        self.dirty = true;
        let pose = if self.seq.camera {
            Pose {
                eye: self.seq.eye,
                angles: self.pose,
                offset: [self.seq.position[0], self.seq.position[1], self.seq.roll],
                scale: [1.; 3],
            }
        } else {
            self.model.parts[self.active].pose()
        };
        let time = self.seq.time();
        match self.key_index() {
            Ok(i) if toggle => {
                self.keys_mut().remove(i);
                self.seek(self.seq.frame);
            }
            Ok(i) => self.keys_mut()[i].pose = pose,
            Err(i) if toggle || !self.keys().is_empty() => {
                if self.keys().len() >= 4096 {
                    self.message = "Track is full".into();
                    self.seek(self.seq.frame);
                    return;
                }
                self.keys_mut().insert(
                    i,
                    Key {
                        pose,
                        time,
                        curve: Curve::Preset(BorderShadowEasing::Linear),
                    },
                );
            }
            _ => {}
        }
    }
    pub(super) fn parent_picker(&mut self, ui: &mut egui::Ui) {
        let parts = &self.model.parts;
        let mut parent = parts[self.active].parent.filter(|&i| i < parts.len());
        let label = parent.map_or("None", |i| {
            if parts[i].owner == self.kit.level {
                parts[i].name.as_str()
            } else {
                "Inherited"
            }
        });
        ui.horizontal(|ui| {
            ui.label("Parent");
            egui::ComboBox::from_id_salt("scene-parent")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut parent,
                        self.kit.level,
                        if self.kit.level.is_some() {
                            "Group"
                        } else {
                            "None"
                        },
                    );
                    for (i, p) in parts.iter().enumerate() {
                        if p.owner != self.kit.level {
                            continue;
                        }
                        let mut cursor = Some(i);
                        for _ in 0..parts.len() {
                            let Some(j) = cursor else { break };
                            if j == self.active {
                                break;
                            }
                            cursor = parts.get(j).and_then(|p| p.parent);
                        }
                        if cursor.is_none() {
                            ui.selectable_value(&mut parent, Some(i), &p.name);
                        }
                    }
                });
        });
        if parent != parts[self.active].parent {
            self.model.parts[self.active].parent = parent;
            self.dirty = true;
        }
    }
}

impl Studio {
    pub(super) fn select_camera(&mut self) {
        if self.kit.level.is_some() {
            return;
        }
        self.track_reveal |= !self.seq.camera;
        self.seq.camera = true;
        self.seq.camera_view = true;
        self.lanes.expanded = false;
        self.seq.graph = false;
        self.panel = true;
        self.dirty = true;
    }
    pub(super) fn tracks(&mut self, ui: &mut egui::Ui, s: &mut EditorState) {
        use crate::widgets::{transport_button, Icon};
        let multi = !self.kit.selected.is_empty();
        let now = ui.input(|i| i.time);
        if !multi
            && !self.entering()
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            if ui.input(|i| i.key_pressed(egui::Key::Space)) {
                self.play(now);
            }
            let d = ui.input(|i| {
                i.key_pressed(egui::Key::ArrowRight) as i64
                    - i.key_pressed(egui::Key::ArrowLeft) as i64
            });
            if d != 0 {
                self.seq.playing = None;
                self.seek(self.seq.frame + d);
            }
        }
        self.advance(now);
        if self.seq.playing.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f32(
                    1. / self.seq.fps.clamp(1., 60.),
                ));
        }
        let width = ui.available_width();
        let compact = self.compact || width < 505.;
        let frame = self.seq.frame;
        let mark = self.seq.marks.binary_search_by_key(&frame, |&t| s.frame(t));
        let keyed = self.key_index().is_ok();
        ui.horizontal(|ui| {
            if multi {
                ui.label("Tap parts to select or deselect");
                return;
            }
            ui.spacing_mut().item_spacing.x = 2.;
            let size = Vec2::new(
                ((width - 88.) / 7.).clamp(24., if self.compact { 48. } else { 38. }),
                if self.compact { 36. } else { 30. },
            );
            let btn = |ui: &mut egui::Ui, icon, active, label| {
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                if compact && matches!(icon, Icon::Play | Icon::Pause) {
                    let p = crate::theme::palette();
                    let response = ui.interact(rect, ui.make_persistent_id(label), Sense::click());
                    ui.painter().circle_filled(rect.center(), 16., p.mint);
                    crate::widgets::paint_icon(
                        ui.painter(),
                        icon,
                        Rect::from_center_size(rect.center(), Vec2::splat(18.)),
                        p.ink,
                    );
                    return response.on_hover_text(label).clicked();
                }
                transport_button(ui, rect, icon, 18., active, label).clicked()
            };
            if btn(ui, Icon::Start, false, "Go to first frame") {
                self.seq.playing = None;
                self.seek(self.seq.first);
            }
            if btn(
                ui,
                Icon::Next(false),
                false,
                "Previous beat • one frame without beats",
            ) {
                self.seq.playing = None;
                self.seek(self.seq.jump(false));
            }
            let playing = self.seq.playing.is_some();
            if btn(
                ui,
                if playing { Icon::Pause } else { Icon::Play },
                playing,
                "Play or pause scene",
            ) {
                self.play(now);
            }
            if btn(
                ui,
                Icon::Next(true),
                false,
                "Next beat • one frame without beats",
            ) {
                self.seq.playing = None;
                self.seek(self.seq.jump(true));
            }
            let p = crate::theme::palette();
            let (clock, drag) =
                ui.allocate_exact_size(Vec2::new(70., 30.), Sense::click_and_drag());
            if drag.drag_started() {
                self.seq.playing = None;
                ui.data_mut(|d| d.insert_temp(drag.id, frame));
            }
            if drag.dragged() || drag.drag_stopped() {
                if let (Some(origin), Some(pointer), Some(base)) = (
                    ui.input(|i| i.pointer.press_origin()),
                    drag.interact_pointer_pos(),
                    ui.data(|d| d.get_temp::<i64>(drag.id)),
                ) {
                    let next = (base + ((pointer.x - origin.x) / 4.).round() as i64)
                        .clamp(self.seq.first, self.seq.last);
                    if next != self.seq.frame {
                        self.seek(next);
                    }
                }
            }
            ui.painter().rect_filled(
                clock,
                7.,
                if drag.dragged() {
                    p.accent_soft
                } else {
                    p.panel
                },
            );
            let toggle_mark = drag.clicked();
            if mark.is_ok() {
                ui.painter().rect_stroke(
                    clock,
                    7.,
                    Stroke::new(1., p.marker),
                    egui::StrokeKind::Inside,
                );
            }
            drag.on_hover_text("Tap to toggle a beat • drag to step through frames");
            ui.painter().text(
                clock.center(),
                Align2::CENTER_CENTER,
                s.frame_code(self.seq.frame - self.seq.first),
                FontId::monospace(12.5),
                p.text,
            );
            if !compact {
                ui.label(format!(
                    " / {}    {} fps",
                    s.frame_code(self.seq.last - self.seq.first),
                    self.seq.fps.round()
                ));
            }
            if btn(ui, Icon::Bookmark, mark.is_ok(), "Toggle timing marker") || toggle_mark {
                match mark {
                    Ok(i) => {
                        self.seq.marks.remove(i);
                    }
                    Err(i) => self.seq.marks.insert(i, frame as f32 / self.seq.fps),
                }
                self.seq.playing = None;
            }
            if btn(ui, Icon::Keyframe, keyed, "Add or remove keyframe") {
                self.record(true);
            }
            if btn(ui, Icon::Curve, self.seq.graph, "Motion graph") {
                self.seq.graph ^= true;
            }
            if ui.available_width() >= 40. {
                let box_rect = Rect::from_center_size(
                    Pos2::new(ui.max_rect().right() - 19., ui.cursor().center().y),
                    Vec2::new(36., 32.),
                );
                let expand = ui.interact(
                    box_rect,
                    ui.make_persistent_id("expand-scene-timeline"),
                    Sense::click(),
                );
                crate::widgets::paint_icon(
                    ui.painter(),
                    Icon::Preview(!self.lanes.expanded),
                    Rect::from_center_size(box_rect.center(), Vec2::splat(18.)),
                    if self.lanes.expanded {
                        p.accent
                    } else {
                        p.text_muted
                    },
                );
                if expand
                    .on_hover_text(if self.lanes.expanded {
                        "Restore timeline"
                    } else {
                        "Expand timeline"
                    })
                    .clicked()
                {
                    self.toggle_tracks();
                }
            }
            if !compact && ui.available_width() > 155. {
                if ui
                    .button(if keyed { "Remove key" } else { "+ Key" })
                    .clicked()
                {
                    self.record(true);
                }
                if ui.available_width() > 158. {
                    ui.selectable_value(&mut self.seq.graph, false, "Tracks");
                    ui.selectable_value(&mut self.seq.graph, true, "Graph");
                }
            }
        });
        if self.seq.graph {
            self.graph(ui, s);
            return;
        }
        let p = crate::theme::palette();
        let (r, _) = ui.allocate_exact_size(Vec2::new(width, 30.), Sense::hover());
        let left = (width * 0.27).clamp(124., 192.).min(width * 0.44);
        self.track_header(ui, r, left);
        let start = r.left() + left + 9.;
        let end = (r.right() - 12.).max(start + 25.);
        let total = self.seq.last - self.seq.first;
        let lanes_rect = Rect::from_min_max(r.min, ui.max_rect().max);
        // A two-finger zoom can begin over a key and end with a single
        // pointer release. Never interpret that release as a key drag.
        let blocked =
            !self.kit.page.is_empty() || self.entering() || egui::Popup::is_any_open(ui.ctx());
        let (touch, held) = ui.input(|i| (i.multi_touch().is_some(), i.pointer.primary_down()));
        let suppress = blocked || touch || self.lanes.pinching;
        self.lanes.pinching = touch || (held && self.lanes.pinching);
        let factor = if blocked {
            1.
        } else {
            crate::timeline::pinch_factor(ui, lanes_rect)
        };
        if factor != 1. {
            self.seq.zoom = (self.seq.zoom * factor).clamp(1., (total as f32 / 4.).max(1.));
            self.seq.view_start =
                (frame - (total as f32 / self.seq.zoom * 0.5) as i64).max(self.seq.first);
        }
        let span = ((total as f32 / self.seq.zoom).ceil() as i64).max(1);
        self.seq.view_start = self
            .seq
            .view_start
            .min((self.seq.last - span).max(self.seq.first));
        if frame < self.seq.view_start || frame > self.seq.view_start + span {
            self.seq.view_start = (frame - span / 2)
                .clamp(self.seq.first, (self.seq.last - span).max(self.seq.first));
        }
        let first = self.seq.view_start;
        let x = |f: i64| start + (end - start) * ((f - first) as f32 / span as f32);
        let at = |px: f32| {
            first + (((px - start) / (end - start)).clamp(0., 1.) * span as f32).round() as i64
        };
        let paint = ui.painter().clone();
        let ruler = ui.interact(
            Rect::from_min_max(Pos2::new(start - 5., r.top()), r.max),
            ui.scope_id().with("3d-ruler"),
            Sense::click_and_drag(),
        );
        let mut seek = None;
        if (ruler.clicked() || ruler.dragged()) && ui.input(|i| i.multi_touch().is_none()) {
            seek = ruler.interact_pointer_pos().map(|v| at(v.x));
        }
        let minimum = (span as f32 * 49. / (end - start).max(1.)).ceil().max(1.) as i64;
        let fps = self.seq.fps.round().max(1.) as i64;
        let step = if minimum <= fps {
            [
                1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 24, 25, 30, 48, 50, 60, 120,
            ]
            .into_iter()
            .find(|n| *n >= minimum && fps % n == 0)
            .unwrap_or(fps)
        } else {
            let sec = (minimum + fps - 1) / fps;
            fps * [2, 3, 5, 10, 15, 30, 60, 120, 300, 600]
                .into_iter()
                .find(|n| *n >= sec)
                .unwrap_or(sec)
        };
        let bottom = ui.max_rect().bottom();
        let grid = Stroke::new(1., p.border.gamma_multiply(0.76));
        paint.vline(r.left() + left, r.top()..=bottom, Stroke::new(1., p.border));
        paint.hline(r.x_range(), r.bottom(), Stroke::new(1., p.border));
        let base = first + (self.seq.first - first).rem_euclid(step);
        let minor = [5, 4, 3, 2]
            .into_iter()
            .find(|n| step % n == 0)
            .map_or(step, |n| step / n);
        let tick = first + (self.seq.first - first).rem_euclid(minor);
        for f in (tick..=first + span).step_by(minor as usize) {
            paint.vline(
                x(f),
                r.bottom() - 4. ..=r.bottom(),
                Stroke::new(1., p.text_dim),
            );
        }
        for f in (base..=first + span).step_by(step as usize) {
            paint.vline(x(f), r.bottom()..=bottom, grid);
            let delta = f - self.seq.first;
            let text = if step >= fps {
                format!("{}s", delta / fps)
            } else {
                format!("{delta}f")
            };
            paint.vline(
                x(f),
                r.bottom() - 8. ..=r.bottom(),
                Stroke::new(1., p.text_muted),
            );
            paint.text(
                Pos2::new(x(f).clamp(start + 10., end - 10.), r.top() + 3.),
                Align2::CENTER_TOP,
                text,
                FontId::monospace(10.),
                p.text_muted,
            );
        }
        let mut pick = None;
        let mut retime = None;
        ui.spacing_mut().item_spacing.y = 1.;
        // Android pointer events and mobile-width windows don't always report
        // a touch device. Allow dragging the labels and curves in either case.
        let mut scroll =
            egui::ScrollArea::vertical().scroll_source(egui::scroll_area::ScrollSource::ALL);
        let mut key_scroll = self.lanes.key_scroll_origin;
        if let Some(origin) = key_scroll {
            let pointer = ui.input(|i| {
                (i.focused && i.pointer.primary_down() && !i.pointer.primary_pressed())
                    .then(|| i.pointer.interact_pos())
                    .flatten()
            });
            if let Some(pos) = pointer {
                scroll = scroll.vertical_scroll_offset((origin - pos.y).max(0.));
            } else {
                key_scroll = None;
            }
        }
        let active_row = if self.seq.camera { 0 } else { self.active + 1 };
        let count = self.visible_rows().len();
        let rows = self.lanes.rows();
        if std::mem::take(&mut self.track_reveal) {
            let i = rows.iter().position(|&v| v == active_row).unwrap_or(0);
            let available = ui.available_height();
            let offset = (i as f32 * 29. + 14. - available * 0.5)
                .clamp(0., (count as f32 * 29. - available).max(0.));
            scroll = scroll.vertical_scroll_offset((offset / 29.).round() * 29.);
        }
        if count == 0 {
            paint.text(
                Pos2::new(r.center().x, r.bottom() + 21.),
                Align2::CENTER_CENTER,
                "No animation yet. Tap the diamond to add a key.",
                FontId::proportional(11.),
                p.text_muted,
            );
        }
        let mut toggle = None;
        let mut long_press = false;
        let mut key_hit = false;
        let output = scroll
            .id_salt("scene-keys")
            .auto_shrink([false, false])
            .show_rows(ui, 28., count, |ui, range| {
                for &row in &rows[range] {
                    let (name, keys, active) = if row == 0 {
                        ("Camera", self.seq.camera_keys.as_slice(), self.seq.camera)
                    } else {
                        let part = &self.model.parts[row - 1];
                        (
                            part.name.as_str(),
                            part.keys.as_slice(),
                            !self.seq.camera && self.active == row - 1,
                        )
                    };
                    let active = if multi {
                        row > 0 && self.kit.selected.contains(&(row - 1))
                    } else {
                        active
                    };
                    let (line, resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 28.), Sense::click());
                    let painter = ui.painter();
                    let cut = line.left() + left;
                    let label = Rect::from_min_max(line.min, Pos2::new(cut, line.bottom()));
                    let part = row.checked_sub(1).map(|i| &self.model.parts[i]);
                    let icon = match part {
                        None => Icon::Camera,
                        Some(v) if v.group => Icon::Group,
                        Some(v) if v.surface.is_some() => Icon::Media,
                        Some(v) if v.text.is_some() => Icon::Text,
                        Some(v) if v.parent.is_some() => Icon::Parent,
                        _ => Icon::Layers,
                    };
                    let tint = if row == 0 {
                        Color32::from_rgb(153, 124, 234)
                    } else {
                        Color32::from_rgb(66, 145, 225)
                    };
                    let activity = self.lanes.activity(part.map(|v| v.name.as_str()));
                    super::lanes::track_label(
                        ui,
                        line,
                        label,
                        name,
                        icon,
                        multi && row > 0,
                        active,
                        part.is_some_and(|v| v.hidden),
                        if activity.is_none() && keys.is_empty() {
                            p.text_muted
                        } else {
                            tint
                        },
                    );
                    let y = line.center().y;
                    painter.hline(start..=end, y, Stroke::new(1., p.border));
                    let band = |from: i64, to: i64, h: f32, color: Color32| {
                        if from > first + span || to < first || to <= from {
                            return;
                        }
                        let begin = x(from.max(first));
                        let finish = x(to.min(first + span)).max(begin + 1.);
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(begin, y - h), Pos2::new(finish, y + h)),
                            h.min(4.),
                            color,
                        );
                    };
                    if let Some(media) = part.and_then(|p| p.surface.as_deref()) {
                        let at = self.seq.at(media.start);
                        let to = media
                            .duration_ms
                            .map_or(self.seq.last, |ms| {
                                self.seq.at(media.start + ms as f32 / 1000.)
                            })
                            .min(self.seq.last);
                        band(
                            at,
                            to,
                            6.,
                            p.accent.gamma_multiply(if active { 0.31 } else { 0.16 }),
                        );
                    }
                    if let Some(activity) = activity {
                        for &(a, b) in &activity.spans {
                            band(
                                self.seq.at(a),
                                self.seq.at(b),
                                8.,
                                tint.gamma_multiply(if active { 0.22 } else { 0.13 }),
                            );
                        }
                        // Collapse subpixel samples to the strongest event at
                        // that pixel. No mesh decoding or resampling per draw.
                        let mut points: Vec<Pos2> = Vec::new();
                        let lo = activity
                            .peaks
                            .partition_point(|&(t, _)| self.seq.at(t) < first);
                        for &(t, peak) in &activity.peaks[lo..] {
                            let f = self.seq.at(t);
                            if f > first + span {
                                break;
                            }
                            let point = Pos2::new(x(f), y + 5. - peak * 11.);
                            if let Some(last) = points.last_mut().filter(|v| point.x - v.x < 1.8) {
                                last.y = last.y.min(point.y);
                            } else {
                                points.push(point);
                            }
                        }
                        if points.len() > 1 {
                            painter.add(egui::Shape::line(
                                points,
                                Stroke::new(if active { 1.6 } else { 1.15 }, tint),
                            ));
                        }
                    }
                    if let (Some(a), Some(b)) = (keys.first(), keys.last()) {
                        band(
                            self.seq.at(a.time),
                            self.seq.at(b.time),
                            2.,
                            if active { p.accent } else { p.text_muted },
                        );
                    }
                    painter.hline(
                        line.x_range(),
                        line.bottom(),
                        Stroke::new(1., p.border.gamma_multiply(0.48)),
                    );
                    let lo = keys.partition_point(|k| self.seq.at(k.time) < first);
                    let mut last_px = f32::NEG_INFINITY;
                    for (i, key) in keys.iter().enumerate().skip(lo) {
                        let f = self.seq.at(key.time);
                        if f > first + span {
                            break;
                        }
                        let px = x(f);
                        if px - last_px < 2. && f != frame {
                            continue;
                        }
                        last_px = px;
                        let c = Pos2::new(px, line.center().y);
                        if active && !multi {
                            let diamond = ui.interact(
                                Rect::from_center_size(c, Vec2::splat(23.)),
                                ui.scope_id().with(("scene-key", row, i)),
                                Sense::click_and_drag(),
                            );
                            key_hit |= diamond.is_pointer_button_down_on()
                                || diamond.dragged()
                                || diamond.drag_stopped();
                            if diamond.clicked() {
                                seek = Some(f);
                            }
                            // Lock the axis once. A vertical swipe on a diamond
                            // scrolls the sheet without moving the key in time.
                            if diamond.drag_started() {
                                if let Some((from, pos)) = ui.input(|input| {
                                    input
                                        .pointer
                                        .press_origin()
                                        .zip(input.pointer.interact_pos())
                                }) {
                                    let delta = pos - from;
                                    if delta.y.abs() > delta.x.abs() {
                                        key_scroll = Some(self.lanes.scroll_y + from.y);
                                        ui.ctx().request_repaint();
                                    }
                                }
                            }
                            if let Some(pos) = diamond
                                .interact_pointer_pos()
                                .filter(|_| diamond.dragged() && key_scroll.is_none())
                            {
                                let target = at(pos.x);
                                painter.vline(x(target), line.y_range(), Stroke::new(2., p.accent));
                            }
                            if let Some(pos) = diamond.interact_pointer_pos().filter(|_| {
                                diamond.drag_stopped()
                                    && self.lanes.key_scroll_origin.is_none()
                                    && key_scroll.is_none()
                            }) {
                                retime = Some((i, at(pos.x)));
                            }
                        }
                        let points = [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y]
                            .map(|v| c + v * if active { 6. } else { 5. });
                        painter.add(egui::Shape::convex_polygon(
                            points.to_vec(),
                            if f == frame {
                                p.accent
                            } else if active {
                                p.text
                            } else {
                                p.text_muted
                            },
                            Stroke::new(1., p.panel),
                        ));
                    }
                    let held = row > 0
                        && !multi
                        && !blocked
                        && !suppress
                        && ui.is_enabled()
                        && ui.rect_contains_pointer(label)
                        && ui.input(|i| {
                            i.pointer.primary_down()
                                && i.multi_touch().is_none()
                                && i.pointer
                                    .press_origin()
                                    .zip(i.pointer.interact_pos())
                                    .is_some_and(|(a, b)| label.contains(a) && a.distance(b) < 6.)
                        });
                    if held {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(30));
                    }
                    let long = held
                        && ui.input(|i| {
                            i.pointer
                                .press_start_time()
                                .is_some_and(|t| now - t >= 0.45)
                        });
                    if row > 0
                        && (long
                            || (!multi && resp.secondary_clicked())
                            || (resp.clicked()
                                && (multi
                                    || ui.input(|i| i.modifiers.command || i.modifiers.shift))))
                    {
                        long_press = long;
                        toggle = Some(row - 1);
                    } else if !multi && resp.clicked() {
                        pick = Some(row);
                        if let Some(pos) = resp.interact_pointer_pos().filter(|v| v.x > cut) {
                            let f = at(pos.x);
                            let near = keys
                                .iter()
                                .map(|k| self.seq.at(k.time))
                                .min_by_key(|&k| k.abs_diff(f))
                                .filter(|&k| (x(k) - pos.x).abs() < 8.);
                            seek = Some(near.unwrap_or(f));
                        }
                    }
                }
            });
        // Horizontal swipes scrub, vertical swipes stay with the scroll area.
        if !suppress && !key_hit && retime.is_none() {
            let id = ui.scope_id().with("lane-swipe");
            let gesture = ui.input(|i| {
                (
                    i.pointer.press_origin(),
                    i.pointer.interact_pos(),
                    i.pointer.primary_down() && i.multi_touch().is_none() && i.focused,
                )
            });
            if let (Some(a), Some(b), true) = gesture {
                if output.inner_rect.contains(a) && a.x >= start {
                    let dx = b.x - a.x;
                    let delta = b - a;
                    let (at, horizontal) = ui.data_mut(|d| {
                        let st = d.get_temp_mut_or(id, (frame, None::<bool>));
                        if st.1.is_none() && delta.length() > 6. {
                            st.1 = Some(dx.abs() > delta.y.abs())
                        }
                        *st
                    });
                    if horizontal == Some(true) {
                        seek = Some(at - (dx * span as f32 / (end - start)).round() as i64);
                    }
                }
            } else {
                ui.data_mut(|d| d.remove::<(i64, Option<bool>)>(id));
            }
        }
        self.lanes.scroll_y = output.state.clamped_offset().y;
        self.lanes.key_scroll_origin = key_scroll;
        let visible = self.seq.marks.partition_point(|&t| s.frame(t) < first);
        let mut prev = f32::NEG_INFINITY;
        for &t in &self.seq.marks[visible..] {
            let f = s.frame(t);
            if f > first + span {
                break;
            }
            if x(f) - prev < 3. {
                continue;
            }
            prev = x(f);
            crate::timeline::beat_tick(&paint, r, x(f));
        }
        let px = x(self.seq.frame.clamp(first, first + span));
        let top = r.bottom() - 9.;
        let cursor = if self
            .seq
            .marks
            .binary_search_by_key(&self.seq.frame, |&t| s.frame(t))
            .is_ok()
        {
            p.marker
        } else {
            p.accent
        };
        paint.vline(px, top..=bottom, Stroke::new(1.5, cursor));
        paint.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(px - 5., top),
                Pos2::new(px + 5., top),
                Pos2::new(px + 5., top + 5.),
                Pos2::new(px, top + 10.),
                Pos2::new(px - 5., top + 5.),
            ],
            cursor,
            Stroke::NONE,
        ));
        if self.lanes.hold_consumed {
            self.lanes.hold_consumed = held;
            return;
        }
        if suppress {
            self.lanes.key_scroll_origin = None;
            return;
        }
        if let Some(i) = toggle {
            self.lanes.hold_consumed = long_press;
            self.toggle_part(i);
            return;
        }
        if let Some((i, to)) = retime {
            self.retime(i, to);
        }
        if let Some(i) = pick {
            if i == 0 {
                self.select_camera();
            } else {
                self.select(i - 1);
            }
            // A tapped row is already visible. Keep adjacent tracks under
            // the same fingers when the user switches between them.
            self.track_reveal = false;
        }
        if let Some(f) = seek {
            self.seq.playing = None;
            self.seek(f);
        }
    }
    fn retime(&mut self, i: usize, to: i64) {
        let Some(key) = self.keys().get(i) else {
            return;
        };
        let old = self.seq.at(key.time);
        let to = to.clamp(self.seq.first, self.seq.last);
        if old == to || self.keys().iter().any(|k| self.seq.at(k.time) == to) {
            return;
        }
        let time = to as f32 / self.seq.fps - self.seq.origin;
        let keys = self.keys_mut();
        keys[i].time = time;
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.seq.playing = None;
        self.seek(to);
    }
    #[cfg(test)]
    pub(crate) fn sample_curve(&mut self, curve: Curve) {
        self.select_camera();
        self.seek(0);
        self.record(true);
        self.seek(60);
        self.pose[1] += 45.;
        self.record(true);
        self.keys_mut()[0].curve = curve;
        self.seek(42);
        self.seq.graph = true;
    }

    fn graph(&mut self, ui: &mut egui::Ui, s: &mut EditorState) {
        let n = self.keys().len();
        let t = self.seq.time();
        let idx = self
            .keys()
            .partition_point(|k| k.time <= t)
            .saturating_sub(1)
            .min(n.saturating_sub(2));
        let (initial, progress) =
            if n >= 2 && t >= self.keys()[0].time && t <= self.keys()[n - 1].time {
                let (a, b) = (self.keys()[idx], self.keys()[idx + 1]);
                (Some(a.curve), (t - a.time) / (b.time - a.time).max(1e-6))
            } else {
                (None, 0.)
            };
        let out = crate::animation::panel(ui, initial, n, progress, s.curve_clipboard, None);
        if out.back {
            self.seq.graph = false;
            return;
        }
        if let Some(c) = out.copy {
            s.curve_clipboard = Some(c);
        }
        if out.jump != 0 {
            let target = if t < self.keys()[0].time {
                0
            } else if t > self.keys()[n - 1].time {
                n - 1
            } else if out.jump > 0 {
                idx + 1
            } else if t <= self.keys()[idx].time {
                idx.saturating_sub(1)
            } else {
                idx
            };
            self.seq.playing = None;
            self.seek(self.seq.at(self.keys()[target].time));
        }
        if let Some(c) = out.change {
            if out.all {
                for k in &mut self.keys_mut()[..n - 1] {
                    k.curve = c;
                }
            } else {
                self.keys_mut()[idx].curve = c;
            }
            self.seq.playing = None;
            self.seek(self.seq.frame);
        }
    }
}

// Original low-poly practice rig. Each rigid piece uses the same parent,
// pivot and motion data as imported geometry.
impl Model {
    pub(super) fn figure() -> Self {
        let mut m = Self::default();
        let shell = [217, 229, 242];
        let blue = [45, 116, 190];
        let joint = [47, 59, 83];
        for (name, center, half, pivot, color, parent) in [
            (
                "Body",
                [0., -0.046, 0.],
                [0.089, 0.111, 0.056],
                [0., 0.063, 0.],
                blue,
                None,
            ),
            (
                "Head",
                [0., -0.246, 0.],
                [0.08, 0.078, 0.073],
                [0., -0.161, 0.],
                shell,
                Some(0),
            ),
            (
                "Visor",
                [0., -0.25, 0.075],
                [0.067, 0.027, 0.009],
                [0., -0.25, 0.075],
                joint,
                Some(1),
            ),
            (
                "Arm L",
                [-0.129, -0.047, 0.],
                [0.032, 0.105, 0.04],
                [-0.129, -0.133, 0.],
                shell,
                Some(0),
            ),
            (
                "Arm R",
                [0.129, -0.047, 0.],
                [0.032, 0.105, 0.04],
                [0.129, -0.133, 0.],
                shell,
                Some(0),
            ),
            (
                "Leg L",
                [-0.048, 0.194, 0.],
                [0.041, 0.12, 0.049],
                [-0.048, 0.079, 0.],
                joint,
                Some(0),
            ),
            (
                "Leg R",
                [0.048, 0.194, 0.],
                [0.041, 0.12, 0.049],
                [0.048, 0.079, 0.],
                joint,
                Some(0),
            ),
        ] {
            let mut part = Part::new(m.faces.len(), name);
            part.pivot = pivot;
            part.parent = parent;
            m.parts.push(part);
            for (face, _) in Self::cube().faces {
                m.faces.push((
                    face.map(|v| std::array::from_fn(|i| center[i] + v[i] * half[i] / 0.22)),
                    color,
                ));
            }
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::render_state;
    use exomotion_shared::project::{FrameRate, Project};

    #[test]
    fn beat_navigation_skips_current_and_respects_trim() {
        let mut seq = Sequence {
            fps: 24.,
            first: 24,
            last: 80,
            frame: 36,
            marks: vec![0., 1., 1.5, 2., 5.],
            ..Default::default()
        };
        assert_eq!((seq.jump(false), seq.jump(true)), (24, 48));
        seq.frame = 48;
        assert_eq!(seq.jump(true), 80);
        seq.marks = vec![0., 5.];
        assert_eq!((seq.jump(false), seq.jump(true)), (47, 49));
    }
    fn project() -> EditorState {
        let mut p = Project::new(
            "studio-motion",
            "Orbit study",
            640,
            360,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        p.duration_frames = 72;
        p.metadata.insert(
            crate::state::BACKGROUND_METADATA_KEY.into(),
            serde_json::json!([19, 25, 40, 255]),
        );
        EditorState::new(p, None)
    }
    #[test]
    fn independent_keys_parent_clock_and_easing() {
        let mut st = Studio::new("Character".into(), Model::figure());
        st.initialize(&project());
        st.record(true);
        st.seek(24);
        st.model.parts[0].offset[0] = 0.2;
        st.record(false);
        st.select(3);
        st.seek(0);
        st.record(true);
        st.seek(24);
        st.model.parts[3].angles[2] = 90.;
        st.record(false);
        st.retime(1, 12);
        assert_eq!(st.seq.at(st.keys()[1].time), 12);
        st.retime(1, 0);
        assert_eq!(st.seq.at(st.keys()[1].time), 12);
        st.retime(1, 24);
        st.keys_mut()[0].curve = Curve::Hold;
        st.seek(12);
        assert_eq!(st.model.parts[3].angles[2], 0.);
        assert_eq!(st.model.parts[0].offset[0], 0.1);
        let world = st.model.transforms(None);
        assert!((world[3].point([0.; 3])[0] - 0.1).abs() < 1e-5);
        st.keys_mut()[0].curve = Curve::Cubic([0.42, 0., 0.58, 1.]);
        st.seek(0);
        st.play(1.);
        st.advance(1.5);
        assert_eq!(st.seq.frame, 12);
        assert!((st.model.parts[3].angles[2] - 45.).abs() < 0.01);
        st.advance(5.);
        assert_eq!(st.seq.frame, 71);
        assert!(st.seq.playing.is_none());
        st.play(7.);
        assert_eq!(st.seq.frame, 0);
        st.seek(24);
        st.record(true);
        assert_eq!(st.keys().len(), 1);
        assert_eq!(st.model.parts[0].keys.len(), 2);
        st.select(0);
        st.remove();
        assert!(st.model.parts[0].parent.is_none());
        assert_eq!(st.model.parts[1].parent, Some(0));
    }
    #[test]
    fn negative_lens_and_split_typography() {
        let mut st = Studio::new("Type".into(), lettering::make("ARC", 0.14).unwrap());
        let whole = st.model.render([0.; 3], 200);
        st.split_letters();
        assert_eq!(st.model.parts.len(), 3);
        assert_eq!(whole, st.model.render([0.; 3], 200));
        st.select(1);
        st.record(true);
        st.seek(20);
        st.model.parts[1].angles[1] = 180.;
        st.record(false);
        st.seek(10);
        assert_eq!(st.model.parts[1].angles[1], 90.);
        assert_eq!(st.model.parts[0].angles[1], 0.);
        let ink = |lens| {
            st.model
                .render([0., 0., lens], 200)
                .pixels()
                .iter()
                .filter(|p| p.a() != 0)
                .count()
        };
        assert!(ink(-100.) < ink(0.) / 2);
        let proj = Projection::new([24., 18., -150.], 150.);
        let c = Pos2::ZERO;
        let v = Pos2::new(10., 20.);
        assert!(v.distance(proj.unmap(c, proj.map(c, v))) < 0.001);
    }

    #[test]
    fn camera_travel_survives_archive_seek_and_split() {
        let mut state = project();
        let mut st = Studio::new("Travel".into(), Model::cube());
        st.initialize(&state);
        st.select_camera();
        st.pose = [0.; 3];
        st.record(true);
        st.seek(48);
        st.move_camera([0.; 2], Vec2::new(0.16, -0.12));
        assert_eq!(st.seq.camera_keys.len(), 2);
        st.seek(24);
        assert_eq!(st.seq.position, [0.08, -0.06]);
        st.seek(0);
        crate::spatial::insert(&mut state, "Travel", st.model);
        st.seq.write_camera(state.selected_mut().unwrap(), st.pose);
        let center = |img: &image::RgbaImage| {
            let mut sum = Vec2::ZERO;
            let mut n = 0;
            for (x, y, c) in img.enumerate_pixels() {
                if c[0] > 80 {
                    sum += Vec2::new(x as f32, y as f32);
                    n += 1;
                }
            }
            assert!(n > 1000);
            sum / n as f32
        };
        let start = center(&render_state(&mut state, 0));
        let mid = render_state(&mut state, 24);
        let d = center(&mid) - start;
        assert!(
            d.x < -15. && d.y > 10.,
            "moving camera right and up, object moved {d:?}"
        );
        let end = center(&render_state(&mut state, 48)) - start;
        assert!((end - 2. * d).length() < 3.);
        let zip = crate::archive::zip(&state.project).unwrap();
        let mut restored = EditorState::new(crate::archive::read(&zip).unwrap(), None);
        assert_eq!(render_state(&mut restored, 24), mid);
        let id = restored.layers[0].id.clone();
        restored.select_layer(Some(id));
        restored.seek_frame(24);
        crate::spatial::edit(&mut restored);
        assert_eq!(restored.studio.take().unwrap().seq.position, [0.08, -0.06]);
        restored.split_at_playhead();
        assert_eq!(render_state(&mut restored, 24), mid);
    }

    #[test]
    fn flight_survives_keyframes_archive_and_native_render() {
        let mut s = project();
        let mut st = Studio::new("Flight".into(), Model::cube());
        st.initialize(&s);
        st.select_camera();
        st.model.camera_frame = Some([640, 360]);
        st.pose = [0.; 3];
        st.seq.eye = Some([0., 0., 1.]);
        st.record(true);
        st.seek(48);
        st.seq.eye = Some([0.2, 0., 1.]);
        st.record(false);
        st.seek(24);
        assert_eq!(st.seq.eye, Some([0.1, 0., 1.]));
        crate::spatial::insert(&mut s, "Flight", st.model);
        s.selected_mut().unwrap().scale = [1.; 2];
        st.seq.write_camera(s.selected_mut().unwrap(), st.pose);
        let a = render_state(&mut s, 0);
        let b = render_state(&mut s, 24);
        let center = |im: &image::RgbaImage| {
            let mut x_sum = 0u64;
            let mut count = 0u64;
            for (x, _, pixel) in im.enumerate_pixels() {
                if pixel[0] > 80 {
                    x_sum += u64::from(x);
                    count += 1;
                }
            }
            assert!(count > 1000);
            x_sum / count
        };
        assert!(center(&a) > center(&b) + 25);
        let archive = crate::archive::zip(&s.project).unwrap();
        let mut copy = EditorState::new(crate::archive::read(&archive).unwrap(), None);
        assert_eq!(render_state(&mut copy, 24), b);
        copy.select_layer(Some(copy.layers[0].id.clone()));
        copy.seek_frame(24);
        crate::spatial::edit(&mut copy);
        let st = copy.studio.take().unwrap();
        assert_eq!(st.seq.eye, Some([0.1, 0., 1.]));
        assert_eq!(st.model.camera_frame, Some([640, 360]));
    }

    #[test]
    fn character_camera_roundtrip_and_export() {
        let mut state = project();
        let mut st = Studio::new("Rig".into(), Model::figure());
        st.initialize(&state);
        st.pose = [0.; 3];
        for (part, axis, angle) in [
            (3, 2, 135.),
            (4, 0, 44.),
            (5, 0, -38.),
            (6, 0, 38.),
            (1, 1, 30.),
        ] {
            st.select(part);
            st.seek(0);
            st.record(true);
            st.seek(30);
            st.model.parts[part].angles[axis] = angle;
            st.record(false);
            st.seek(66);
            st.model.parts[part].angles[axis] = 0.;
            st.record(false);
            for k in st.keys_mut() {
                k.curve = Curve::Cubic([0.42, 0., 0.58, 1.]);
            }
        }
        st.select_camera();
        st.seek(0);
        st.record(true);
        st.seek(71);
        st.pose = [-12., -52., -48.];
        st.record(false);
        st.seek(0);
        crate::spatial::insert(&mut state, "Rig", st.model);
        st.seq.write_camera(state.selected_mut().unwrap(), st.pose);
        let a = render_state(&mut state, 0);
        let b = render_state(&mut state, 30);
        assert_ne!(a, b);
        let data = crate::archive::zip(&state.project).unwrap();
        let mut restored = EditorState::new(crate::archive::read(&data).unwrap(), None);
        assert_eq!(render_state(&mut restored, 30), b);
        let l = &mut restored.layers[0];
        assert_eq!(l.model.as_ref().unwrap().parts[3].keys.len(), 3);
        assert_eq!(l.transform_keyframes.len(), 2);
        restored.seek_frame(30);
        assert!((restored.layers[0].orbit[2] + 48. * 30. / 71.).abs() < 0.01);
        restored.split_at_playhead();
        assert_eq!(render_state(&mut restored, 30), b);
        if let Some(out) = std::env::var_os("EXO_STUDIO_TEST") {
            use crate::export::{native, Format};
            let dir = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("Orbit-study.zip"), data).unwrap();
            native::write_frames(
                state.project,
                Format::Mp4,
                &dir.join("Orbit-study.mp4"),
                |_| Ok(()),
            )
            .unwrap();
        }
    }
}
