//! Keep a draft separate from the project until Done. Orbit and zoom are
//! inspection controls; only Use view changes the animated composition pose.
use super::*;
use crate::state::EditorState;
use egui::{Align2, FontId, Sense, Stroke};
const AXES: [Color32; 3] = [
    Color32::from_rgb(255, 96, 97),
    Color32::from_rgb(72, 215, 138),
    Color32::from_rgb(78, 156, 255),
];
pub(super) const MAX_PARTS: usize = 256;
impl Model {
    fn end(&self, i: usize) -> usize {
        self.parts.get(i + 1).map_or(self.faces.len(), |p| p.start)
    }
    pub(super) fn centers(&mut self) -> Result<(), String> {
        if self.parts.len() > MAX_PARTS {
            return Err("Limit of 256 objects per scene".into());
        }
        for i in 0..self.parts.len() {
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            let end = self.end(i);
            let part = &mut self.parts[i];
            if end <= part.start {
                return Err("Empty mesh in scene".into());
            }
            for (face, _) in &self.faces[part.start..end] {
                for v in face {
                    for j in 0..3 {
                        lo[j] = lo[j].min(v[j]);
                        hi[j] = hi[j].max(v[j]);
                    }
                }
            }
            part.pivot = std::array::from_fn(|j| (lo[j] + hi[j]) * 0.5);
            if part.name.trim().is_empty() {
                part.name = format!("Object {}", i + 1);
            }
        }
        Ok(())
    }
    fn cube() -> Self {
        let mut m = Self::default();
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let quad = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]| {
                    let mut v = [0.; 3];
                    v[axis] = sign * 0.22;
                    v[(axis + 1) % 3] = x * 0.22;
                    v[(axis + 2) % 3] = y * 0.22;
                    v
                });
                for tri in [[0, 1, 2], [0, 2, 3]] {
                    m.faces.push((tri.map(|i| quad[i]), [190, 205, 230]));
                }
            }
        }
        m.parts.push(Part::new(0, "Cube"));
        m
    }
    fn valid_parts(&self) -> bool {
        self.parts.len() <= MAX_PARTS
            && self.parts.iter().enumerate().all(|(i, p)| {
                (i != 0 || p.start == 0) && p.start < self.end(i) && self.end(i) <= self.faces.len()
            })
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Move,
    Rotate,
    Scale,
    Material,
    Light,
    Text,
}
pub(crate) struct Studio {
    name: String,
    target: Option<String>,
    source: Option<Arc<Model>>,
    model: Model,
    view: Point,
    pose: Point,
    zoom: f32,
    pan: Vec2,
    ortho: bool,
    grid: bool,
    xray: bool,
    panel: bool,
    active: usize,
    tool: Tool,
    axis: Option<(usize, Vec2)>,
    text: String,
    depth: f32,
    texture: Option<egui::TextureHandle>,
    ids: Vec<u16>,
    dirty: bool,
    pub(crate) message: String,
}
pub(crate) fn edit(s: &mut EditorState) {
    let Some(layer) = s.selected() else { return };
    let Some(m) = layer.model.as_ref() else {
        return;
    };
    if !m.valid_parts() {
        s.status = Some("Invalid object table".into());
        return;
    }
    let mut studio = Studio::new(layer.name.clone(), (**m).clone());
    studio.target = Some(layer.id.clone());
    studio.source = Some(m.clone());
    studio.view = layer.orbit;
    studio.pose = layer.orbit;
    s.studio = Some(Box::new(studio));
    s.playing = false;
}
pub(crate) fn open_import(s: &mut EditorState, name: String, m: Model) {
    s.playing = false;
    if let Some(st) = s.studio.as_mut() {
        st.add(m);
    } else {
        s.studio = Some(Box::new(Studio::new(name, m)));
    }
}
pub(crate) fn menu(ui: &mut egui::Ui, s: &mut EditorState) {
    ui.spacing_mut().item_spacing.y = 5.;
    let w = ui.available_width();
    if ui
        .add_sized(
            [w, 34.],
            egui::Button::new(if s.media_browser.busy() {
                "Loading…"
            } else {
                "Import model"
            }),
        )
        .clicked()
    {
        s.media_browser.pick_model(ui.ctx());
    }
    ui.horizontal(|ui| {
        let size = [(w - ui.spacing().item_spacing.x) / 2., 34.];
        if ui.add_sized(size, egui::Button::new("3D Text")).clicked() {
            if let Ok(m) = lettering::make("ExoMotion", 0.16) {
                open_import(s, "3D Text".into(), m);
            }
        }
        if ui.add_sized(size, egui::Button::new("3D Scene")).clicked() {
            let st = Studio::new("3D Scene".into(), Model::cube());
            s.studio = Some(Box::new(st));
            s.playing = false;
        }
    });
    ui.small("BLEND · OBJ · FBX · GLB · glTF");
    ui.small("Roblox · RBXL · RBXLX · RBXM · RBXMX");
    if let Some(msg) = &s.status {
        ui.small(msg);
    }
}
pub(crate) fn workspace(ui: &mut egui::Ui, s: &mut EditorState) {
    let Some(mut st) = s.studio.take() else {
        return;
    };
    let ctx = ui.ctx().clone();
    let busy = s.media_browser.busy();
    let back = ctx
        .input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::BrowserBack))
        && !egui::Popup::is_any_open(&ctx)
        && !ctx.egui_wants_keyboard_input();
    let mut cancel = false;
    let mut done = false;
    let p = crate::theme::palette();
    ui.spacing_mut().interact_size.y = 31.;
    ui.painter().rect_filled(ui.max_rect(), 0., p.surface);
    ui.horizontal(|ui| {
        cancel = ui
            .add_enabled(
                !busy,
                egui::Button::new("Cancel").min_size(Vec2::new(52., 34.)),
            )
            .clicked();
        if ui.available_width() >= 278. {
            ui.strong("3D Scene");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            done = ui
                .add_enabled(
                    !busy,
                    egui::Button::new("Done").min_size(Vec2::new(52., 34.)),
                )
                .clicked();
            ui.menu_button("+ Add", |ui| {
                for label in ["Import model", "Cube", "3D Text"] {
                    if ui
                        .add_sized([124., 32.], egui::Button::new(label))
                        .clicked()
                    {
                        match label {
                            "Cube" => st.add(Model::cube()),
                            "3D Text" => {
                                if let Ok(m) = lettering::make("Text", 0.16) {
                                    st.add(m);
                                }
                            }
                            _ => s.media_browser.pick_model(&ctx),
                        }
                        ui.close();
                    }
                }
            });
            quality_button(ui);
        });
    });
    if (cancel || back) && !busy {
        return;
    }
    let area = ui.available_rect_before_wrap();
    if area.width() < 120. || area.height() < 100. {
        s.studio = Some(st);
        return;
    }
    let mut view = area;
    let mut panel = area;
    let wide = area.width() > 760.;
    if st.panel {
        if wide {
            panel.min.x = area.right() - 300.;
            view.max.x = panel.left();
        } else {
            panel.min.y = area.bottom()
                - (area.height() * 0.41)
                    .clamp(150., 267.)
                    .min(area.height() * 0.6);
            view.max.y = panel.top();
        }
    }
    ui.scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
        ui.set_clip_rect(view);
        st.viewport(ui, view);
    });
    if st.panel {
        ui.painter().rect_filled(panel, 0., p.panel);
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel.shrink(8.)), |ui| {
            ui.set_clip_rect(panel);
            if wide && panel.height() > 520. {
                st.outliner(ui, (panel.height() * 0.42).min(360.));
            }
            egui::ScrollArea::vertical()
                .id_salt("object-details")
                .show(ui, |ui| st.details(ui));
        });
    }
    if busy {
        st.message = "Loading model…".into();
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    } else if st.message == "Loading model…" {
        st.message.clear();
    }
    if done
        && st.model.parts[st.active]
            .text
            .as_ref()
            .is_some_and(|(t, d)| *t != st.text || *d != st.depth)
    {
        st.set_text();
        done = st.message.is_empty();
    }
    if done {
        if st.target.is_some()
            && !s.selected().is_some_and(|l| {
                st.target.as_ref() == Some(&l.id)
                    && l.model
                        .as_ref()
                        .zip(st.source.as_ref())
                        .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
            })
        {
            st.message = "Layer changed outside the scene. Cancel and reopen.".into();
        } else {
            let time = s.playhead_sec;
            let tolerance = 0.5 / s.fps();
            if st.target.is_none() {
                super::insert(s, &st.name, st.model);
            } else {
                s.record_history();
                s.selected_mut().unwrap().model = Some(Arc::new(st.model));
            }
            if let Some(l) = s.selected_mut() {
                if l.orbit != st.pose {
                    l.orbit = st.pose;
                    l.update_pose_keys(time, tolerance);
                }
            }
            s.dirty = true;
            s.preview_frames.invalidate();
            return;
        }
    }
    s.studio = Some(st);
}
impl Studio {
    fn new(name: String, mut model: Model) -> Self {
        if model.parts.is_empty() {
            model.parts.push(Part::new(0, &name));
        }
        let mut s = Self {
            name,
            target: None,
            source: None,
            model,
            view: [-16., 28., 20.],
            pose: [-16., 28., 20.],
            zoom: 1.,
            pan: Vec2::ZERO,
            ortho: false,
            grid: true,
            xray: false,
            panel: true,
            active: 0,
            tool: Tool::Move,
            axis: None,
            text: String::new(),
            depth: 0.16,
            texture: None,
            ids: vec![],
            dirty: true,
            message: String::new(),
        };
        s.select(0);
        s.message = std::mem::take(&mut s.model.import_note);
        s
    }
    fn select(&mut self, i: usize) {
        self.dirty |= self.active != i;
        self.active = i;
        self.message.clear();
        if let Some((text, d)) = &self.model.parts[i].text {
            self.text = text.clone();
            self.depth = *d;
            self.tool = Tool::Text;
        } else if self.tool == Tool::Text {
            self.tool = Tool::Move;
        }
    }
    fn add(&mut self, mut m: Model) {
        if self.model.faces.len() + m.faces.len() > MAX_TRIANGLES
            || self.model.parts.len() + m.parts.len() > MAX_PARTS
        {
            self.message = "Scene limit reached (256 objects or 20,000 triangles)".into();
            return;
        }
        let start = self.model.parts.len();
        for p in &mut m.parts {
            p.start += self.model.faces.len();
        }
        self.model.faces.extend(m.faces);
        self.model.parts.extend(m.parts);
        self.select(start);
        self.message = m.import_note;
        self.dirty = true;
    }
    fn remove(&mut self) {
        let i = self.active;
        let start = self.model.parts[i].start;
        let end = self.model.end(i);
        self.model.faces.drain(start..end);
        self.model.parts.remove(i);
        for p in &mut self.model.parts[i..] {
            p.start -= end - start;
        }
        self.select(i.min(self.model.parts.len() - 1));
        self.dirty = true;
    }
    fn set_text(&mut self) {
        match lettering::make(&self.text, self.depth) {
            Err(msg) => self.message = msg,
            Ok(m) => {
                let i = self.active;
                let start = self.model.parts[i].start;
                let end = self.model.end(i);
                let n = m.faces.len();
                if self.model.faces.len() - (end - start) + n > MAX_TRIANGLES {
                    self.message = "Text exceeds scene limit".into();
                    return;
                }
                self.model.faces.splice(start..end, m.faces);
                for p in &mut self.model.parts[i + 1..] {
                    p.start = p.start - (end - start) + n;
                }
                let part = &mut self.model.parts[i];
                part.name = self.text.clone();
                part.text = Some((self.text.clone(), self.depth));
                self.dirty = true;
                self.message.clear();
            }
        }
    }
    fn outliner(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.strong("Scene collection");
        let mut next = self.active;
        egui::ScrollArea::vertical()
            .id_salt("scene-outliner")
            .max_height(height)
            .show_rows(ui, 31., self.model.parts.len(), |ui, range| {
                for i in range {
                    let p = &mut self.model.parts[i];
                    ui.horizontal(|ui| {
                        let rgb = p.color.unwrap_or(self.model.faces[p.start].1);
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(12.), Sense::hover());
                        ui.painter()
                            .rect_filled(r, 3., Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                        if ui
                            .add_sized(
                                [ui.available_width() - 60., 27.],
                                egui::Button::selectable(i == self.active, &p.name).truncate(),
                            )
                            .clicked()
                        {
                            next = i;
                        }
                        if ui
                            .small_button(if p.hidden { "Show" } else { "Hide" })
                            .clicked()
                        {
                            p.hidden ^= true;
                            self.dirty = true;
                        }
                    });
                }
            });
        if next != self.active {
            self.select(next);
        }
        ui.separator();
    }
    fn fit_objects(&mut self) {
        // Fit all poses under orbit without baking transforms into source vertices.
        let mut radius = 0.0_f32;
        for (i, p) in self.model.parts.iter().enumerate() {
            if p.hidden {
                continue;
            }
            for (face, _) in &self.model.faces[p.start..self.model.end(i)] {
                for &vertex in face {
                    let [x, y, z] = p.point(vertex);
                    radius = radius.max(x * x + y * y + z * z);
                }
            }
        }
        if radius > 0. {
            let factor = 0.44 / radius.sqrt();
            for p in &mut self.model.parts {
                if p.hidden {
                    continue;
                }
                let center = p.center();
                for (j, c) in center.into_iter().enumerate() {
                    p.offset[j] = c * factor - p.pivot[j];
                    p.scale[j] = (p.scale[j] * factor).clamp(0.01, 5.);
                }
            }
            self.dirty = true;
        }
    }
    fn details(&mut self, ui: &mut egui::Ui) {
        let i = self.active;
        let mut pick = i;
        ui.horizontal(|ui| {
            ui.strong("Objects");
            let part = &self.model.parts[i];
            egui::ComboBox::from_id_salt("objects")
                .width(ui.available_width().min(205.) - 60.)
                .selected_text(format!("{}  {}", i + 1, part.name))
                .show_ui(ui, |ui| {
                    for (j, p) in self.model.parts.iter().enumerate() {
                        ui.selectable_value(&mut pick, j, format!("{}  {}", j + 1, p.name));
                    }
                });
            if ui
                .small_button(if self.model.parts[i].hidden {
                    "Show"
                } else {
                    "Hide"
                })
                .clicked()
            {
                self.model.parts[i].hidden ^= true;
                self.dirty = true;
            }
        });
        if i != pick {
            self.select(pick);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for (tool, name) in [
                (Tool::Move, "Move"),
                (Tool::Rotate, "Rotate"),
                (Tool::Scale, "Scale"),
                (Tool::Material, "Color"),
                (Tool::Light, "Light"),
                (Tool::Text, "Text"),
            ] {
                if tool != Tool::Text || self.model.parts[i].text.is_some() {
                    ui.selectable_value(&mut self.tool, tool, name);
                }
            }
        });
        ui.separator();
        if self.tool == Tool::Text {
            let typed = ui
                .add(
                    egui::TextEdit::singleline(&mut self.text)
                        .char_limit(32)
                        .desired_width(ui.available_width()),
                )
                .changed();
            let extruded = ui
                .add(egui::Slider::new(&mut self.depth, 0.02..=0.8).text("Depth"))
                .changed();
            if typed || extruded {
                self.set_text();
            }
        } else if self.tool == Tool::Light {
            let mut light = self.model.light.unwrap_or([-0.4, -0.6, 1.]);
            for (label, v) in ["Left / Right", "Up / Down", "Power"]
                .into_iter()
                .zip(&mut light)
            {
                let range = if label == "Power" {
                    0.0..=2.
                } else {
                    -1.0..=1.
                };
                if ui.add(egui::Slider::new(v, range).text(label)).changed() {
                    self.dirty = true;
                    self.model.light = Some(light);
                    break;
                }
            }
            if ui.button("Reset light").clicked() {
                self.model.light = None;
                self.dirty = true;
            }
        } else {
            let p = &mut self.model.parts[i];
            let previous = (p.angles, p.scale, p.offset, p.color);
            if self.tool == Tool::Material {
                let mut rgb = p.color.unwrap_or(self.model.faces[p.start].1);
                ui.horizontal(|ui| {
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        p.color = Some(rgb);
                    }
                    if ui.button("Original colors").clicked() {
                        p.color = None;
                    }
                });
            } else {
                let (v, range, step) = match self.tool {
                    Tool::Rotate => (&mut p.angles, -360.0..=360., 0.5),
                    Tool::Scale => (&mut p.scale, 0.01..=5., 0.01),
                    _ => (&mut p.offset, -1.0..=1., 0.002),
                };
                ui.columns(3, |cols| {
                    for j in 0..3 {
                        cols[j].horizontal(|ui| {
                            ui.colored_label(AXES[j], ["X", "Y", "Z"][j]);
                            ui.add(
                                egui::DragValue::new(&mut v[j])
                                    .range(range.clone())
                                    .speed(step)
                                    .max_decimals(3),
                            );
                        });
                    }
                });
                ui.label("Drag a handle or tap a number to type.");
                if ui.button("Reset transform").clicked() {
                    p.offset = [0.; 3];
                    p.angles = [0.; 3];
                    p.scale = [1.; 3];
                }
            }
            self.dirty |= previous != (p.angles, p.scale, p.offset, p.color);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Fit scene").clicked() {
                self.fit_objects();
            }
            ui.small(format!(
                "{} objects · {} triangles",
                self.model.parts.len(),
                self.model.faces.len()
            ));
            if self.model.parts.len() > 1 && ui.small_button("Delete object").clicked() {
                self.remove();
            }
        });
    }
    fn viewport(&mut self, ui: &mut egui::Ui, r: Rect) {
        let paint = ui.painter_at(r);
        paint.rect_filled(r, 0., Color32::from_rgb(23, 26, 34));
        let response = ui.interact(r, ui.scope_id().with("orbit"), Sense::click_and_drag());
        let mut proj = Projection::new(self.view, 1.);
        if self.ortho {
            proj.lens = 0.;
        }
        let size = Vec2::splat(r.width().min(r.height()) * self.zoom);
        let area = Rect::from_center_size(r.center() + self.pan, size);
        let screen = |p: Point| {
            let [x, y, z] = proj.rotate(p);
            area.center() + size * Vec2::new(x, y) / (1. - z * proj.lens).max(0.1)
        };
        if self.grid {
            for i in -12..=12 {
                let t = i as f32 / 10.;
                for k in [0, 2] {
                    let at = |v| screen(if k == 0 { [v, 0., t] } else { [t, 0., v] });
                    let color = if i == 0 {
                        AXES[k].gamma_multiply(0.55)
                    } else {
                        Color32::from_gray(50)
                    };
                    paint.line_segment([at(-1.2), at(1.2)], Stroke::new(0.7, color));
                }
            }
        }
        let moving = response.dragged() || ui.input(|i| i.multi_touch().is_some());
        let n = Preview3d::current(ui.ctx()).studio_side(
            (area.width() * ui.ctx().pixels_per_point()).ceil() as usize,
            moving,
        );
        if self.dirty || self.texture.as_ref().is_none_or(|t| t.resolution()[0] != n) {
            self.ids.clear();
            self.ids.resize(n * n, u16::MAX);
            let mut im = self.model.raster(proj, n, Some(&mut self.ids));
            // Mark visible silhouette pixels only in the editor texture.
            if self.model.parts.len() > 1 {
                let id = self.active as u16;
                let pixels = im.pixels_mut();
                for (i, &hit) in self.ids.iter().enumerate() {
                    if hit == id
                        && (i < n
                            || i + n >= n * n
                            || i % n == 0
                            || i % n == n - 1
                            || [i - 1, i + 1, i - n, i + n]
                                .iter()
                                .any(|&j| self.ids[j] != id))
                    {
                        pixels[i] = Color32::from_rgb(255, 182, 68);
                    }
                }
            }
            if let Some(tex) = &mut self.texture {
                tex.set(im, egui::TextureOptions::LINEAR);
            } else {
                self.texture = Some(ui.ctx().load_texture(
                    "scene",
                    im,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.dirty = false;
        }
        paint.image(
            self.texture.as_ref().unwrap().id(),
            area,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            Color32::WHITE.gamma_multiply(if self.xray { 0.32 } else { 1. }),
        );
        paint.rect_stroke(
            area,
            0.,
            Stroke::new(1., Color32::from_white_alpha(30)),
            egui::StrokeKind::Inside,
        );
        let part = &self.model.parts[self.active];
        let center = part.center();
        let origin = screen(center);
        let mut handles = Vec::with_capacity(3);
        let triad = Pos2::new(r.right() - 42., r.top() + 78.);
        for j in 0..3 {
            let mut axis = [0.; 3];
            axis[j] = if j == 1 { -1. } else { 1. };
            let [x, y, _] = proj.rotate(axis);
            let v = Vec2::new(x, y);
            let color = AXES[j];
            let end = triad + v * 27.;
            paint.line_segment([triad, end], Stroke::new(1.5, color));
            paint.circle_filled(end, 8., color);
            paint.text(
                end,
                Align2::CENTER_CENTER,
                ["X", "Y", "Z"][j],
                FontId::proportional(11.),
                Color32::BLACK,
            );
            if !part.hidden && matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale) {
                let dir = screen(std::array::from_fn(|k| center[k] + axis[k] * 0.05)) - origin;
                if dir.length() > 1.0 {
                    let tip = origin + dir.normalized() * 57.;
                    paint.line_segment([origin, tip], Stroke::new(2., color));
                    paint.circle_filled(tip, 9., color);
                    paint.text(
                        tip,
                        Align2::CENTER_CENTER,
                        ["X", "Y", "Z"][j],
                        FontId::proportional(12.),
                        Color32::BLACK,
                    );
                    handles.push((j, tip, dir.normalized()));
                }
            }
        }
        let (start, pinch, wheel) = ui.input(|i| {
            (
                i.pointer.press_origin(),
                i.zoom_delta(),
                i.smooth_scroll_delta.y,
            )
        });
        if response.hovered() || response.dragged() {
            self.zoom = (self.zoom * pinch * (wheel * 0.002).exp()).clamp(0.35, 3.);
            let shift = ui
                .input(|i| i.multi_touch().map(|t| t.translation_delta))
                .unwrap_or_else(|| {
                    if response.dragged_by(egui::PointerButton::Middle) {
                        response.drag_delta()
                    } else {
                        Vec2::ZERO
                    }
                });
            self.pan = (self.pan + shift).clamp(-r.size() * 0.5, r.size() * 0.5);
        }
        if response.drag_started() {
            self.axis = start.and_then(|pos| {
                handles
                    .iter()
                    .find(|(_, tip, _)| pos.distance(*tip) < 19.)
                    .map(|(j, _, dir)| (*j, *dir))
            });
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && ui.input(|i| i.multi_touch().is_none())
        {
            let delta = response.drag_delta();
            if let Some((j, dir)) = self.axis {
                let d = delta.dot(dir);
                let p = &mut self.model.parts[self.active];
                match self.tool {
                    Tool::Rotate => p.angles[j] = (p.angles[j] + d).clamp(-360., 360.),
                    Tool::Scale => p.scale[j] = (p.scale[j] + d / 80.).clamp(0.01, 5.),
                    _ => {
                        p.offset[j] = (p.offset[j]
                            + d / area.width() * if j == 1 { -1. } else { 1. })
                        .clamp(-1., 1.)
                    }
                }
            } else {
                self.view[0] = (self.view[0] - delta.y * 0.45).clamp(-90., 90.);
                self.view[1] = (self.view[1] + delta.x * 0.45 + 180.).rem_euclid(360.) - 180.;
            }
            self.dirty = true;
        }
        if response.clicked() {
            if let Some(pos) = response
                .interact_pointer_pos()
                .filter(|p| area.contains(*p))
            {
                let v = (pos - area.min) / area.size() * (n as f32);
                let id =
                    self.ids[(v.y as usize).min(n - 1) * n + (v.x as usize).min(n - 1)] as usize;
                if id < self.model.parts.len() {
                    self.select(id);
                }
            }
        }
        if self.xray {
            for (idx, p) in self.model.parts.iter().enumerate() {
                if p.hidden {
                    continue;
                }
                let end = self.model.end(idx);
                let Some(faces) = self.model.faces.get(p.start..end) else {
                    continue;
                };
                for (tri, _) in faces.iter().step_by((self.model.faces.len() / 1800).max(1)) {
                    let q = tri.map(|v| screen(p.point(v)));
                    for j in 0..3 {
                        paint.line_segment(
                            [q[j], q[(j + 1) % 3]],
                            Stroke::new(
                                0.6,
                                if idx == self.active {
                                    Color32::from_rgb(255, 182, 68)
                                } else {
                                    Color32::from_white_alpha(68)
                                },
                            ),
                        );
                    }
                }
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(7.)), |ui| {
            let old = (self.view, self.ortho);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                ui.menu_button(if self.ortho { "Ortho" } else { "Perspective" }, |ui| {
                    for (name, a, b) in [
                        ("Perspective", -16., 28.),
                        ("Front", 0., 0.),
                        ("Back", 0., 180.),
                        ("Left", 0., 90.),
                        ("Right", 0., -90.),
                        ("Top", -90., 0.),
                        ("Bottom", 90., 0.),
                    ] {
                        if ui.add_sized([105., 30.], egui::Button::new(name)).clicked() {
                            self.view = [a, b, 20.];
                            self.ortho = name != "Perspective";
                            ui.close();
                        }
                    }
                });
                if ui.button("Reset").clicked() {
                    self.view = self.pose;
                    self.ortho = false;
                    self.zoom = 1.;
                    self.pan = Vec2::ZERO;
                }
                // The viewport stays charcoal even when the inspector is light.
                for (value, name) in [(&mut self.grid, "Grid"), (&mut self.xray, "X-ray")] {
                    let (background, ink) = if *value {
                        (
                            Color32::from_rgb(33, 221, 174),
                            Color32::from_rgb(7, 35, 34),
                        )
                    } else {
                        (Color32::from_rgb(48, 55, 72), Color32::WHITE)
                    };
                    let label = egui::RichText::new(name).color(ink);
                    if ui
                        .add(egui::Button::selectable(*value, label).fill(background))
                        .clicked()
                    {
                        *value ^= true;
                    }
                }
                if ui
                    .button(if self.panel { "Hide panel" } else { "Panel" })
                    .clicked()
                {
                    self.panel ^= true;
                }
            });
            self.dirty |= old != (self.view, self.ortho);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    if ui.button("−").clicked() {
                        self.zoom = (self.zoom / 1.2).max(0.35);
                    }
                    if ui.button("+").clicked() {
                        self.zoom = (self.zoom * 1.2).min(3.);
                    }
                    if ui.button("Use view").clicked() {
                        self.pose = self.view;
                        self.ortho = false;
                        self.dirty = true;
                        self.message = "Angle set for the timeline".into();
                    }
                    ui.label(
                        egui::RichText::new(&self.model.parts[self.active].name)
                            .color(Color32::WHITE),
                    );
                });
                ui.label(
                    egui::RichText::new(if self.message.is_empty() {
                        "Drag to orbit · Tap an object to select"
                    } else {
                        &self.message
                    })
                    .size(12.)
                    .color(Color32::LIGHT_GRAY),
                );
            });
        });
        if self.dirty {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_texture_scales_in_preview_only() {
        use crate::playback::{Budget, Quality};
        let s = crate::export::effect_checks::fixture(640, 480, None);
        let m = std::sync::Arc::new(Model::cube());
        for (mode, live, n) in [
            (Quality::Auto, true, 256),
            (Quality::Full, true, 480),
            (Quality::Half, true, 240),
            (Quality::Quarter, true, 120),
            (Quality::Quarter, false, 480),
        ] {
            let ctx = egui::Context::default();
            let mut mode = mode;
            Preview3d::begin(&ctx, &mut mode, false);
            if live {
                ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::unique("interactive-filters"),
                        Budget {
                            pixels: 65536.,
                            taps: 4,
                        },
                    )
                });
            }
            let out = ctx.run_ui(Default::default(), |ui| {
                m.paint(
                    ui.painter(),
                    &s.layers[0],
                    egui::pos2(240., 240.),
                    egui::Vec2::splat(480.),
                    0.,
                )
            });
            assert!(
                out.textures_delta
                    .set
                    .iter()
                    .any(|(_, d)| d[0].image.resolution() == [n, n]),
                "{mode:?} live={live}"
            );
            out.drop_without_applying_deltas();
        }
    }
    #[test]
    fn studio_quality_resizes_color_and_picking_together() {
        use crate::playback::Quality;
        let ctx = egui::Context::default();
        let mut st = Studio::new("Cube".into(), Model::cube());
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(480.));
        for (mut mode, n) in [
            (Quality::Full, 480),
            (Quality::Half, 240),
            (Quality::Quarter, 120),
            (Quality::Auto, 480),
        ] {
            Preview3d::begin(&ctx, &mut mode, false);
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(r),
                    ..Default::default()
                },
                |ui| st.viewport(ui, r),
            );
            output.drop_without_applying_deltas();
            assert_eq!(st.texture.as_ref().unwrap().resolution(), [n, n]);
            assert_eq!(st.ids.len(), n * n);
            assert_eq!(st.ids[n * n / 2 + n / 2], 0);
        }
    }

    #[test]
    fn pick_frontmost_object_and_preserve_scene_edits() {
        let mut st = Studio::new("Parts".into(), Model::cube());
        st.add(Model::cube());
        st.model.parts[1].offset[2] = 0.15;
        st.model.parts[1].color = Some([220, 0, 0]);
        let mut ids = vec![u16::MAX; 128 * 128];
        let front = st
            .model
            .raster(Projection::new([0.; 3], 1.), 128, Some(&mut ids));
        let center = 64 * 128 + 64;
        assert_eq!(ids[center], 1);
        assert_eq!(front.pixels()[center].g(), 0);
        st.model.parts[1].hidden = true;
        let behind = st
            .model
            .raster(Projection::new([0.; 3], 1.), 128, Some(&mut ids));
        assert_eq!(ids[center], 0);
        assert!(behind.pixels()[center].g() > 0);
        st.remove();
        st.add(lettering::make("O", 0.18).unwrap());
        st.add(Model::cube());
        st.select(1);
        st.text = "Orbit".into();
        st.depth = 0.3;
        st.set_text();
        assert!(st.message.is_empty());
        assert_eq!(st.model.end(1), st.model.faces.len() - 12);
        st.model.parts[1].angles = [5., 30., 17.];
        st.model.parts[1].offset = [0., 0., 0.3];
        st.model.light = Some([0.3, 0.65, 1.1]);
        let saved = serde_json::to_vec(&st.model).unwrap();
        let copy: Model = serde_json::from_slice(&saved).unwrap();
        assert_eq!(copy.parts, st.model.parts);
        assert_eq!(
            copy.render(st.view, 128).pixels(),
            st.model.render(st.view, 128).pixels()
        );
        assert_ne!(copy.render(st.view, 128).pixels(), behind.pixels());
    }

    #[test]
    fn extruded_type_has_real_side_walls_and_open_counters() {
        let m = lettering::make("O", 0.24).unwrap();
        let front = m.render([0.; 3], 128);
        assert_eq!(front.pixels()[64 * 128 + 64].a(), 0);
        assert!(front.pixels().iter().filter(|p| p.a() > 0).count() > 500);
        let side = m.render([0., 90., 0.], 128);
        assert!(side.pixels().iter().filter(|p| p.a() > 0).count() > 150);
        let thick = lettering::make("O", 0.7)
            .unwrap()
            .render([0., 90., 0.], 128);
        assert!(
            thick.pixels().iter().filter(|p| p.a() > 0).count()
                > side.pixels().iter().filter(|p| p.a() > 0).count()
        );
    }
}
