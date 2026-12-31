//! Free flight previews a single camera. Back and Set camera commit the same pose.
use super::*;
use egui::{Key, TouchId, TouchPhase};

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Controls {
    speed: f32,
    sensitivity_pct: u16,
    button: f32,
    swap: bool,
    invert: bool,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            speed: 0.45,
            sensitivity_pct: 60,
            button: 50.,
            swap: false,
            invert: false,
        }
    }
}
impl Controls {
    pub(crate) fn bounded(mut self) -> Self {
        self.sensitivity_pct = self.sensitivity_pct.clamp(5, 400);
        self.speed = self.speed.clamp(0.01, 5.);
        self.button = self.button.clamp(38., 76.);
        self
    }

    fn panel(&mut self, ui: &mut egui::Ui, phone: bool) {
        ui.set_width(250.);
        ui.spacing_mut().item_spacing.y = 6.;
        ui.strong(if phone {
            "Swipe sensitivity"
        } else {
            "Mouse sensitivity"
        });
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = 175.;
            ui.add(egui::Slider::new(&mut self.sensitivity_pct, 5..=400).suffix("%"));
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (name, pct) in [("Fine", 25), ("Smooth", 60), ("Fast", 150)] {
                if ui
                    .add_sized(
                        [80., 34.],
                        egui::Button::selectable(self.sensitivity_pct == pct, name),
                    )
                    .clicked()
                {
                    self.sensitivity_pct = pct;
                }
            }
        });
        ui.separator();
        ui.add(
            egui::Slider::new(&mut self.speed, 0.01..=5.)
                .logarithmic(true)
                .text("Fly speed"),
        );
        ui.checkbox(&mut self.invert, "Invert vertical look");
        if phone {
            ui.add(egui::Slider::new(&mut self.button, 38.0..=76.).text("Button size"));
            ui.checkbox(&mut self.swap, "Left-handed layout");
        }
        if ui.button("Reset controls").clicked() {
            *self = Self::default();
        }
    }
}
struct Finger {
    id: TouchId,
    pos: Pos2,
    button: Option<usize>,
    fresh: bool,
}
pub(super) struct Fly {
    eye: Point,
    pose: Point,
    fingers: Vec<Finger>,
    locked: bool,
    last: f64,
    editing: Option<Controls>,
}
impl Fly {
    pub(super) fn match_focal(&mut self, focal: f32) {
        if focal.is_finite() && focal > 0. {
            self.pose[2] = 100. * (focal / 0.8).log2().clamp(-8., 8.);
        }
    }

