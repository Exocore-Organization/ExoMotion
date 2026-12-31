//! The overview is an inspection view of the same shot. It never writes a key.
use super::*;

pub(super) struct Views {
    pub fly: Option<super::fly::Fly>,
    pub project: [u32; 2],
    pub custom: [u32; 2],
    pub main: bool,
    pub aim: bool,
    angle: [f32; 2],
    texture: Option<egui::TextureHandle>,
    invalidate: bool,
    size: Vec2,
}

impl Default for Views {
    fn default() -> Self {
        Self {
            fly: None,
            project: [1920, 1080],
            custom: [1920, 1080],
            main: false,
            aim: false,
            angle: [-41., -29.],
            texture: None,
            invalidate: true,
            size: Vec2::ZERO,
        }
    }
}

impl Views {
    pub fn release(&mut self) {
        self.texture = None;
    }
}

// The frame is the intersection of the camera rays with the target plane.
struct Frustum {
    eye: Point,
    frame: [Point; 4],
}
impl Studio {
    fn frustum(&self) -> Frustum {
        let corners = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
        let uv = self.model.camera_uv(self.seq.eye.is_some());
        let corners = corners.map(|[x, y]| [x * uv.width(), y * uv.height()]);
        if let Some(eye) = self.seq.eye {
            let view = FlightView::new(eye, self.pose, self.seq.position);
            return Frustum {
                eye: view.eye,
                frame: corners.map(|[u, v]| view.point(u * 0.5, v * 0.5, 0.42)),
            };
        }
        if let Some(shot) = &self.model.shot {
            let cam = shot.camera_at(shot.sample(self.seq.time()), self.pose, self.seq.position);
            let [eye, aim, _, right, up] = exomotion_raster::world::camera_axes(cam);
            let distance = (0..3)
                .map(|i| (eye[i] - aim[i]).powi(2))
                .sum::<f32>()
                .sqrt();
            let half = distance * (cam[6].clamp(15., 120.) * 0.5).to_radians().tan();
            let frame = corners.map(|[x, y]| {
                shot.inspection_point(
                    self.pose,
                    std::array::from_fn(|i| aim[i] + half * (right[i] * x - up[i] * y * 9. / 16.)),
                )
            });
            return Frustum {
                eye: shot.inspection_point(self.pose, eye),
                frame,
            };
        }
        let camera = Projection::new(self.pose, 1.);
        let [x, y] = self.seq.position;
        Frustum {
            eye: camera.inverse_rotate([x, y, 1. / camera.lens]),
            frame: corners.map(|[u, v]| {
                camera.inverse_rotate([x + 0.5 * u / camera.zoom, y + 0.5 * v / camera.zoom, 0.])
            }),
        }
    }

    pub(super) fn move_camera(&mut self, base: [f32; 2], delta: Vec2) {
        // Keep directions relative to the displayed shot even after a roll.
        let d = egui::emath::Rot2::from_angle(-self.seq.roll.to_radians()) * delta;
        let next = [
            (base[0] + d.x).clamp(-8., 8.),
            (base[1] + d.y).clamp(-8., 8.),
        ];
        if next != self.seq.position {
            self.seq.position = next;
            self.seq.camera_dirty = true;
            self.record(false);
        }
    }

