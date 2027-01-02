//! Scene-local editing. History lives only for the lifetime of this draft.
use super::*;
use crate::{
    state::InspectorTab,
    theme,
    widgets::{self, Icon},
};
use std::{collections::VecDeque, path::PathBuf, sync::mpsc};

struct Snapshot {
    level: Option<usize>,
    style: Option<Arc<Layer>>,
    model: Model,
    active: usize,
    camera: bool,
    pose: Point,
    roll: f32,
    eye: Option<Point>,
    position: [f32; 2],
    keys: Vec<motion::Key>,
    camera_dirty: bool,
    marks: Vec<f32>,
}
impl Snapshot {
    fn capture(s: &Studio) -> Self {
        Self {
            level: s.kit.level,
            style: s.kit.style.clone(),
            model: s.model.clone(),
            active: s.active,
            camera: s.seq.camera,
            pose: s.pose,
            roll: s.seq.roll,
            eye: s.seq.eye,
            position: s.seq.position,
            keys: s.seq.camera_keys.clone(),
            camera_dirty: s.seq.camera_dirty,
            marks: s.seq.marks.clone(),
        }
    }
    fn changed(&mut self, s: &Studio) -> bool {
        // Ignore interpolated poses when the user only seeks.
        for (a, b) in self.model.parts.iter_mut().zip(&s.model.parts) {
            if !a.keys.is_empty() {
                a.set_pose(b.pose())
            }
        }
        self.style.as_ref().map(Arc::as_ptr) != s.kit.style.as_ref().map(Arc::as_ptr)
            || self.model.parts != s.model.parts
            || self.model.camera_frame != s.model.camera_frame
            || self.model.light != s.model.light
            || self.model.sky != s.model.sky
            || self.model.faces != s.model.faces
            || self.keys != s.seq.camera_keys
            || self.marks != s.seq.marks
            || (self.keys.is_empty()
                && (self.pose != s.pose
                    || self.roll != s.seq.roll
                    || self.eye != s.seq.eye
                    || self.position != s.seq.position))
    }
    fn bytes(&self) -> usize {
        self.model.faces.len() * std::mem::size_of::<Face>()
            + self
                .model
                .parts
                .iter()
                .map(|p| {
                    std::mem::size_of::<Part>()
                        + p.keys.len() * std::mem::size_of::<motion::Key>()
                        + p.face.as_ref().map_or(0, |x| x.len())
                        + p.surface.as_ref().map_or(0, |m| m.uri.len())
                        + p.imported
                            .iter()
                            .map(|r| {
                                r.uv.as_ref().map_or(0, |v| v.len() * 24)
                                    + r.normals.as_ref().map_or(0, |v| v.len() * 36)
                            })
                            .sum::<usize>()
                })
                .sum::<usize>()
            + self
                .model
                .textures
                .values()
                .map(|t| t.memory())
                .sum::<usize>()
            + self.keys.len() * std::mem::size_of::<motion::Key>()
            + self.marks.len() * 4
    }
}
#[derive(Default)]
pub(super) struct Kit {
    pub(super) level: Option<usize>,
    pub(super) selected: Vec<usize>,
    pub(super) selection_error: &'static str,
    pending: Option<Snapshot>,
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
    pub(super) font: crate::fonts::Picker,
    pub(super) page: &'static str,
    pub(super) rig: bool,
    pub(super) editor: Option<Box<EditorState>>,
    pub(super) style: Option<Arc<Layer>>,
    path: Vec<Pos2>,
    depth: f32,
    library_tab: usize,
    files: Option<Vec<PathBuf>>,
    name: String,
    only_group: bool,
    members_only: bool,
    job: Option<mpsc::Receiver<Result<Output, String>>>,
    notice: String,
}
enum Output {
    Files(Vec<PathBuf>),
    Load(Model),
    Saved(String),
}
fn action(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let p = theme::palette();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, 6., p.accent_soft);
    }
    let ink = if ui.is_enabled() {
        p.text
    } else {
        p.text_muted
    };
    widgets::paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(r.left_center() + Vec2::X * 18., Vec2::splat(18.)),
        if ui.is_enabled() { p.accent } else { ink },
    );
    ui.painter().text(
        r.left_center() + Vec2::X * 39.,
        Align2::LEFT_CENTER,
        label,
        theme::font_medium(14.),
        ink,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    resp
}
impl Studio {
    pub(super) fn kit_clean_for_mcp(&self)->bool{
        self.kit.level.is_none() && self.kit.style.is_none() && self.kit.pending.is_none()
            && self.kit.undo.is_empty() && self.kit.redo.is_empty()
            && self.kit.editor.is_none() && self.kit.job.is_none() && self.kit.page.is_empty()
            && !self.kit.font.busy()
    }
    pub(super) fn before_import(&mut self) {
        self.kit.pending = Some(Snapshot::capture(self));
    }
    pub(super) fn begin_input(&mut self, ctx: &egui::Context) {
        let (press, undo, redo) = ctx.input(|i| {
            (
                i.pointer.any_pressed()
                    || i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                        )
                    }),
                i.modifiers.command && i.key_pressed(egui::Key::Z),
                i.modifiers.command
                    && (i.key_pressed(egui::Key::Y)
                        || i.modifiers.shift && i.key_pressed(egui::Key::Z)),
            )
        });
        if (undo || redo)
            && self.kit.page.is_empty()
            && !self.entering()
            && !ctx.egui_wants_keyboard_input()
        {
            self.restore(redo);
            return;
        }
        if press && self.kit.pending.is_none() {
            self.kit.pending = Some(Snapshot::capture(self));
        }
    }
    pub(super) fn end_input(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if let Some(mut old) = self.kit.pending.take() {
            if old.changed(self) {
                self.kit.redo.clear();
                self.kit.undo.push_back(old);
                while self.kit.undo.len() > 1
                    && (self.kit.undo.len() > 32
                        || self.kit.undo.iter().map(Snapshot::bytes).sum::<usize>()
                            > 12 * 1024 * 1024)
                {
                    self.kit.undo.pop_front();
                }
            }
        }
    }
    pub(super) fn restore(&mut self, redo: bool) {
        let Some(old) = (if redo {
            self.kit.redo.pop_back()
        } else {
            self.kit.undo.pop_back()
        }) else {
            return;
        };
        self.kit.pending = None;
        let current = Snapshot::capture(self);
        if redo {
            self.kit.undo.push_back(current)
        } else {
            self.kit.redo.push_back(current)
        }
        self.kit.selected.clear();
        self.kit.level = old.level;
        self.kit.style = old.style;
        self.model = old.model;
        self.include_media();
        self.pose = old.pose;
        self.seq.roll = old.roll;
        self.seq.eye = old.eye;
        self.seq.position = old.position;
        self.seq.camera_keys = old.keys;
        self.seq.camera_dirty = old.camera_dirty;
        self.seq.marks = old.marks;
        self.seq.playing = None;
        self.seq.graph = false;
        if self.model.parts.is_empty() {
            self.clear_empty_view();
        } else {
            self.select(old.active);
        }
        self.track_reveal = true;
        self.seq.camera = old.camera;
        self.seq.camera_view = old.camera;
        self.seek(self.seq.frame);
    }
    pub(super) fn action_strip(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(3.);
            for (redo, label) in [(false, "Undo"), (true, "Redo")] {
                let enabled = if redo {
                    !self.kit.redo.is_empty()
                } else {
                    !self.kit.undo.is_empty()
                };
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(label)
                            .min_size(Vec2::new(48., 36.))
                            .frame(false),
                    )
                    .clicked()
                {
                    self.restore(redo);
                }
            }
            if self.kit.level.is_some()
                && ui
                    .add_sized([48., 36.], egui::Button::new("Back"))
                    .clicked()
            {
                self.leave_group();
            }
            if self.seq.camera {
                self.view_switch(ui);
                return;
            }
            if self.model.parts.is_empty() || self.entering() {
                return;
            }
            let group = self.model.parts[self.active].group;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(5.);
                let compact = ui.available_width() < if group { 182. } else { 80. };
                let delete = if compact {
                    widgets::icon_button(ui, Icon::Delete, false, "Delete")
                } else {
                    ui.add_sized(
                        [72., 36.],
                        egui::Button::new(egui::RichText::new("Delete").strong().color(p.danger))
                            .fill(p.danger.gamma_multiply(0.09))
                            .stroke(Stroke::NONE),
                    )
                };
                if delete
                    .on_hover_text(if group {
                        "Delete group and its contents"
                    } else {
                        "Delete selected object"
                    })
                    .clicked()
                {
                    self.delete_parts();
                    return;
                }
                if group
                    && ui
                        .add_sized(
                            [98., 36.],
                            egui::Button::new(
                                egui::RichText::new("Edit Group").strong().color(p.accent),
                            )
                            .fill(p.accent_soft),
                        )
                        .clicked()
                {
                    self.enter_group();
                    return;
                }
                if let Some(root) = self.kit.level {
                    if ui.available_width() >= 45. {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.model.parts[root].name).strong(),
                            )
                            .truncate(),
                        );
                    }
                }
            });
        });
    }
    pub(super) fn tools(&mut self, ui: &mut egui::Ui, s: &EditorState) {
        ui.menu_button("Tools", |ui| {
            ui.set_width(216.);
            ui.spacing_mut().item_spacing = Vec2::new(6., 2.);
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() - 75.).max(150.))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.small("OBJECTS");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // Keep the existing explicit, confirmed discard
                            // reachable even in a short mobile Tools popup.
                            // Back and Done retain the save behavior.
                            if ui.small_button("Discard draft…").clicked() {
                                self.discard_confirm = true;
                                ui.close();
                            }
                        });
                    });
                    if action(ui, Icon::Multi, "Select parts").clicked() {
                        self.toggle_part(self.active);
                        self.track_reveal = true;
                        ui.close();
                    }
                    for (name, icon) in [
                        (
                            if self.model.parts[self.active].group {
                                "Group settings"
                            } else {
                                "Link parts"
                            },
                            Icon::Group,
                        ),
                        ("3D Fonts", Icon::Text),
                        ("My Models", Icon::Layers),
                    ] {
                        let available =
                            name != "3D Fonts" || self.model.parts[self.active].text.is_some();
                        if ui
                            .add_enabled_ui(available, |ui| action(ui, icon, name))
                            .inner
                            .on_disabled_hover_text("Select a 3D text object first")
                            .clicked()
                        {
                            self.kit.page = name;
                            self.kit.members_only = self.model.parts[self.active].group;
                            ui.close();
                        }
                    }
                    ui.add_sized(
                        [208., 34.],
                        egui::Checkbox::new(&mut self.kit.rig, "Yellow joints"),
                    );
                    ui.separator();
                    ui.small("SCENE LAYER");
                    for (icon, name, tab) in [
                        (Icon::Effects, "Effects", InspectorTab::Effects),
                        (Icon::Blend, "Blending & Opacity", InspectorTab::Blending),
                        (Icon::ColorFill, "Color & Fill", InspectorTab::ColorFill),
                    ] {
                        if action(ui, icon, name).clicked() {
                            self.open_appearance(s, tab);
                            ui.close();
                        }
                    }
                });
        });
    }
    fn apply_face(&mut self, face: Option<Arc<String>>) {
        let old = std::mem::replace(&mut self.model.parts[self.active].face, face);
        self.set_text();
        if !self.message.is_empty() {
            self.model.parts[self.active].face = old;
        }
        self.kit.notice = self.message.clone();
    }
    pub(super) fn dialog(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        if let Some(result) = self.kit.font.take_selection() {
            match result.and_then(|f| {
                if let Some((_, data)) = f {
                    crate::fonts::check(&data)?;
                    use base64::Engine;
                    self.kit.pending = Some(Snapshot::capture(self));
                    self.apply_face(Some(Arc::new(
                        base64::engine::general_purpose::STANDARD.encode(data),
                    )));
                }
                Ok(())
            }) {
                Err(e) => self.kit.notice = e,
                Ok(()) => {}
            }
        }
        if let Some(rx) = &self.kit.job {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80))
                }
                result => {
                    self.kit.job = None;
                    match result.unwrap_or_else(|_| Err("Model worker stopped".into())) {
                        Ok(Output::Files(v)) => self.kit.files = Some(v),
                        Ok(Output::Load(m)) => {
                            self.kit.pending = Some(Snapshot::capture(self));
                            self.add(m);
                            self.kit.page = "";
                        }
                        Ok(Output::Saved(path)) => {
                            self.kit.files = None;
                            self.kit.notice = path;
                        }
                        Err(e) => {
                            self.kit.notice = e;
                            self.kit.files.get_or_insert_default();
                        }
                    }
                }
            }
        }
        let page = self.kit.page;
        if page.is_empty() {
            return;
        }
        let mut close = ctx
            .input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::BrowserBack))
            && !ctx.egui_wants_keyboard_input();
        let bounds = ui.available_rect_before_wrap().shrink(10.);
        let size = Vec2::new(bounds.width().min(520.), bounds.height().min(720.));
        let page_area = Rect::from_center_size(bounds.center(), size);
        ui.scope_builder(
            egui::UiBuilder::new().id_salt(page).max_rect(page_area),
            |ui| {
                ui.set_clip_rect(page_area);
                ui.spacing_mut().interact_size.y = 42.;
                ui.spacing_mut().item_spacing = Vec2::new(7., 8.);
                ui.horizontal(|ui| {
                    ui.heading(page);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close |= ui
                            .add_sized([72., 40.], egui::Button::new("Close"))
                            .clicked();
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(page)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match page {
                            "Link parts" | "Group settings" => self.group(ui),
                            "3D Fonts" => {
                                ui.small("TYPEFACE");
                                let current = self.model.parts[self.active].face.clone();
                                let selected = current
                                    .as_deref()
                                    .map(String::as_str)
                                    .unwrap_or("ExtraBold");
                                for (face, font) in [
                                    ("ExtraBold", theme::font_extrabold(17.)),
                                    ("Inter", theme::font_regular(17.)),
                                    ("Mono", theme::font_mono(17.)),
                                    ("Lora", theme::font_regular(17.)),
                                ] {
                                    if ui
                                        .add_sized(
                                            [ui.available_width(), 40.],
                                            egui::Button::new(egui::RichText::new(face).font(font))
                                                .selected(selected == face),
                                        )
                                        .clicked()
                                        && selected != face
                                    {
                                        self.apply_face(
                                            (face != "ExtraBold")
                                                .then(|| Arc::new(face.to_string())),
                                        );
                                    }
                                }
                                if !matches!(selected, "ExtraBold" | "Inter" | "Mono" | "Lora") {
                                    ui.strong("Imported font selected");
                                }
                                ui.separator();
                                if action(ui, Icon::Text, "Import TTF / OTF").clicked() {
                                    self.kit.font.open(ctx, String::new());
                                }
                            }
                            "Shapes & Draw" => self.draw_model(ui),
                            _ => self.library(ui),
                        }
                        if !self.kit.notice.is_empty() {
                            ui.label(&self.kit.notice);
                        }
                    });
            },
        );
        if close && !self.kit.font.busy() && self.kit.job.is_none() {
            self.kit.page = "";
            self.kit.notice.clear();
        }
    }
    fn group(&mut self, ui: &mut egui::Ui) {
        let root = self.active;
        if let Some(parent) = self.model.parts[root].parent.filter(|i| {
            self.model
                .parts
                .get(*i)
                .is_some_and(|p| p.owner == self.kit.level)
        }) {
            if ui
                .button(format!("Parent · {}", self.model.parts[parent].name))
                .clicked()
            {
                self.select(parent);
                return;
            }
        }
        let group_parent = self.kit.level;
        let p = &mut self.model.parts[root];
        if p.group {
            ui.add(
                egui::TextEdit::singleline(&mut p.name)
                    .char_limit(48)
                    .hint_text("Group name")
                    .desired_width(f32::INFINITY),
            );
        } else {
            ui.strong(&p.name);
        }
        ui.collapsing("Pivot & joints", |ui| {
            ui.checkbox(&mut self.kit.rig, "Show yellow joints");

            let mut pivot_new = p.pivot;
            self.dirty |= Self::axis_fields(ui, &mut pivot_new, -1.0..=1., 0.002);
            if pivot_new != p.pivot {
                p.move_pivot(pivot_new);
                self.kit.rig = true;
            }
        });
        let is_group = self.model.parts[root].group;
        if !is_group {
            self.ik_controls(ui);
            ui.checkbox(&mut self.kit.members_only, "Members only");
        }
        if action(
            ui,
            Icon::Save,
            if is_group {
                "Save group"
            } else {
                "Save assembly"
            },
        )
        .clicked()
        {
            self.kit.only_group = true;
            self.kit.library_tab = 2;
            self.kit.name = self.model.parts[root].name.clone();
            self.kit.page = "My Models";
        }
        if is_group {
            let count = self
                .model
                .parts
                .iter()
                .filter(|p| p.owner == Some(root))
                .count();
            ui.label(format!("{count} parts"));
            if action(ui, Icon::Group, "Edit Group").clicked() {
                self.enter_group();
                self.kit.page = "";
            }
            if action(ui, Icon::Layers, "Ungroup").clicked() {
                self.remove();
                self.kit.page = "";
            }
            ui.small("Ungroup keeps the parts and removes the group track and its keys.");
            return;
        }
        ui.separator();
        let count = self
            .model
            .parts
            .iter()
            .filter(|p| p.parent == Some(root) && p.owner == self.kit.level)
            .count();
        ui.strong(format!("Linked parts  ·  {count}"));
        ui.small("Check to link. Tap a name to edit its joints.");
        for i in 0..self.model.parts.len() {
            if self.model.parts[i].owner != self.kit.level || !can_link(&self.model.parts, root, i)
            {
                continue;
            }
            let p = &mut self.model.parts[i];
            let mut linked = p.parent == Some(root);
            if !linked && self.kit.members_only {
                continue;
            }
            let mut select = false;
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut linked, "").changed() {
                        p.parent = if linked { Some(root) } else { group_parent };
                        self.kit.rig = true;
                        self.dirty = true;
                    }
                    select = ui
                        .add_sized(
                            [ui.available_width(), 36.],
                            egui::Button::selectable(linked, &p.name).truncate(),
                        )
                        .clicked();
                });
            });
            if select {
                self.select(i);
                return;
            }
        }
    }
}
pub(super) fn can_link(parts: &[Part], root: usize, child: usize) -> bool {
    let mut next = Some(root);
    for _ in 0..parts.len() {
        let Some(i) = next else { return true };
        if i == child || i >= parts.len() {
            return false;
        }
        next = parts[i].parent;
    }
    next.is_none()
}
pub(super) fn extrude(path: &[Pos2], depth: f32, name: &str) -> Result<Model, String> {
    if !(3..=128).contains(&path.len()) {
        return Err("Draw at least three points".into());
    }
    let z = depth.clamp(0.01, 0.5) / 2.;
    let mut m = Model::default();
    let mut quad = |v: [Point; 4]| {
        for indices in [[0, 1, 2], [0, 2, 3]] {
            m.faces.push((indices.map(|i| v[i]), [173, 207, 238]));
        }
    };
    let mut filled = false;
    crate::shapes::strips(std::iter::once(path), |q| {
        filled = true;
        quad(q.map(|p| [p.x, p.y, z]));
        quad(q.map(|p| [p.x, p.y, -z]));
    });
    if !filled {
        return Err("Draw a wider outline".into());
    }
    for (a, b) in path.iter().zip(path.iter().cycle().skip(1)) {
        if a != b {
            quad([[a.x, a.y, z], [b.x, b.y, z], [b.x, b.y, -z], [a.x, a.y, -z]])
        }
    }
    m.normalize()?;
    m.parts.push(Part::new(0, name));
    m.centers()?;
    Ok(m)
}
impl Studio {
    fn draw_model(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.horizontal_wrapped(|ui| {
            for (name, n) in [
                ("Triangle", 3),
                ("Cylinder", 36),
                ("Hexagon", 6),
                ("Star", 10),
            ] {
                if ui.button(name).clicked() {
                    self.kit.path = (0..n)
                        .map(|i| {
                            let a = std::f32::consts::TAU * i as f32 / n as f32;
                            Pos2::new(0.5, 0.5)
                                + Vec2::new(a.sin(), -a.cos())
                                    * if n == 10 && i % 2 == 1 { 0.18 } else { 0.43 }
                        })
                        .collect();
                }
            }
        });
        ui.label("Tap corners or draw an outline. Ends join automatically.");
        let (r, res) = ui.allocate_exact_size(
            Vec2::splat(
                ui.available_width()
                    .min((ui.ctx().content_rect().height() * 0.72 - 245.).clamp(112., 270.)),
            ),
            Sense::click_and_drag(),
        );
        let paint = ui.painter();
        paint.rect_filled(r, 6., ui.visuals().extreme_bg_color);
        let path = &mut self.kit.path;
        if let Some(p) = res
            .interact_pointer_pos()
            .filter(|_| res.clicked() || res.dragged())
        {
            let point = (r.clamp(p) - r.min) / r.width();
            let p = Pos2::new(point.x, point.y);
            if path.len() < 128 && path.last().is_none_or(|a| a.distance(p) > 0.018) {
                path.push(p);
            }
        }
        for (a, b) in path.iter().zip(path.iter().cycle().skip(1)) {
            let at = |p: &Pos2| r.min + p.to_vec2() * r.width();
            paint.line_segment(
                [at(a), at(b)],
                Stroke::new(2., crate::theme::palette().mint),
            );
            paint.circle_filled(at(a), 2., ui.visuals().text_color());
        }
        if self.kit.depth == 0. {
            self.kit.depth = 0.16;
        }
        ui.add(egui::Slider::new(&mut self.kit.depth, 0.01..=0.5).text("Depth"));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Undo point").clicked() {
                self.kit.path.pop();
            }
            if ui.button("Clear").clicked() {
                self.kit.path.clear();
            }
            if ui.button("Extrude").clicked() {
                match extrude(&self.kit.path, self.kit.depth, "Sketch") {
                    Ok(m) => {
                        self.add(m);
                        self.kit.page = "";
                        self.kit.path.clear();
                    }
                    Err(e) => self.kit.notice = e,
                }
            }
        });
    }
    fn job(&mut self, f: impl FnOnce() -> Result<Output, String> + Send + 'static) {
        if self.kit.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.kit.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
    }
    fn library(&mut self, ui: &mut egui::Ui) {
        if self.kit.job.is_some() {
            ui.spinner();
            return;
        }
        let dir = crate::server::projects_dir().join("Models");
        if self.kit.files.is_none() {
            self.job(move || {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let mut paths: Vec<_> = std::fs::read_dir(dir)
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "exomodel"))
                    .collect();
                paths.sort();
                Ok(Output::Files(paths))
            });
            return;
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 14.) / 3.;
            for (idx, label) in ["Built-in", "Saved", "Save"].iter().enumerate() {
                if ui
                    .add_sized(
                        [w, 36.],
                        egui::Button::selectable(self.kit.library_tab == idx, *label),
                    )
                    .clicked()
                {
                    self.kit.library_tab = idx;
                    self.kit.notice.clear();
                }
            }
        });
        ui.separator();
        if self.kit.library_tab == 0 {
            ui.small("Add an editable copy to this scene.");
            if action(ui, Icon::Layers, "Cube").clicked() {
                self.add(Model::cube());
                self.kit.page = "";
            }
            if action(ui, Icon::Parent, "Character").clicked() {
                self.add(Model::figure());
                self.kit.page = "";
            }
            if action(ui, Icon::Group, "Character as group").clicked() {
                match Model::figure().as_group("Character") {
                    Ok(model) => {
                        self.add(model);
                        self.kit.page = "";
                    }
                    Err(error) => self.kit.notice = error,
                }
            }
            if action(ui, Icon::Drawing, "Shapes & Draw").clicked() {
                self.kit.page = "Shapes & Draw";
            }
            return;
        }
        if self.kit.library_tab == 2 {
            let Some(part) = self.model.parts.get(self.active) else {
                ui.label("Add an object before saving a model.");
                return;
            };
            ui.strong("Save model and animation");
            ui.horizontal(|ui| {
                let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                for (only, label) in [
                    (false, "Entire scene"),
                    (
                        true,
                        if part.group {
                            "Selected group"
                        } else {
                            "Part + children"
                        },
                    ),
                ] {
                    if ui
                        .add_sized(
                            [w, 44.],
                            egui::Button::selectable(self.kit.only_group == only, label),
                        )
                        .clicked()
                    {
                        self.kit.only_group = only;
                    }
                }
            });
            if self.kit.only_group {
                ui.add(egui::Label::new(format!("Saving {}", part.name)).truncate());
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.kit.name)
                    .desired_width(f32::INFINITY)
                    .hint_text("Model name")
                    .char_limit(48),
            );
            ui.vertical(|ui| {
                for (label, export) in [("Save to My Models", false), ("Save file", true)] {
                    let p = theme::palette();
                    let button = if export {
                        egui::Button::new(label)
                    } else {
                        egui::Button::new(egui::RichText::new(label).strong().color(p.ink))
                            .fill(p.mint)
                    };
                    if ui.add_sized([ui.available_width(), 46.], button).clicked() {
                        let name: String = self
                            .kit
                            .name
                            .chars()
                            .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
                            .collect();
                        let file = format!(
                            "{}.exomodel",
                            if name.trim().is_empty() {
                                "Model"
                            } else {
                                name.trim()
                            }
                        );
                        let model = if self.kit.only_group {
                            self.model.branch(self.active)
                        } else {
                            self.model.clone()
                        };
                        let path = dir.join(&file);
                        self.job(move || save(model, path, file, export));
                    }
                }
            });
            return;
        }
        if self.kit.files.as_ref().is_none_or(Vec::is_empty) {
            ui.label("No saved models yet.");
            ui.small("Use Save to keep a scene or group here.");
        } else {
            ui.small("Tap a model to add a copy.");
        }
        let mut load = None;
        for p in self.kit.files.iter().flatten() {
            if ui
                .add_sized(
                    [ui.available_width(), 38.],
                    egui::Button::new(p.file_stem().unwrap_or_default().to_string_lossy())
                        .truncate(),
                )
                .clicked()
            {
                load = Some(p.clone());
            }
        }
        if let Some(p) = load {
            self.job(move || super::super::load(&[p]).map(|(_, m)| Output::Load(m)));
        }
    }
}
impl Part {
    // Preserve the world-space mesh at every keyed pose when relocating
    // its hinge. For a new pivot q, local(q) must still map q to M(q).
    pub(super) fn move_pivot(&mut self, new: Point) {
        let old = self.pivot;
        let fix = |mut pose: motion::Pose| {
            let target = motion::Matrix::local(old, pose).point(new);
            pose.offset = std::array::from_fn(|i| target[i] - new[i]);
            pose
        };
        self.set_pose(fix(self.pose()));
        for k in &mut self.keys {
            k.pose = fix(k.pose);
        }
        self.pivot = new;
    }
}
impl Model {
    // Preserve draw order even when the parent occurs after its children.
    pub(super) fn branch(&self, root: usize) -> Self {
        let mut result = Model {
            light: self.light,
            look: self.look,
            sky: self.sky.clone(),
            practical: self.practical.clone(),
            finish: self.finish.clone(),
            import_normalization: self.import_normalization.clone(),
            ..Default::default()
        };
        let mut remap = vec![None; self.parts.len()];
        for (i, p) in self.parts.iter().enumerate() {
            let mut at = Some(i);
            for _ in 0..self.parts.len() {
                let Some(j) = at else { break };
                if j == root {
                    remap[i] = Some(result.parts.len());
                    let mut part = p.clone();
                    part.start = result.faces.len();
                    result
                        .faces
                        .extend_from_slice(&self.faces[p.start..self.end(i)]);
                    result.parts.push(part);
                    break;
                }
                at = self.parts.get(j).and_then(|p| {
                    if self.parts[root].group {
                        p.owner
                    } else {
                        p.parent
                    }
                });
            }
        }
        for part in &mut result.parts {
            part.owner = part.owner.and_then(|i| *remap.get(i)?);
            part.parent = part.parent.and_then(|i| *remap.get(i)?);
        }
        for key in result
            .parts
            .iter()
            .flat_map(|p| p.imported.iter().filter_map(|s| s.texture.as_ref()))
        {
            if let Some(t) = self.textures.get(key) {
                result.textures.insert(key.clone(), t.clone());
            }
        }
        result
    }
}
// Bound serialization as well as loading. Repeated copies of imported
// typefaces share an Arc in RAM but can expand considerably in JSON.
struct LimitedFile<'a>(&'a mut std::fs::File, usize);
impl std::io::Write for LimitedFile<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if b.len() > self.1 {
            return Err(std::io::Error::other("Model exceeds 64 MiB"));
        }
        let n = self.0.write(b)?;
        self.1 -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}