    fn travel(&mut self, buttons: [bool; 6], look: Vec2, dt: f32, settings: Controls) {
        let [w, a, s, d, up, down] = buttons.map(|x| u8::from(x) as f32);
        // Only a look gesture changes yaw or pitch. Altitude always uses world Y.
        let gain = 0.22 * f32::from(settings.sensitivity_pct) / 100.;
        if look.x != 0. {
            self.pose[1] += look.x * gain;
        }
        if look.y != 0. {
            self.pose[0] = (self.pose[0] - look.y * gain * if settings.invert { -1. } else { 1. })
                .clamp(-90., 90.);
        }
        let cam = FlightView::new(self.eye, self.pose, [0.; 2]);
        let mut v: Point = std::array::from_fn(|i| (d - a) * cam.right[i] + (s - w) * cam.back[i]);
        v[1] += down - up;
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1.);
        for (e, x) in self.eye.iter_mut().zip(v) {
            *e += x * settings.speed * dt.clamp(0., 0.08) / length;
        }
    }
    fn capture(&mut self, ctx: &egui::Context, on: bool) {
        if self.locked == on {
            return;
        }
        self.locked = on;
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(if on {
            egui::CursorGrab::Locked
        } else {
            egui::CursorGrab::None
        }));
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(!on));
    }
    fn touch(
        &mut self,
        events: &[egui::Event],
        r: Rect,
        buttons: &[Rect; 6],
        held: &mut [bool; 6],
    ) -> Vec2 {
        let mut delta = Vec2::ZERO;
        for e in events {
            if let egui::Event::Touch { id, phase, pos, .. } = *e {
                match phase {
                    TouchPhase::Start if r.contains(pos) && self.fingers.len() < 10 => {
                        // A finger keeps its role until release, even if it slides
                        // past a button edge. Another finger may still look around.
                        let button = buttons.iter().position(|b| b.contains(pos));
                        self.fingers.push(Finger {
                            id,
                            pos,
                            button,
                            fresh: true,
                        });
                    }
                    TouchPhase::Move => {
                        if let Some(f) = self.fingers.iter_mut().find(|f| f.id == id) {
                            if f.button.is_none() {
                                delta += pos - f.pos;
                            }
                            f.pos = pos;
                        }
                    }
                    TouchPhase::End | TouchPhase::Cancel => {
                        if let Some(i) = self.fingers.iter().position(|f| f.id == id) {
                            let f = self.fingers.swap_remove(i);
                            // Preserve taps received between two rendered frames.
                            if phase == TouchPhase::End && f.fresh {
                                if let Some(idx) = f.button {
                                    held[idx] = true;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for f in &mut self.fingers {
            f.fresh = false;
            if let Some(idx) = f.button {
                held[idx] = true;
            }
        }
        delta
    }
}
fn pads(r: Rect, settings: Controls) -> [Rect; 6] {
    let size = settings
        .button
        .min((r.width() - 40.) / 4.35)
        .min((r.height() - 40.) / 2.1)
        .max(24.);
    let step = size + 4.;
    let base = r.bottom() - size * 0.5 - 14.;
    let a = r.left() + size * 0.5 + 12.;
    let b = r.right() - size * 0.5 - 12.;
    let (x, y) = if settings.swap {
        (b - step, a)
    } else {
        (a + step, b)
    };
    [
        (x, base - step),
        (x - step, base),
        (x, base),
        (x + step, base),
        (y, base - step),
        (y, base),
    ]
    .map(|(x, y)| Rect::from_center_size(Pos2::new(x, y), Vec2::splat(size)))
}
impl Studio {
    pub(super) fn start_fly(&mut self, eye: Point, aim: Point) {
        let dir: Point = std::array::from_fn(|i| aim[i] - eye[i]);
        let pose = if self.seq.eye.is_some() {
            self.pose
        } else {
            [
                -dir[1].atan2(dir[0].hypot(dir[2])).to_degrees(),
                dir[0].atan2(-dir[2]).to_degrees(),
                0.,
            ]
        };
        self.seq.playing = None;
        self.views.fly = Some(Fly {
            eye,
            pose,
            fingers: vec![],
            locked: false,
            last: 0.,
            editing: None,
        });
        self.dirty = true;
    }
    fn apply_fly_pose(&mut self, fly: &mut Fly, ctx: &egui::Context) -> Result<(), String> {
        if !fly.eye.iter().chain(fly.pose.iter()).all(|v| v.is_finite()) {
            return Err("Invalid fly-camera pose. Adjust the camera before saving.".into());
        }
        if self.seq.camera_keys.len() >= 4096
            && !self
                .seq
                .camera_keys
                .iter()
                .any(|k| self.seq.at(k.time) == self.seq.frame)
        {
            return Err("Camera track is full. Remove a keyframe before adding another.".into());
        }
        fly.capture(ctx, false);
        self.before_import();
        self.select_camera();
        self.seq.eye = Some(fly.eye);
        self.seq.position = [0.; 2];
        self.seq.roll = 0.;
        self.pose = fly.pose;
        self.views.main = false;
        self.views.release();
        self.seq.camera_dirty = true;
        // Existing Set camera semantics: update current key, insert only for
        // an already animated track; an unanimated camera stays unanimated.
        self.record(false);
        self.end_input(ctx);
        self.dirty = true;
        Ok(())
    }

    pub(super) fn finish_fly(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let Some(mut fly) = self.views.fly.take() else {
            return Ok(());
        };
        match self.apply_fly_pose(&mut fly, ctx) {
            Ok(()) => Ok(()),
            Err(error) => {
                fly.capture(ctx, false);
                self.views.fly = Some(fly);
                Err(error)
            }
        }
    }

    pub(super) fn fly_ui(&mut self, ui: &mut egui::Ui, saved: &mut Controls) {
        let ctx = ui.ctx().clone();
        let mut fly = self.views.fly.take().unwrap();
        let mut settings = fly.editing.take().unwrap_or(*saved);
        let area = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(area, 0., crate::theme::palette().panel);
        let phone = self.phone
            || area.width() < 600.
            || matches!(
                ctx.os(),
                egui::os::OperatingSystem::Android | egui::os::OperatingSystem::IOS
            );
        let (back, focus, now) = ctx.input(|i| {
            (
                i.key_pressed(Key::Escape) || i.key_pressed(Key::BrowserBack),
                i.focused,
                i.time,
            )
        });
        let was_locked = fly.locked;
        let popup = egui::Popup::is_any_open(&ctx);
        let mut close = back && !was_locked && !popup;
        let mut discard = false;
        let mut apply = false;
        let before = (fly.eye, fly.pose);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            close |= ui
                .add_sized([62., 40.], egui::Button::new("‹ Back"))
                .on_hover_text("Save current camera pose and return to Studio")
                .clicked();
            let options = ui.add_sized([75., 40.], egui::Button::new("Controls"));
            egui::Popup::menu(&options)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    egui::ScrollArea::vertical()
                        .max_height((area.height() - 78.).max(96.))
                        .show(ui, |ui| {
                            settings.panel(ui, phone);
                            ui.separator();
                            if ui.button("Discard flight pose").clicked() {
                                discard = true;
                                ui.close();
                            }
                        });
                });
            if ui
                .add_sized([43., 40.], egui::Button::new("Top"))
                .on_hover_text("Look straight down")
                .clicked()
            {
                fly.pose[0] = -90.;
            }
            if !phone {
                if ui
                    .add_sized([58., 40.], egui::Button::new("Level"))
                    .clicked()
                {
                    fly.pose[0] = 0.;
                }
                if area.width() > 810. {
                    ui.label("WASD to fly   ·   Space up   ·   Shift down");
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let p = crate::theme::palette();
                apply = ui
                    .add_sized(
                        [102., 40.],
                        egui::Button::new(
                            egui::RichText::new("Set camera").strong().color(p.accent),
                        )
                        .fill(p.accent_soft),
                    )
                    .clicked();
            });
        });
        // Avoid writing settings.json on every frame of a slider drag.
        if ctx.input(|i| i.pointer.any_down()) && !apply && !close && !discard {
            fly.editing = Some(settings);
        } else {
            *saved = settings;
        }
        if close || apply || discard {
            fly.capture(&ctx, false);
            if !discard {
                if let Err(error) = self.apply_fly_pose(&mut fly, &ctx) {
                    self.close_error = Some(error);
                    self.views.fly = Some(fly);
                }
            }
            self.dirty = true;
            ctx.request_repaint();
            return;
        }
        let r = ui.available_rect_before_wrap();
        let buttons = if phone {
            pads(r, settings)
        } else {
            [Rect::NOTHING; 6]
        };
        let mut held = [false; 6];
        let mut look = Vec2::ZERO;
        let blocked = popup
            || egui::Popup::is_any_open(&ctx)
            || !focus
            || back
            || ctx.egui_wants_keyboard_input();
        if blocked {
            fly.capture(&ctx, false);
            fly.fingers.clear();
        } else {
            let mut capture = fly.locked;
            ctx.input(|i| {
                held = [
                    i.key_down(Key::W),
                    i.key_down(Key::A),
                    i.key_down(Key::S),
                    i.key_down(Key::D),
                    i.key_down(Key::Space),
                    i.modifiers.shift,
                ];
                let touch = !fly.fingers.is_empty()
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Touch { .. }));
                look = fly.touch(&i.events, r, &buttons, &mut held);
                if !touch {
                    if fly.locked {
                        if i.pointer.any_pressed() {
                            capture = false;
                        }
                        look = i.pointer.motion().unwrap_or_else(|| i.pointer.delta());
                    } else if let Some(p) = i.pointer.press_origin().filter(|p| r.contains(*p)) {
                        if let Some(idx) = buttons.iter().position(|b| b.contains(p)) {
                            held[idx] |= i.pointer.any_down();
                        } else if i.pointer.any_down() && !i.pointer.any_pressed() {
                            look = i.pointer.delta();
                        }
                    }
                    if !phone
                        && i.pointer.secondary_pressed()
                        && i.pointer.hover_pos().is_some_and(|p| r.contains(p))
                    {
                        capture = !fly.locked;
                    }
                }
            });
            fly.capture(&ctx, capture);
        }
        let dt = if fly.last == 0. {
            0.
        } else {
            (now - fly.last) as f32
        };
        fly.last = now;
        fly.travel(held, look, dt, settings);
        let moving = before != (fly.eye, fly.pose);
        self.dirty |= moving;
        if moving || held.contains(&true) {
            ctx.request_repaint();
        }
        // Borrow the regular preview renderer, including animated media and quality limits.
        let old = (
            self.pose,
            self.seq.eye,
            self.seq.position,
            self.seq.roll,
            self.views.main,
        );
        self.pose = fly.pose;
        self.seq.eye = Some(fly.eye);
        self.seq.position = [0.; 2];
        self.seq.roll = 0.;
        self.views.main = false;
        self.draw_view(ui, r, Some(moving));
        (
            self.pose,
            self.seq.eye,
            self.seq.position,
            self.seq.roll,
            self.views.main,
        ) = old;
        let p = ui.painter_at(r);
        let center = r.center();
        for axis in [Vec2::X, Vec2::Y] {
            p.line_segment(
                [center - axis * 5., center + axis * 5.],
                Stroke::new(3., Color32::from_black_alpha(150)),
            );
            p.line_segment(
                [center - axis * 5., center + axis * 5.],
                Stroke::new(1., Color32::WHITE),
            );
        }
        let hint = if held[4] != held[5] {
            if held[4] {
                "Flying up"
            } else {
                "Flying down"
            }
        } else if phone {
            "Swipe to look  ·  Hold Up / Down to fly"
        } else if fly.locked {
            "Mouse look   ·   Esc to release"
        } else {
            "Drag to look   ·   Right-click for mouse look"
        };
        p.rect_filled(
            Rect::from_center_size(
                r.center_top() + Vec2::Y * 21.,
                Vec2::new(
                    if phone {
                        if held[4] != held[5] {
                            120.
                        } else {
                            268.
                        }
                    } else {
                        310.
                    },
                    26.,
                ),
            ),
            10.,
            Color32::from_black_alpha(160),
        );
        p.text(
            r.center_top() + Vec2::Y * 21.,
            Align2::CENTER_CENTER,
            hint,
            crate::theme::font_medium(13.),
            Color32::WHITE,
        );
        if phone {
            for ((pad, label), active) in buttons
                .into_iter()
                .zip(["W", "A", "S", "D", "Up", "Down"])
                .zip(held)
            {
                p.rect_filled(
                    pad,
                    10.,
                    if active {
                        Color32::from_rgb(0, 121, 98)
                    } else {
                        Color32::from_black_alpha(170)
                    },
                );
                p.rect_stroke(
                    pad,
                    10.,
                    Stroke::new(1., Color32::from_white_alpha(110)),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    pad.center(),
                    Align2::CENTER_CENTER,
                    label,
                    crate::theme::font_semibold(if label == "Down" { 12. } else { 16. }),
                    Color32::WHITE,
                );
            }
        }
        self.views.fly = Some(fly);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fly_back_saves_pose_at_current_frame_without_duplicate_keys() {
        let ctx = egui::Context::default();
        let mut st = Studio::camera_example(false);
        st.seq.frame = 0;
        st.record(true);
        st.seek(12);
        st.start_fly([0.1, 0.2, 1.], [0.; 3]);
        st.views.fly.as_mut().unwrap().pose = [-80., 25., 10.];
        st.finish_fly(&ctx).unwrap();
        assert!(st.views.fly.is_none());
        assert_eq!(st.seq.eye, Some([0.1, 0.2, 1.]));
        assert_eq!(st.pose, [-80., 25., 10.]);
        assert_eq!(st.seq.camera_keys.len(), 2);
        st.start_fly([0.2, 0.3, 1.], [0.; 3]);
        st.views.fly.as_mut().unwrap().pose = [-50., 42., 10.];
        st.finish_fly(&ctx).unwrap();
        assert_eq!(st.seq.camera_keys.len(), 2);
        assert_eq!(st.seq.camera_keys[1].pose.eye, Some([0.2, 0.3, 1.]));
        let keys = st.seq.camera_keys.clone();
        st.start_fly([0.2, 0.3, 1.], [-50., 42., 10.]);
        st.views.fly.as_mut().unwrap().eye[0] = f32::NAN;
        assert!(st.finish_fly(&ctx).is_err());
        assert!(st.views.fly.is_some());
        assert_eq!(st.seq.camera_keys, keys);
    }

    #[test]
    fn altitude_pads_keep_the_view_angle_even_when_dragged_outside() {
        let mut s = Studio::camera_example(false);
        s.start_fly([0., 0., 1.], [0.; 3]);
        let mut fly = s.views.fly.take().unwrap();
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(360., 620.));
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: TouchId(2),
            phase,
            pos,
            force: None,
        };
        for (idx, swap) in [(4, false), (5, true)] {
            let cfg = Controls {
                swap,
                invert: true,
                sensitivity_pct: 400,
                ..Controls::default()
            };
            let b = pads(r, cfg);
            fly.pose = [-57., 128., 85.];
            let pose = fly.pose;
            let eye = fly.eye;
            let mut held = [false; 6];
            let delta = fly.touch(
                &[
                    touch(TouchPhase::Start, b[idx].center()),
                    touch(TouchPhase::Move, r.center()),
                ],
                r,
                &b,
                &mut held,
            );
            assert!(held[idx]);
            assert_eq!(delta, Vec2::ZERO);
            fly.travel(held, delta, 0.05, cfg);
            assert_eq!(fly.pose, pose);
            assert_eq!([fly.eye[0], fly.eye[2]], [eye[0], eye[2]]);
            let expected = if idx == 4 { -1. } else { 1. };
            assert!((fly.eye[1] - eye[1] - expected * cfg.speed * 0.05).abs() < 1e-6);
            let mut released = [false; 6];
            fly.touch(&[touch(TouchPhase::End, r.center())], r, &b, &mut released);
            assert!(!released[idx]);
            let pos = b[idx].center();
            fly.touch(
                &[touch(TouchPhase::Start, pos), touch(TouchPhase::End, pos)],
                r,
                &b,
                &mut released,
            );
            assert!(released[idx]);
        }
    }

    #[test]
    fn sensitivity_only_scales_look() {
        let mut st = Studio::camera_example(false);
        st.start_fly([0., 0., 1.], [0.; 3]);
        let mut fly = st.views.fly.take().unwrap();
        for pct in [5, 25, 60, 100, 150, 400] {
            fly.pose = [0.; 3];
            let cfg = Controls {
                sensitivity_pct: pct,
                ..Controls::default()
            };
            fly.travel([false; 6], Vec2::new(100., 50.), 0.016, cfg);
            assert!((fly.pose[1] - 0.22 * f32::from(pct)).abs() < 1e-4);
            assert!((fly.pose[0] + 0.11 * f32::from(pct)).abs() < 1e-4);
            assert_eq!(fly.eye, [0., 0., 1.]);
        }
    }
    #[test]
    fn fly_controls_hold_move_look_and_release() {
        let mut s = Studio::camera_example(false);
        s.start_fly([0., 0., 1.], [0.; 3]);
        let mut fly = s.views.fly.take().unwrap();
        let cfg = Controls::default();
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 480.));
        let b = pads(r, cfg);
        assert!(b.iter().all(|rect| r.contains_rect(*rect)));
        assert!(pads(r, Controls { swap: true, ..cfg })[0].center().x > b[0].center().x);
        let touch = |id, phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: TouchId(id),
            phase,
            pos,
            force: None,
        };
        let mut held = [false; 6];
        let d = fly.touch(
            &[
                touch(1, TouchPhase::Start, b[0].center()),
                touch(2, TouchPhase::Start, r.center()),
                touch(2, TouchPhase::Move, r.center() + Vec2::new(20., 45.)),
            ],
            r,
            &b,
            &mut held,
        );
        assert!(held[0]);
        assert_eq!(fly.fingers[0].button, Some(0));
        assert_eq!(d, Vec2::new(20., 45.));
        fly.travel([true, false, false, false, false, false], d, 0.05, cfg);
        assert!(fly.eye[0] > 0. && fly.eye[1] > 0. && fly.eye[2] < 1.);
        fly.touch(
            &[
                touch(1, TouchPhase::Cancel, r.center()),
                touch(2, TouchPhase::End, r.center()),
            ],
            r,
            &b,
            &mut held,
        );
        assert!(fly.fingers.is_empty());
        fly.travel([false; 6], Vec2::Y * 1000., 0.05, cfg);
        assert_eq!(fly.pose[0], -90.);
        let v = FlightView::new(fly.eye, fly.pose, [0.; 2]);
        assert!((v.point(0., 0., 1.)[1] - fly.eye[1] - 1.).abs() < 1e-5);
        let mut world = s.model.at_time(0., false);
        let proj = v.apply(&mut world);
        let [x, y, z] = world[0].point(v.point(0.3, -0.25, 0.7));
        assert!((x * proj.zoom / (1. - proj.lens * z) - 0.3).abs() < 1e-5);
        assert!((y * proj.zoom / (1. - proj.lens * z) + 0.25).abs() < 1e-5);
    }
}
#[cfg(test)]
impl Studio {
    pub(crate) fn fly_example(phone: bool) -> Self {
        let mut st = Self::camera_example(false);
        st.phone = phone;
        st.model.camera_frame = Some(if phone { [1080, 1920] } else { [1920, 1080] });
        st.start_fly([0.35, -0.25, 0.9], [0.; 3]);
        st
    }
}