    pub(super) fn camera_gesture(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let id = response.id.with("camera-gesture");
        type Start = (Pos2, Point, [f32; 2], [f32; 2]);
        if ui.input(|i| i.multi_touch().is_some()) {
            ui.data_mut(|d| d.remove::<Start>(id));
            return;
        }
        if response.drag_started() {
            if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                ui.data_mut(|d| {
                    d.insert_temp(id, (origin, self.pose, self.seq.position, self.views.angle))
                });
            }
        }
        if response.dragged() || response.drag_stopped() {
            if let (Some(pos), Some((start, pose, xy, angle))) = (
                response.interact_pointer_pos(),
                ui.data(|d| d.get_temp::<Start>(id)),
            ) {
                let delta = pos - start;
                if self.views.main {
                    self.views.angle = [
                        (angle[0] - delta.y * 0.4).clamp(-90., 90.),
                        angle[1] + delta.x * 0.4,
                    ];
                    self.views.invalidate = true;
                } else if self.views.aim {
                    let mut next = [pose[0] - delta.y * 0.25, pose[1] + delta.x * 0.25, pose[2]];
                    if self.seq.eye.is_some() {
                        next[0] = next[0].clamp(-90., 90.);
                    }
                    if self.pose != next {
                        self.pose = next;
                        self.seq.camera_dirty = true;
                        self.record(false);
                    }
                } else {
                    let side = response.rect.size().min_elem().max(1.);
                    self.move_camera(xy, delta / (side * Projection::new(pose, 1.).zoom.max(0.1)));
                }
            }
        }
        if response.drag_stopped() {
            ui.data_mut(|d| d.remove::<Start>(id));
        }
    }

    pub(super) fn view_switch(&mut self, ui: &mut egui::Ui) {
        let p = crate::theme::palette();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(4.);
            let w = ((ui.available_width() - 4.) * 0.5).min(106.);
            for (main, label) in [(true, "Main View"), (false, "Camera View")] {
                let selected = self.views.main == main;
                let button = egui::Button::new(
                    egui::RichText::new(label)
                        .strong()
                        .color(if selected { p.accent } else { p.text_muted })
                        .size(12.),
                )
                .fill(if selected { p.accent_soft } else { p.input_bg })
                .stroke(Stroke::NONE);
                if ui.add_sized([w, 36.], button).clicked() && !selected {
                    self.views.main = main;
                    if !main {
                        self.views.release();
                    }
                    self.dirty = true;
                }
            }
        });
    }

    pub(super) fn camera_image(&self, paint: &egui::Painter, area: Rect) {
        // Make the output boundary visible even for transparent areas of the model.
        paint.rect_filled(area, 0., Color32::from_rgb(30, 34, 44));
        let mut mesh = egui::Mesh::with_texture(self.texture.as_ref().unwrap().id());
        mesh.add_rect_with_uv(
            area,
            self.model.camera_uv(self.seq.eye.is_some()),
            Color32::WHITE,
        );
        mesh.rotate(
            egui::emath::Rot2::from_angle(self.seq.roll.to_radians()),
            area.center(),
        );
        paint.add(egui::Shape::mesh(mesh));
        paint.rect_stroke(
            area,
            0.,
            Stroke::new(1., Color32::from_white_alpha(57)),
            egui::StrokeKind::Inside,
        );
    }

    fn framing(&mut self, ui: &mut egui::Ui) {
        const SIZES: [(&str, [u32; 2]); 5] = [
            ("16:9", [1920, 1080]),
            ("9:16", [1080, 1920]),
            ("4:5", [1080, 1350]),
            ("1:1", [1080, 1080]),
            ("4:3", [1440, 1080]),
        ];
        let ratio = self.model.camera_aspect();
        let label = SIZES
            .iter()
            .find(|(_, [w, h])| (*w as f32 / *h as f32 - ratio).abs() < 0.001)
            .map_or("Size", |s| s.0);
        let response =
            Self::overlay(ui, label).on_hover_text("Camera frame and project resolution");
        egui::Popup::menu(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(244.);
                ui.strong("Project resolution");
                ui.label("Done resizes the project and fits this 3D layer to the frame.");
                let mut chosen = None;
                let [w, h] = self.views.project;
                if ui
                    .add_sized(
                        [242., 32.],
                        egui::Button::new(format!("Current project   {w} × {h}")),
                    )
                    .clicked()
                {
                    chosen = Some([w, h]);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    let p = crate::theme::palette();
                    for (name, [w, h]) in SIZES {
                        let (rect, button) =
                            ui.allocate_exact_size(Vec2::new(46., 66.), Sense::click());
                        let active = self.model.camera_frame == Some([w, h]);
                        let color = if active { p.accent } else { p.text };
                        let size = Vec2::new(w as f32, h as f32);
                        let frame = Rect::from_center_size(
                            rect.center() - Vec2::Y * 9.,
                            size * (36. / size.max_elem()),
                        );
                        ui.painter().rect_filled(
                            rect,
                            6.,
                            if active || button.hovered() {
                                p.accent_soft
                            } else {
                                p.input_bg
                            },
                        );
                        ui.painter().rect_stroke(
                            frame,
                            3.,
                            Stroke::new(1.5, color),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            rect.center_bottom() - Vec2::Y * 12.,
                            Align2::CENTER_CENTER,
                            name,
                            crate::theme::font_medium(12.),
                            color,
                        );
                        if button.on_hover_text(format!("{w} × {h}")).clicked() {
                            chosen = Some([w, h]);
                        }
                    }
                });
                ui.separator();
                ui.label("Custom width × height");
                ui.horizontal(|ui| {
                    for val in &mut self.views.custom {
                        ui.add_sized(
                            [72., 34.],
                            egui::DragValue::new(val).range(64..=4096).speed(2.),
                        );
                    }
                    let [w, h] = self.views.custom;
                    if ui
                        .add_enabled(
                            (64..=4096).contains(&w)
                                && (64..=4096).contains(&h)
                                && w.max(h) <= 16 * w.min(h)
                                && w % 2 == 0
                                && h % 2 == 0,
                            egui::Button::new("Apply").min_size(Vec2::new(65., 34.)),
                        )
                        .clicked()
                    {
                        chosen = Some([w, h]);
                    }
                });
                ui.small("Even dimensions · 64–4096 px · up to 16:1");
                if let Some(size) = chosen {
                    self.model.camera_frame = Some(size);
                    self.views.custom = size;
                    self.dirty = true;
                    ui.close();
                }
            });
    }

    pub(super) fn show_camera(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        area: Rect,
        pictures: &Pictures,
        refresh: bool,
        moving: bool,
    ) {
        let paint = ui.painter_at(r);
        let main = self.views.main;
        if main {
            self.overview(&paint, r, pictures, refresh, moving);
        } else {
            self.camera_image(&paint, area);
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(7.)), |ui| {
            ui.horizontal(|ui| {
                if Self::overlay(ui, "Objects").clicked() {
                    self.select(self.active);
                    self.dirty = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if Self::overlay(ui, "Fly").clicked() {
                        let f = self.frustum();
                        let aim = std::array::from_fn(|i| (f.frame[0][i] + f.frame[2][i]) * 0.5);
                        self.start_fly(f.eye, aim);
                        // Match the starting field of view even on a portrait crop.
                        if self.seq.eye.is_none() {
                            let length = |a: Point, b: Point| {
                                (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
                            };
                            let focal = length(aim, f.eye) * self.model.camera_uv(true).width()
                                / length(f.frame[0], f.frame[1]).max(1e-6);
                            if let Some(fly) = self.views.fly.as_mut() {
                                fly.match_focal(focal);
                            }
                        }
                    }
                    self.framing(ui);
                    if main && Self::overlay(ui, "Top").clicked() {
                        self.views.angle = [-90., 0.];
                        self.views.invalidate = true;
                    }
                });
            });
            if self.seq.playing.is_none() && !moving && r.height() > if main { 165. } else { 90. } {
                let hint = if main {
                    "Drag to orbit scene"
                } else if self.views.aim {
                    "Drag to aim camera"
                } else {
                    "Drag to move camera"
                };
                let center = r.center_bottom() - Vec2::Y * 17.;
                paint.rect_filled(
                    Rect::from_center_size(center, Vec2::new(148., 24.)),
                    8.,
                    Color32::from_black_alpha(150),
                );
                paint.text(
                    center,
                    Align2::CENTER_CENTER,
                    hint,
                    crate::theme::font_medium(12.),
                    Color32::LIGHT_GRAY,
                );
            }
        });
    }

    fn overview(
        &mut self,
        paint: &egui::Painter,
        r: Rect,
        pictures: &Pictures,
        refresh: bool,
        moving: bool,
    ) {
        let rig = self.frustum();
        let [tilt, turn] = self.views.angle;
        let mut proj = Projection::new([tilt, turn, 0.], 1.);
        proj.lens = 0.;
        let basis = proj;
        let point = |v| {
            let [x, y, _] = basis.rotate(v);
            Vec2::new(x, y)
        };
        let mut bounds = Rect::from_center_size(Pos2::ZERO, Vec2::splat(1.15));
        for v in rig.frame.into_iter().chain([rig.eye]) {
            bounds.extend_with(point(v).to_pos2());
        }
        let viewport = Rect::from_min_max(r.min + Vec2::new(10., 43.), r.max - Vec2::splat(10.));
        let side = r.size().max_elem();
        let scale = (viewport.size() / bounds.size()).min_elem().max(0.01) * 0.89;
        let center = viewport.center() - bounds.center().to_vec2() * scale;
        proj.zoom = scale / side;
        proj.raster_offset = (center - r.center()) / side;
        let screen = |v| center + point(v) * scale;
        let grid = Stroke::new(0.7, Color32::from_white_alpha(24));
        for i in -10..=10 {
            let x = i as f32 * 0.25;
            paint.line_segment([screen([x, 0., -2.5]), screen([x, 0., 2.5])], grid);
            paint.line_segment([screen([-2.5, 0., x]), screen([2.5, 0., x])], grid);
        }
        let n = Preview3d::current(paint.ctx())
            .studio_side((side * paint.ctx().pixels_per_point()) as usize, moving)
            .min(768);
        if refresh
            || self.views.size != r.size()
            || self.views.invalidate
            || self
                .views
                .texture
                .as_ref()
                .is_none_or(|t| t.resolution()[0] != n)
        {
            let image = self.model.raster_pictures(
                proj,
                n,
                None,
                &self.inspection_world(),
                None,
                pictures,
                self.seq.time(),
            );
            if let Some(t) = &mut self.views.texture {
                t.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.views.texture = Some(paint.ctx().load_texture(
                    "camera-overview",
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.views.size = r.size();
            self.views.invalidate = false;
        }
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
        paint.image(
            self.views.texture.as_ref().unwrap().id(),
            Rect::from_center_size(r.center(), Vec2::splat(side)),
            uv,
            Color32::WHITE,
        );
        let eye = screen(rig.eye);
        let corners = rig.frame.map(screen);
        let teal = Color32::from_rgb(76, 231, 216);
        let line = Stroke::new(1.25, teal);
        for i in 0..4 {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            paint.add(egui::Shape::convex_polygon(
                vec![eye, a, b],
                Color32::from_rgba_unmultiplied(58, 231, 212, 12),
                Stroke::NONE,
            ));
            paint.line_segment([eye, a], Stroke::new(1., teal.gamma_multiply(0.65)));
            paint.line_segment([a, b], line);
        }
        let icon = Rect::from_center_size(eye, Vec2::splat(25.));
        paint.circle_filled(eye, 15., Color32::from_rgb(12, 40, 48));
        crate::widgets::paint_icon(paint, crate::widgets::Icon::Camera, icon.shrink(3.), teal);

        // Reuse the actual camera texture, including animation, roll and media.
        let ratio = self.model.camera_aspect();
        let mut width = (r.width() * 0.29)
            .min(210.)
            .min((r.height() - 54.).max(32.) * 0.54 * ratio);
        let room = eye.y - r.top() - 88.;
        if eye.x < r.left() + width + 26. && room > 56. {
            width = width.min(room * ratio);
        }
        let height = width / ratio;
        let mut inset = Rect::from_min_size(r.min + Vec2::new(9., 49.), Vec2::new(width, height));
        if inset.expand2(Vec2::new(18., 32.)).contains(eye) {
            inset = inset.translate(Vec2::X * (r.width() - width - 18.));
        }
        paint.rect_filled(inset, 4., Color32::from_rgb(20, 22, 28));
        self.camera_image(&paint.with_clip_rect(inset.intersect(r)), inset);
        let gold = Color32::from_rgb(255, 190, 101);
        paint.rect_stroke(inset, 4., Stroke::new(1.4, gold), egui::StrokeKind::Outside);
        if inset.bottom() + 16. < r.bottom() {
            paint.text(
                inset.center_bottom() + Vec2::Y * 2.,
                Align2::CENTER_TOP,
                "Camera",
                crate::theme::font_medium(11.),
                gold,
            );
        }
    }
}

#[cfg(test)]
impl Studio {
    pub(crate) fn camera_example(main: bool) -> Self {
        let mut st = Self::new("Cube".into(), Model::cube());
        st.select_camera();
        st.views.main = main;
        st
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frustum_matches_camera_for_every_corner_and_eye() {
        let mut st = Studio::camera_example(true);
        st.seq.position = [0.12, -0.15];
        st.pose = [-30., 40., -60.];
        let f = st.frustum();
        let camera = Projection::new(st.pose, 1.).translated(st.seq.position);
        let [x, y, z] = camera.rotate(f.eye);
        assert!(x.abs() + y.abs() < 1e-5 && (z * camera.lens - 1.).abs() < 1e-5);
        for (corner, [u, v]) in
            f.frame
                .into_iter()
                .zip([[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]])
        {
            let [x, y, z] = camera.rotate(corner);
            assert!((x * camera.zoom - u).abs() + (y * camera.zoom - v).abs() + z.abs() < 1e-5);
        }
    }
}