pub(crate) fn encode(model: &Model, file: &mut std::fs::File) -> Result<(), String> {
    use std::io::Write;
    let mut writer =
        std::io::BufWriter::new(LimitedFile(file, crate::spatial::import::MODEL_BYTES));
    serde_json::to_writer(&mut writer, model).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())
}
pub(crate) fn save_library(model: Model, path: PathBuf) -> Result<(), String> {
    save(model, path, String::new(), false).map(|_| ())
}
fn save(model: Model, path: PathBuf, file: String, export: bool) -> Result<Output, String> {
    #[cfg(not(target_os = "android"))]
    let path = if export {
        let Some(mut selected) = rfd::FileDialog::new().set_file_name(file).save_file() else {
            return Ok(Output::Saved(String::new()));
        };
        if !selected.extension().is_some_and(|e| e == "exomodel") {
            selected.set_extension("exomodel");
        }
        selected
    } else {
        path
    };
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid model path")?)
        .map_err(|e| e.to_string())?;
    encode(&model, temp.as_file_mut())?;
    drop(model);
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    decode(&std::fs::read(temp.path()).map_err(|e| e.to_string())?)?;
    #[cfg(target_os = "android")]
    if export {
        return crate::android::publish_export(temp.path(), &file)
            .map(|p| Output::Saved(p.display().to_string()));
    }
    temp.persist_noclobber(&path)
        .map_err(|e| format!("Choose a new filename. {e}"))?;
    Ok(Output::Saved(format!("Saved {}", path.display())))
}
pub(in crate::spatial) fn decode(bytes: &[u8]) -> Result<Model, String> {
    let m: Model = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if m.parts.is_empty()
        || !m.valid_parts()
        || m.parts.iter().enumerate().any(|(i, p)| {
            p.keys.len() > 4096
                || p.keys.windows(2).any(|pair| pair[0].time >= pair[1].time)
                || p.parent.is_some_and(|j| !can_link(&m.parts, j, i))
        })
    {
        return Err("Invalid mesh ranges or joint hierarchy".into());
    }
    Ok(m)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sketch_roundtrip_and_group_history() {
        let ctx = egui::Context::default();
        let mut s = Studio::new("Assembly".into(), Model::cube());
        s.kit.pending = Some(Snapshot::capture(&s));
        let tri = extrude(
            &[Pos2::ZERO, Pos2::new(1., 0.), Pos2::new(0., 1.)],
            0.2,
            "Flag",
        )
        .unwrap();
        assert!(tri.faces.len() >= 8);
        s.add(tri);
        s.model.parts[1].parent = Some(0);
        s.model.parts[1].angles[2] = 48.;
        s.record(true);
        s.end_input(&ctx);
        s.restore(false);
        assert_eq!(s.model.parts.len(), 1);
        s.restore(true);
        assert_eq!(s.model.parts[1].keys.len(), 1);
        let restored = decode(&serde_json::to_vec(&s.model).unwrap()).unwrap();
        assert_eq!(restored.parts, s.model.parts);
        s.model.parts[0].parent = Some(1);
        assert!(decode(&serde_json::to_vec(&s.model).unwrap()).is_err());
    }
    #[test]
    fn typeface_changes_actual_mesh_and_splits() {
        let m = lettering::make("XO", 0.2).unwrap();
        let other = lettering::with_face("XO", 0.2, false, Some("Mono")).unwrap();
        assert_ne!(m.faces, other.faces);
        let split = lettering::with_face("XO", 0.2, true, Some("Mono")).unwrap();
        assert_eq!(split.faces, other.faces);
        assert_eq!(split.parts.len(), 2);
    }
}
#[cfg(test)]
#[test]
fn scene_tint_and_pixel_effect_survive_export_reopen() {
    use crate::export::effect_checks::{fixture, render_state};
    let mut s = fixture(128, 128, None);
    s.layers.clear();
    super::super::insert(&mut s, "Cube", Model::cube());
    s.selected_mut().unwrap().color = [255, 0, 0, 255];
    let pixel = render_state(&mut s, 0)[(64, 64)].0;
    assert!(pixel[0] > 50 && pixel[1] < 5 && pixel[2] < 5, "{pixel:?}");
    assert!(crate::inspector::add_catalog_effect(&mut s, "invert"));
    let inv = render_state(&mut s, 0)[(64, 64)].0;
    assert!(inv[1] > 240 && inv[2] > 240 && inv[0] < 210, "{inv:?}");
}
#[cfg(test)]
#[test]
fn saved_group_remaps_links_keeps_animation_and_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Robot.exomodel");
    let mut s = Studio::new("Test".into(), Model::cube());
    s.add(Model::figure());
    s.select(2);
    s.record(true);
    s.seq.last = 60;
    s.seek(30);
    s.model.parts[2].angles[2] = 45.;
    s.record(false);
    let vertex = s.model.faces[s.model.parts[3].start].0[0];
    let before = s.model.transforms(None)[3].point(vertex);
    s.model.parts[2].move_pivot([0.12, -0.16, 0.]);
    let after = s.model.transforms(None)[3].point(vertex);
    for j in 0..3 {
        assert!((before[j] - after[j]).abs() < 1e-6);
    }
    let model = s.model.branch(2);
    assert_eq!(model.parts.len(), 2);
    assert_eq!(model.parts[0].parent, None);
    assert_eq!(model.parts[1].parent, Some(0));
    save(model.clone(), file.clone(), "Robot.exomodel".into(), false).unwrap();
    assert!(save(Model::cube(), file.clone(), "Robot.exomodel".into(), false).is_err());
    let (_, loaded) = super::super::load(&[file]).unwrap();
    assert_eq!(model.parts, loaded.parts);
    assert_eq!(model.faces, loaded.faces);
    s.seek(0);
    let i = s.model.parts.len();
    s.add(loaded);
    assert_eq!(s.model.parts[i + 1].parent, Some(i));
    assert_eq!(s.model.parts[i].angles[2], 0.);
    s.seek(30);
    assert_eq!(s.model.parts[i].angles[2], 45.);
    s.model.parts[i].hidden = true;
    assert!(!s.model.parts[2].hidden);
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
}
