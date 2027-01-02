//! Keep a draft separate from the project until Back or Done saves it. Orbit and zoom are
//! inspection controls. The camera track stores the rendered pose.
use super::*;
mod adjust;
mod appearance;
pub(crate) mod bridge;
mod camera;
mod camera_track;
mod compact;
mod fly;
pub(crate) use fly::Controls as FlyControls;
mod groups;
pub(super) mod kit;
mod lanes;
mod rig;
mod sequence;
use crate::state::EditorState;
use egui::{Align2, FontId, Sense, Stroke};
use sequence::Sequence;
const AXES: [Color32; 3] = [
    Color32::from_rgb(255, 96, 97),
    Color32::from_rgb(72, 215, 138),
    Color32::from_rgb(78, 156, 255),
];
pub(super) const MAX_PARTS: usize = 256;
impl Model {
    pub(super) fn end(&self, i: usize) -> usize {
        self.parts.get(i + 1).map_or(self.faces.len(), |p| p.start)
    }
    pub(super) fn centers(&mut self) -> Result<(), String> {
        if self.parts.len() > MAX_PARTS {
            return Err("Limit of 256 objects per scene".into());
        }
        let authored_origins = std::mem::take(&mut self.imported_node_pivots);
        let mut fallback_count = 0;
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
            // Very remote authored origins can lose floating-point precision
            // and are outside the normal Studio pivot-edit range.
            let authored = authored_origins
                .get(i)
                .copied()
                .filter(|p| p.iter().all(|x| x.abs() <= MAX_AUTHORED_VERTEX));
            if authored.is_none() && i < authored_origins.len() {
                fallback_count += 1;
            }
            part.pivot = authored.unwrap_or_else(|| std::array::from_fn(|j| (lo[j] + hi[j]) * 0.5));
            if part.name.trim().is_empty() {
                part.name = format!("Object {}", i + 1);
            }
        }
        if fallback_count != 0 {
            self.import_note.push_str(&format!(
                " {fallback_count} remote node origins were replaced with mesh centers; inspect their pivots before animating."
            ));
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
                if let Some(owner) = p.owner {
                    if !self.parts.get(owner).is_some_and(|group| group.group)
                        || !self.members_path(i).any(|j| self.parts[j].owner.is_none())
                    {
                        return false;
                    }
                }
                (i != 0 || p.start == 0)
                    && (if p.group {
                        p.start == self.end(i)
                    } else {
                        p.start < self.end(i)
                    })
                    && self.end(i) <= self.faces.len()
                    && (p.imported.is_empty()
                        || (p.imported.iter().try_fold(0usize, |next, r| {
                            (r.start == next && r.valid(self.end(i) - p.start, &self.textures))
                                .then(|| next + r.count)
                        }) == Some(self.end(i) - p.start)))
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
    Sky,
    Text,
}
pub(crate) struct Studio {
    pictures: crate::media::planes::Pool,
    kit: kit::Kit,
    seq: Sequence,
    lanes: lanes::Lanes,
    name: String,
    target: Option<String>,
    source: Option<Arc<Model>>,
    // Baseline of the saved scene as actually opened in Studio. This is
    // independent of the dirty flag used to invalidate the preview texture.
    mcp_base: Option<(Model, Vec<f32>, Vec<super::motion::Key>, Point, f32, Option<Point>, [f32;2])>,
    mcp_hold: bool,
    model: Model,
    view: Point,
    pose: Point,
    zoom: f32,
    pan: Vec2,
    focus_point: Option<Point>,
    ortho: bool,
    grid: bool,
    xray: bool,
    panel: bool,
    compact: bool,
    phone: bool,
    folded: bool,
    search: String,
    track_reveal: bool,
    active: usize,
    tool: Tool,
    adjust: adjust::Adjust,
    views: camera::Views,
    axis: Option<(usize, Vec2)>,
    joint_drag: Option<usize>,
    text: String,
    depth: f32,
    texture: Option<egui::TextureHandle>,
    window: Option<(f32, Vec2)>,
    ids: Vec<u16>,
    dirty: bool,
    pub(crate) message: String,
    close_error: Option<String>,
    discard_confirm: bool,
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
    studio.initialize(s);
    studio.mcp_base=Some((studio.model.clone(),studio.seq.marks.clone(),studio.seq.camera_keys.clone(),studio.pose,studio.seq.roll,studio.seq.eye,studio.seq.position));
    s.studio = Some(Box::new(studio));
    s.playing = false;
}
pub(crate) fn open_import(s: &mut EditorState, name: String, m: Model) {
    s.playing = false;
    if let Some(st) = s.studio.as_mut() {
        st.before_import();
        let mut m = m;
        // Place additional pictures in front of existing geometry.
        if !st.model.parts.is_empty()
            && m.parts.len() == 1
            && m.parts[0].surface.is_some()
            && st.kit.level.is_none()
        {
            let n = st.model.surfaces().count();
            m.parts[0].offset[2] = 0.27 + n as f32 * 0.01;
        }
        let grouped = m.parts.iter().any(|p| p.group);
        st.add(m);
        st.kit.rig |= grouped;
    } else {
        let mut st = Studio::new(name, m);
        st.initialize(s);
        s.studio = Some(Box::new(st));
    }
}
/// Exercise the exact native 3D Character action in screenshot/commit QA.
#[cfg(test)]
pub(crate) fn qa_open_character(s: &mut EditorState) {
    open_import(s, "Character".into(), Model::figure());
}

pub(crate) fn menu(ui: &mut egui::Ui, s: &mut EditorState) {
    ui.spacing_mut().item_spacing.y = 5.;
    let w = ui.available_width();
    ui.horizontal(|ui| {
        let size = [(w - ui.spacing().item_spacing.x) / 2., 34.];
        if ui.add_sized(size, egui::Button::new("3D Text")).clicked() {
            if let Ok(m) = lettering::make("ExoMotion", 0.16) {
                open_import(s, "3D Text".into(), m);
            }
        }
        if ui.add_sized(size, egui::Button::new("3D Scene")).clicked() {
            let mut st = Studio::new("3D Scene".into(), Model::default());
            st.initialize(s);
            s.studio = Some(Box::new(st));
            s.playing = false;
        }
    });
    if ui
        .add_sized([w, 32.], egui::Button::new("3D Character"))
        .clicked()
    {
        open_import(s, "Character".into(), Model::figure());
    }
    if ui
        .add_sized([w, 32.], egui::Button::new("3D Character as group"))
        .clicked()
    {
        match Model::figure().as_group("Character") {
            Ok(model) => open_import(s, "Character".into(), model),
            Err(error) => s.status = Some(error),
        }
    }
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
    if ui
        .add_sized([w, 34.], egui::Button::new("Import model as group"))
        .on_hover_text("One editable group track, with all original joints and body parts")
        .clicked()
    {
        s.media_browser.pick_model_grouped(ui.ctx());
    }
    if ui
        .add_sized([w, 34.], egui::Button::new("Template Packs"))
        .clicked()
    {
        s.media_browser.reset_template_packs();
        let mut st = Studio::new("3D Scene".into(), Model::default());
        st.initialize(s);
        st.kit.page = "Template Packs";
        s.studio = Some(Box::new(st));
        s.playing = false;
    }
    if ui
        .add_sized([w, 34.], egui::Button::new("Media in 3D"))
        .on_hover_text("Start with a photo, animated GIF or silent MP4 picture")
        .clicked()
    {
        s.playing = false;
        s.media_browser.pick_scene_media(ui.ctx(), 0.);
    }
    ui.small("BLEND · OBJ · FBX · GLB · glTF");
    ui.small("Roblox · RBXL · RBXLX · RBXM · RBXMX");
    if let Some(msg) = &s.status {
        ui.small(msg);
    }
}
pub(crate) fn workspace(ui: &mut egui::Ui, s: &mut EditorState, controls: &mut FlyControls) {
    let Some(mut st) = s.studio.take() else {
        return;
    };
    let ctx = ui.ctx().clone();
    crate::server::pet::set_studio_view(&ctx, None);
    // Close requests are not permission to silently lose a Studio draft.
    // The main editor's normal dirty-project save/exit pipeline runs after this.
    if ctx.input(|i| i.viewport().close_requested()) {
        let pending_tool = !st.kit.page.is_empty()
            || st.kit.editor.is_some()
            || st.entering()
            || st.discard_confirm
            || st.close_error.is_some();
        let busy = s.media_browser.busy() || st.kit.font.busy();
        let result = if pending_tool || busy {
            Err(
                "Finish the current 3D tool or import before closing. Your draft is still open."
                    .into(),
            )
        } else {
            st.finish_fly(&ctx).and_then(|()| st.commit_to_main(s))
        };
        match result {
            Ok(()) => return,
            Err(error) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                st.close_error = Some(error);
            }
        }
    }
    if st.close_error.is_some() || st.discard_confirm {
        if st.close_modal(&ctx) {
            return;
        }
        s.studio = Some(st);
        return;
    }
    if st.views.fly.is_some() {
        st.fly_ui(ui, controls);
        s.studio = Some(st);
        return;
    }
    let busy = s.media_browser.busy() || st.kit.font.busy();
    if st.kit.editor.is_none() {
        st.begin_input(&ctx);
    }
    let back = st.kit.page.is_empty()
        && !st.entering()
        && ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::BrowserBack))
        && !egui::Popup::is_any_open(&ctx)
        && !ctx.egui_wants_keyboard_input();
    let mut close = false;
    let mut done = false;
    let p = crate::theme::palette();
    st.compact = ui.available_width() <= 760. || ui.available_height() < 520.;
    // Include mobile-width preview windows as well as phones in landscape.
    st.phone = crate::app::is_mobile_layout(ctx.content_rect().width())
        || (st.compact
            && matches!(
                ctx.os(),
                egui::os::OperatingSystem::Android | egui::os::OperatingSystem::IOS
            ));
    ui.spacing_mut().interact_size.y = 31.;
    if st.compact {
        ui.spacing_mut().item_spacing = Vec2::new(5., 4.);
        ui.spacing_mut().button_padding = Vec2::new(7., 5.);
    }
    ui.painter().rect_filled(ui.max_rect(), 0., p.surface);
    let inset = if st.compact { 6. } else { 0. };
    ui.add_space(inset);
    if st.kit.editor.is_some() {
        st.appearance(ui, s, back);
        s.studio = Some(st);
        return;
    }
    if st.kit.page == "Template Packs" {
        st.seq.playing = None;
        if !busy
            && ctx.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::BrowserBack)
            })
            && !ctx.egui_wants_keyboard_input()
        {
            st.kit.page = "";
        }
        ui.painter().rect_filled(ui.max_rect(), 0., p.outer);
        let chosen = egui::Frame::new()
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new("‹ Studio")
                                .min_size(Vec2::new(75., 38.))
                                .corner_radius(9),
                        )
                        .clicked()
                    {
                        st.kit.page = "";
                    }
                    ui.label(
                        egui::RichText::new("Template resources")
                            .font(crate::theme::font_bold(19.))
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("3D")
                                .font(crate::theme::font_mono_semibold(11.))
                                .color(p.accent),
                        );
                    });
                });
                ui.add_space(7.);
                ui.separator();
                ui.add_space(8.);
                if st.kit.page.is_empty() {
                    return false;
                }
                s.media_browser.template_packs(ui, Some(st.seq.time()))
            })
            .inner;
        if chosen {
            st.kit.page = "";
        }
        st.end_input(&ctx);
        s.studio = Some(st);
        return;
    }
    if !st.kit.page.is_empty() {
        st.seq.playing = None;
        st.dialog(ui);
        st.end_input(&ctx);
        s.studio = Some(st);
        return;
    }
    let multi = !st.kit.selected.is_empty();
    if multi {
        if back {
            st.kit.selected.clear();
        }
        st.selection_bar(ui);
    } else {
        ui.horizontal(|ui| {
            ui.add_space(inset);
            close = ui
                .add_enabled(
                    !busy,
                    egui::Button::new("‹ Back").min_size(Vec2::new(52., 34.)),
                )
                .on_hover_text("Save scene and return to timeline")
                .clicked();
            if !st.model.parts.is_empty() {
                st.tools(ui, s);
            }
            if ui.available_width() >= 410. {
                ui.strong("3D Scene");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(inset);
                done = ui
                    .add_enabled(
                        !busy && !st.model.parts.is_empty(),
                        if st.compact {
                            egui::Button::new(egui::RichText::new("Done").strong().color(p.ink))
                                .fill(p.mint)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(58., 36.))
                        } else {
                            egui::Button::new("Done").min_size(Vec2::new(52., 34.))
                        },
                    )
                    .clicked();
                ui.menu_button("+ Add", |ui| {
                    for label in [
                        "Media",
                        "Import model",
                        "Import model as group",
                        "Cube",
                        "3D Text",
                        "Character",
                        "Character as group",
                        "Shapes & Draw",
                        "My Models",
                        "Template Packs",
                    ] {
                        if ui
                            .add_sized([124., 32.], egui::Button::new(label))
                            .clicked()
                        {
                            match label {
                                "Media" => {
                                    st.seq.playing = None;
                                    s.media_browser.pick_scene_media(&ctx, st.seq.time());
                                }
                                "Template Packs" => {
                                    s.media_browser.reset_template_packs();
                                    st.kit.page = label;
                                }
                                "Shapes & Draw" | "My Models" => st.kit.page = label,
                                "Cube" => st.add(Model::cube()),
                                "Character" => st.add(Model::figure()),
                                "Character as group" => match Model::figure().as_group("Character")
                                {
                                    Ok(model) => st.add(model),
                                    Err(error) => st.message = error,
                                },
                                "Import model as group" => s.media_browser.pick_model_grouped(&ctx),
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
    }
    if back && !multi && !busy && st.kit.level.is_some() {
        st.leave_group();
        s.studio = Some(st);
        return;
    }
    if (close || done || (back && !multi)) && !busy {
        st.end_input(&ctx);
        match st.commit_to_main(s) {
            Ok(()) => return,
            Err(error) => st.close_error = Some(error),
        }
        ctx.request_repaint();
        s.studio = Some(st);
        return;
    }
    if !multi {
        st.action_strip(ui);
    }
    if st.model.parts.is_empty() {
        st.end_input(&ctx);
        let mut remove_layer = false;
        // Draw just the empty work plane. There is no object to inspect or rasterize.
        let height = (ui.available_height() - 152.).min(ui.available_height() * 0.6);
        if height > 40. {
            let (view, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            st.viewport(ui, view);
        }
        ui.vertical_centered(|ui| {
            ui.add_space(12.);
            ui.heading("Empty scene");
            ui.label("Use + Add for media, models, shapes or 3D text.");
            if busy {
                ui.spinner();
            }
            if st.target.is_some() {
                ui.add_space(12.);
                if st.target_is_current(s) {
                    remove_layer = ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                egui::RichText::new("Delete scene layer").color(p.danger),
                            )
                            .min_size(Vec2::new(160., 40.)),
                        )
                        .clicked();
                } else {
                    ui.label("Layer changed outside the scene. Your draft is still open.");
                }
            }
            if !st.message.is_empty() {
                ui.label(&st.message);
            }
            if st.target.is_some() && ui.button("Discard draft…").clicked() {
                st.discard_confirm = true;
            }
        });
        if remove_layer {
            s.select_layer(st.target);
            s.delete_selected_layers();
            s.preview_frames.invalidate();
        } else {
            s.studio = Some(st);
        }
        return;
    }
    let area = ui.available_rect_before_wrap();
    if area.width() < 120. || area.height() < 100. {
        s.studio = Some(st);
        return;
    }
    let (mut view, panel, timeline) = st.layout(area);

    // On short displays the swipe strip lives under the viewport, so
    // the right-hand panel can still show both values and keyframes.
    let separate_strip = st.compact
        && st.adjusting()
        && !(st.phone && st.folded)
        && panel.is_some_and(|r| r.left() >= view.right());
    if separate_strip {
        let mut strip = view;
        strip.min.y = strip.bottom() - 52.;
        view.max.y = strip.top();
        ui.scope_builder(egui::UiBuilder::new().max_rect(strip.shrink(6.)), |ui| {
            st.adjustment_bar(ui)
        });
    }
    ui.painter()
        .rect_filled(timeline, 0., if st.compact { p.tracks } else { p.panel });
    ui.scope_builder(egui::UiBuilder::new().max_rect(timeline.shrink(4.)), |ui| {
        ui.set_clip_rect(timeline);
        st.tracks(ui, s);
    });
    ui.scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
        ui.set_clip_rect(view);
        if multi {
            ui.disable();
        }
        st.viewport(ui, view);
    });
    if let Some(panel) = panel {
        ui.painter().rect_filled(panel, 0., p.panel);
        let inset = if st.phone && !st.seq.camera { 6. } else { 8. };
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel.shrink(inset)), |ui| {
            ui.set_clip_rect(panel);
            if st.compact {
                st.mobile_panel(ui, !separate_strip);
            } else {
                if !st.seq.camera && panel.height() > 520. {
                    st.outliner(ui, (panel.height() * 0.42).min(360.));
                }
                egui::ScrollArea::vertical()
                    .id_salt("object-details")
                    .show(ui, |ui| st.details(ui));
            }
        });
    }
    if st.compact {
        ui.painter().hline(
            timeline.x_range(),
            timeline.top(),
            Stroke::new(1., p.border),
        );
    }
    st.number_pad(&ctx);

    st.end_input(&ctx);

    if busy {
        st.message = "Loading…".into();
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    } else if st.message == "Loading…" {
        st.message.clear();
    }
    s.studio = Some(st);
}
impl Studio {
    /// The toolbar, system Back and window close all use this same commit.
    /// Validate before taking ownership of the draft or recording history.
    fn commit_to_main(&mut self, s: &mut EditorState) -> Result<(), String> {
        if self.target.is_none() && self.model.parts.is_empty() && self.model.faces.is_empty() {
            return Ok(()); // Nothing was created, so there is no layer to save.
        }
        if self.model.parts.is_empty() || self.model.faces.is_empty() || !self.model.valid_parts() {
            return Err("The scene has no valid geometry. Add an object or undo the last edit before saving.".into());
        }
        if !self.target_is_current(s) {
            return Err("The scene layer changed outside Studio. Your draft has not been overwritten or discarded.".into());
        }
        s.check_safe_save()?;
        if self.model.parts.get(self.active).is_some_and(|part| {
            part.text
                .as_ref()
                .is_some_and(|(t, d)| *t != self.text || *d != self.depth)
        }) {
            self.set_text();
            if !self.message.is_empty() {
                return Err(self.message.clone());
            }
        }
        // Match archive geometry constraints before replacing the active layer.
        // Preparing a large packed mesh here also surfaces encoder errors
        // while the draft is still available for correction.
        if self.model.faces.len() > MAX_SCENE_FACES
            || self.model.faces.iter().any(|(tri, _)| {
                tri.iter()
                    .flatten()
                    .any(|v| !v.is_finite() || v.abs() > MAX_AUTHORED_VERTEX)
            })
        {
            return Err("The scene contains invalid geometry. Correct it before saving.".into());
        }
        self.model
            .faces
            .prepare()
            .map_err(|error| format!("Could not prepare 3D scene for saving: {error}"))?;
        let time = self.seq.frame as f32 / self.seq.fps;
        let frame = self.model.camera_frame.filter(|&f| {
            (f == self.views.project || f.into_iter().all(|v| (64..=4096).contains(&v)))
                && (self.target.is_none()
                    || s.selected().and_then(|l| l.model.as_ref()?.camera_frame) != Some(f))
        });
        let new_end = (self.seq.last + 1) as f32 / self.seq.fps;
        let model = std::mem::take(&mut self.model);
        // add_layer already records one history item. Existing layers need
        // exactly one corresponding snapshot, with their original id intact.
        if self.target.is_none() {
            super::insert(s, &self.name, model);
            s.duration_sec = s.duration_sec.max(new_end);
            if let Some(layer) = s.selected_mut() {
                layer.end_sec = layer.end_sec.max(new_end);
            }
        } else {
            s.record_history();
            s.selected_mut().unwrap().model = Some(Arc::new(model));
        }
        if let Some([width, height]) = frame {
            s.project.width = width;
            s.project.height = height;
        }
        if let Some(l) = s.selected_mut() {
            if frame.is_some() {
                l.scale = [1.; 2];
            }
            l.model_origin_sec = Some(self.seq.origin);
            if self.target.is_none() {
                l.orbit = self.pose;
            }
            self.seq.write_camera(l, self.pose);
            if let Some(style) = self.kit.style.as_deref() {
                appearance::apply(l, style);
            }
        }
        s.markers = std::mem::take(&mut self.seq.marks);
        s.seek(time);
        s.status = Some("3D scene saved".into());
        s.dirty = true;
        s.preview_frames.invalidate();
        Ok(())
    }

    fn close_modal(&mut self, ctx: &egui::Context) -> bool {
        let discard = self.discard_confirm;
        let mut keep = false;
        let mut ask_discard = false;
        let mut confirmed = false;
        let modal = egui::Modal::new(egui::Id::new("studio-close-confirm")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 58.).clamp(148., 320.));
            if discard {
                ui.heading("Discard unsaved 3D edits?");
                ui.label("The main timeline will keep its last saved version.");
                confirmed = ui.button("Discard changes").clicked();
            } else {
                ui.heading("Could not save 3D scene");
                ui.label(self.close_error.as_deref().unwrap_or_default());
                ask_discard = ui.button("Discard draft…").clicked();
            }
            keep = ui.button("Keep editing").clicked();
        });
        if confirmed {
            return true;
        }
        if keep || modal.should_close() {
            self.discard_confirm = false;
            self.close_error = None;
        } else if ask_discard {
            self.discard_confirm = true;
        }
        false
    }
    /// Passive viewing/scrubbing of a saved scene may follow shared edits.
    /// A new scene, local editing gesture, import, fly mode, or unsaved draft
    /// must never be replaced by an incoming network/IPC snapshot.
    pub(crate) fn mcp_follow_ready(&self)->bool {
        !self.mcp_hold && self.target.is_some() && self.source.is_some() && self.mcp_base.is_some()
            && !self.seq.camera_dirty && self.kit_clean_for_mcp() && !self.entering()
            && self.axis.is_none() && self.joint_drag.is_none() && self.views.fly.is_none()
            && self.close_error.is_none() && !self.discard_confirm
    }
    pub(crate) fn mcp_verify_clean(&mut self)->bool{
        if !self.mcp_follow_ready(){return false;}
        let Some((base,marks,keys,pose,roll,eye,position))=&self.mcp_base else{return false;};
        let m=&self.model;
        // Keyed parts are sampled for display as the local playhead moves.
        // Compare their authored tracks and all other fields, not sampled pose.
        let parts=base.parts.len()==m.parts.len() && base.parts.iter().zip(&m.parts).all(|(a,b)|{
            if a.keys.is_empty(){a==b}else{let mut a=a.clone();a.set_pose(b.pose());a==*b}
        });
        let same=parts && base.faces==m.faces && base.light==m.light && base.look==m.look
            && base.sky==m.sky && base.practical==m.practical && base.finish==m.finish
            && base.camera_frame==m.camera_frame && base.camera_move==m.camera_move
            && base.textures.keys().eq(m.textures.keys())
            && (match (&base.shot,&m.shot){(None,None)=>true,(Some(a),Some(b))=>Arc::ptr_eq(a,b),_=>false})
            && serde_json::to_value(&base.import_normalization).ok()==serde_json::to_value(&m.import_normalization).ok()
            && *marks==self.seq.marks && *keys==self.seq.camera_keys
            && (!keys.is_empty() || (*pose==self.pose && *roll==self.seq.roll && *eye==self.seq.eye && *position==self.seq.position));
        if !same {
            self.mcp_hold=true;
            self.message="Local 3D draft protected; saved MCP edits are waiting.".into();
        }
        same
    }
    /// Rebuild the Studio from the latest saved layer, without closing it or
    /// retaining stale geometry, texture caches, or object indices. Keep the
    /// inspection viewport and playhead, unless the remote explicitly sought.
    pub(crate) fn mcp_refresh(self:Box<Self>,s:&mut EditorState,moved:bool){
        let Some(target)=self.target.clone() else{return;};
        if s.select_siblings(vec![target]).is_err()||s.selected().and_then(|l|l.model.as_ref()).is_none(){
            s.status=Some("The shared 3D scene was removed or replaced".into());
            return;
        }
        edit(s);
        let Some(next)=s.studio.as_mut() else{return;};
        let old_name=self.model.parts.get(self.active).map(|p|p.name.as_str());
        if let Some(name)=old_name{
            if let Some(i)=next.model.parts.iter().position(|p|p.name==name){
                next.select(i);
            }
        }
        next.zoom=self.zoom;next.pan=self.pan;next.ortho=self.ortho;next.grid=self.grid;
        next.xray=self.xray;next.panel=self.panel;next.folded=self.folded;next.search=self.search.clone();
        next.seq.zoom=self.seq.zoom;
        next.seq.view_start=self.seq.view_start.clamp(next.seq.first,next.seq.last);
        if !moved{next.seek(self.seq.frame);}
        next.seq.camera=self.seq.camera;next.seq.camera_view=self.seq.camera_view;next.views.main=self.views.main;
        next.view=if !self.seq.camera_view && self.view!=self.pose {self.view}else{next.pose};
        next.message="Live MCP scene updated".into();
    }
    pub(crate) fn mcp_seek(&mut self,frame:i64){self.seek(frame);}
    pub(crate) fn mcp_target(&self)->Option<&str>{ self.target.as_deref() }
    #[cfg(test)]
    pub(crate) fn mcp_geometry_stats(&self)->serde_json::Value{ bridge::stats(&self.model) }
    #[cfg(test)]
    pub(crate) fn mcp_test_local_edit(&mut self){self.model.light=Some([0.,1.,0.]);}
    #[cfg(test)]
    pub(crate) fn mcp_test_pose(&self,part:usize)->(Point,Option<Point>){(self.pose,self.model.parts.get(part).map(|p|p.angles))}
    fn target_is_current(&self, s: &EditorState) -> bool {
        self.target.is_none()
            || s.selected().is_some_and(|l| {
                self.target.as_ref() == Some(&l.id)
                    && l.model
                        .as_ref()
                        .zip(self.source.as_ref())
                        .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
            })
    }
    fn new(name: String, mut model: Model) -> Self {
        if model.parts.is_empty() && !model.faces.is_empty() {
            model.parts.push(Part::new(0, &name));
        }
        model.migrate_members();
        let initial = if model.parts.len() == 1 && model.parts[0].surface.is_some() {
            [0.; 3]
        } else {
            [-16., 28., 20.]
        };
        let mut s = Self {
            pictures: Default::default(),
            kit: Default::default(),
            seq: Sequence::default(),
            lanes: lanes::Lanes::default(),
            name,
            target: None,
            source: None,
            mcp_base: None,
            mcp_hold: false,
            model,
            view: initial,
            pose: initial,
            zoom: 1.,
            pan: Vec2::ZERO,
            focus_point: None,
            ortho: false,
            grid: true,
            xray: false,
            panel: true,
            compact: false,
            phone: false,
            folded: true,
            search: String::new(),
            track_reveal: false,
            active: 0,
            tool: Tool::Move,
            adjust: adjust::Adjust::default(),
            views: Default::default(),
            axis: None,
            joint_drag: None,
            text: String::new(),
            depth: 0.16,
            texture: None,
            window: None,
            ids: vec![],
            dirty: true,
            message: String::new(),
            close_error: None,
            discard_confirm: false,
        };
        s.kit.rig = s.model.parts.iter().any(|p| p.group);
        s.lanes.prepare(&s.model);
        if let Some(root) = s.model.parts.iter().position(|p| p.owner.is_none()) {
            s.select(root);
        }
        s.message = std::mem::take(&mut s.model.import_note);
        s
    }
    #[cfg(test)]
    pub(crate) fn timeline_state(&self) -> (i64, f32) {
        (self.seq.frame, self.seq.zoom)
    }
    fn select(&mut self, i: usize) {
        self.track_reveal |= self.active != i || self.seq.camera;
        self.dirty |= self.active != i || self.seq.camera;
        self.seq.camera = false;
        self.seq.camera_view = false;
        self.views.release();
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
        if self.model.faces.len() + m.faces.len() > MAX_SCENE_FACES
            || self.model.parts.len() + m.parts.len() > MAX_PARTS
        {
            self.message = "Scene limit reached (256 tracks or one million triangles)".into();
            return;
        }
        if m.shot.is_some() {
            self.message="Open this animated scene directly from Import model to keep its camera and shot tracks".into();
            return;
        }
        if self
            .model
            .surfaces()
            .chain(m.surfaces())
            .map(|(_, m)| m.uri.len())
            .sum::<usize>()
            > 32 * 1024 * 1024
        {
            self.message = "Scene media exceeds 24 MiB. Use smaller files.".into();
            return;
        }
        if self.model.surfaces().count() + m.surfaces().count() > 8 {
            self.message = "Use up to eight media objects per scene".into();
            return;
        }
        let texture_bytes = self
            .model
            .textures
            .values()
            .map(|t| t.memory())
            .sum::<usize>()
            .saturating_add(
                m.textures
                    .iter()
                    .filter(|(k, _)| !self.model.textures.contains_key(*k))
                    .map(|(_, t)| t.memory())
                    .sum::<usize>(),
            );
        if texture_bytes > imported::TEXTURE_BUDGET {
            self.message = "Scene texture budget exceeded (48 MiB)".into();
            return;
        }
        if m.parts.is_empty() {
            self.message = "The model has no objects".into();
            return;
        }
        m.migrate_members();
        let start = self.model.parts.len();
        if start != 0 {
            if let Some(anchor) = &self.model.import_normalization {
                if let Err(error) = m.rebase_import(anchor) {
                    self.message = error;
                    return;
                }
            } else if m.import_normalization.is_some() {
                // Old projects and native primitive scenes have no reliable
                // physical scale. Never guess or silently resize existing work.
                m.import_note.push_str(" Scene has no authored unit anchor; model kept individually fitted. Scale it manually or import the world first in a new scene.");
            }
        }
        if start == 0
            && self.target.is_none()
            && !self.seq.camera_dirty
            && self.seq.camera_keys.is_empty()
        {
            // Match opening the same asset directly, including front-facing media.
            self.pose = if m.parts.len() == 1 && m.parts[0].surface.is_some() {
                [0.; 3]
            } else {
                [-16., 28., 20.]
            };
            self.view = self.pose;
        }
        for p in &mut m.parts {
            p.start += self.model.faces.len();
            p.owner = p
                .owner
                .and_then(|j| j.checked_add(start))
                .or(self.kit.level);
            p.parent = p
                .parent
                .and_then(|j| j.checked_add(start))
                .or(self.kit.level);
        }
        if start == 0 {
            self.model.faces = m.faces;
            self.model.import_normalization = m.import_normalization;
        } else {
            self.model.faces.extend(m.faces);
            // Keep the first glTF coordinate anchor for future appends.
            // Independent imports with compatible metric metadata were
            // converted above, while native primitives retain their scale.
        }
        self.kit.rig |= m.parts.iter().any(|p| p.group);
        self.model.parts.extend(m.parts);
        self.model.textures.extend(m.textures);
        self.include_media();
        self.select(
            (start..self.model.parts.len())
                .find(|&i| self.model.parts[i].owner == self.kit.level)
                .unwrap_or(start),
        );
        self.seek(self.seq.frame);
        self.message = m.import_note;
        self.dirty = true;
    }
    fn remove(&mut self) {
        let i = self.active;
        let start = self.model.parts[i].start;
        let end = self.model.end(i);
        if end - start == self.model.faces.len() || self.model.parts.len() == 1 {
            self.message = "Keep at least one mesh in the scene".into();
            return;
        }
        let parent = self.model.parts[i].parent.filter(|&j| j != i);
        let owner = self.model.parts[i].owner;
        let shift = |j: usize| j - usize::from(j > i);
        self.kit.level = self.kit.level.map(shift);
        self.model.faces.drain(start..end);
        self.model.parts.remove(i);
        self.include_media();
        self.seek(self.seq.frame);
        for p in &mut self.model.parts {
            p.owner = (if p.owner == Some(i) { owner } else { p.owner }).map(shift);
            p.parent = (if p.parent == Some(i) {
                parent
            } else {
                p.parent
            })
            .map(|j| if j > i { j - 1 } else { j });
        }
        for p in &mut self.model.parts[i..] {
            p.start -= end - start;
        }
        if let Some(next) = (0..self.model.parts.len())
            .filter(|&j| self.model.parts[j].owner == self.kit.level)
            .min_by_key(|j| j.abs_diff(i))
        {
            self.select(next);
        } else {
            self.leave_group();
        }

        self.dirty = true;
    }
    fn split_letters(&mut self) {
        let i = self.active;
        let p = &self.model.parts[i];
        let Ok(mut letters) = lettering::with_face(
            &self.text,
            self.depth,
            true,
            p.face.as_deref().map(String::as_str),
        ) else {
            self.message = "Apply valid text before splitting".into();
            return;
        };
        let count = letters.parts.len();
        if count < 2
            || count + self.model.parts.len() - 1 > MAX_PARTS
            || self.model.end(i) - p.start != letters.faces.len()
        {
            self.message = "Use at least two letters and stay under 256 objects".into();
            return;
        }
        // Retain the original coordinate space and pivot of each keyed pose
        // when replacing the word with individually selectable glyphs.
        for letter in &mut letters.parts {
            letter.start += p.start;
            letter.color = p.color;
            letter.hidden = p.hidden;
            letter.owner = p.owner;
            letter.parent = p.parent;
            let pivot = letter.pivot;
            let recenter = |mut pose: motion::Pose| {
                let dest = motion::Matrix::local(p.pivot, pose).point(pivot);
                pose.offset = std::array::from_fn(|j| dest[j] - pivot[j]);
                pose
            };
            letter.set_pose(recenter(p.pose()));
            letter.keys = p
                .keys
                .iter()
                .map(|k| motion::Key {
                    pose: recenter(k.pose),
                    ..*k
                })
                .collect();
        }
        self.model.parts.splice(i..=i, letters.parts);
        if let Some(level) = self.kit.level.as_mut().filter(|j| **j > i) {
            *level += count - 1;
        }
        for part in &mut self.model.parts {
            if let Some(owner) = part.owner.as_mut().filter(|v| **v > i) {
                *owner += count - 1;
            }
            if let Some(parent) = part.parent.as_mut().filter(|v| **v > i) {
                *parent = parent.saturating_add(count - 1);
            }
        }
        self.select(i);
        self.dirty = true;
        self.message = "Each letter now has a track".into();
    }
    fn set_text(&mut self) {
        match lettering::with_face(
            &self.text,
            self.depth,
            false,
            self.model.parts[self.active]
                .face
                .as_deref()
                .map(String::as_str),
        ) {
            Err(msg) => self.message = msg,
            Ok(m) => {
                let i = self.active;
                let start = self.model.parts[i].start;
                let end = self.model.end(i);
                let n = m.faces.len();
                if self.model.faces.len() - (end - start) + n > MAX_SCENE_FACES {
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
        let visible: Vec<_> = self
            .model
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.owner == self.kit.level).then_some(i))
            .collect();
        let mut next = self.active;
        egui::ScrollArea::vertical()
            .id_salt("scene-outliner")
            .max_height(height)
            .show_rows(ui, 31., visible.len(), |ui, range| {
                for &i in &visible[range] {
                    let p = &mut self.model.parts[i];
                    ui.horizontal(|ui| {
                        let rgb = p.color.unwrap_or(
                            self.model
                                .faces
                                .get(p.start)
                                .map_or([190, 205, 230], |f| f.1),
                        );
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
        // Apply one world-space fit at each root. Scaling every child again
        // would double-transform rigid limbs and detach assembled geometry.
        let world = self.model.transforms(None);
        let hidden = self.model.group_styles().0;
        let mut radius = 0.0_f32;
        for (i, p) in self.model.parts.iter().enumerate() {
            if p.hidden || hidden[i] {
                continue;
            }
            for (face, _) in &self.model.faces[p.start..self.model.end(i)] {
                for &vertex in face {
                    let [x, y, z] = world[i].point(vertex);
                    radius = radius.max(x * x + y * y + z * z);
                }
            }
        }
        if radius > 0. && radius.is_finite() {
            let mut low = 0.;
            let mut high = f32::INFINITY;
            for p in self.model.parts.iter().filter(|p| p.parent.is_none()) {
                for pose in std::iter::once(p.pose()).chain(p.keys.iter().map(|k| k.pose)) {
                    for scale in pose.scale {
                        if scale.is_finite() && scale > 0. {
                            low = f32::max(low, 0.01 / scale);
                            high = high.min(5. / scale);
                        }
                    }
                }
            }
            if low > high {
                return;
            }
            let factor = (0.44 / radius.sqrt()).clamp(low, high);
            for p in self.model.parts.iter_mut().filter(|p| p.parent.is_none()) {
                let pivot = p.pivot;
                let fit_pose = |mut pose: motion::Pose| {
                    for j in 0..3 {
                        pose.offset[j] = (pivot[j] + pose.offset[j]) * factor - pivot[j];
                        pose.scale[j] *= factor;
                    }
                    pose
                };
                p.set_pose(fit_pose(p.pose()));
                for key in &mut p.keys {
                    key.pose = fit_pose(key.pose);
                }
            }
            if let Some(anchor) = &mut self.model.import_normalization {
                anchor.apply_native_scale(factor);
            }
            self.dirty = true;
        }
    }
    fn details(&mut self, ui: &mut egui::Ui) {
        if self.seq.camera {
            self.camera_controls(ui);
            return;
        }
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
                        if p.owner != self.kit.level {
                            continue;
                        }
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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            ui.spacing_mut().button_padding.x = 2.;
            let text = self.model.parts[i].text.is_some();
            let count = if text { 7. } else { 6. };
            let w = ((ui.available_width() - (count - 1.)) / count).max(25.);
            for (tool, name) in [
                (Tool::Move, "Move"),
                (Tool::Rotate, "Rotate"),
                (Tool::Scale, "Scale"),
                (Tool::Material, "Color"),
                (Tool::Light, "Light"),
                (Tool::Sky, "Sky"),
                (Tool::Text, "Text"),
            ] {
                if tool != Tool::Text || text {
                    let label = egui::RichText::new(name).size(if w < 42. { 10.5 } else { 12. });
                    if ui
                        .add_sized([w, 30.], egui::Button::selectable(self.tool == tool, label))
                        .clicked()
                    {
                        self.tool = tool;
                    }
                }
            }
        });
        ui.separator();
        self.properties(ui, true);
        self.scene_actions(ui);
    }
    fn properties(&mut self, ui: &mut egui::Ui, inline_strip: bool) {
        let i = self.active;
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
            if ui.button("Split letters").clicked() {
                self.split_letters();
            }
        } else if self.tool == Tool::Sky {
            if self.model.shot.is_some() {
                ui.strong("Sky environment");
                ui.small("Sky is unavailable for imported sampled-shot cameras. Use a native editable mesh scene instead.");
            } else {
                self.dirty |= super::environment::controls(ui, &mut self.model.sky);
                if self.model.sky.is_some() && self.model.camera_frame != Some(self.views.project) {
                    if ui.button("Fit sky to project frame").clicked() {
                        self.model.camera_frame = Some(self.views.project);
                        self.views.custom = self.views.project;
                        self.dirty = true;
                    }
                }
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
                self.model.look = None;
                self.model.practical = None;
                self.model.finish = None;
                self.dirty = true;
            }
            if self.model.shot.is_none() {
                ui.separator();
                self.dirty |= super::look::controls(ui, &mut self.model.look);
                ui.separator();
                self.dirty |=
                    super::practical::controls(ui, &mut self.model.practical, self.seq.time());
                ui.separator();
                let before = self.model.finish;
                let mut enabled = before.is_some();
                if ui
                    .checkbox(&mut enabled, "Advanced WGSL shader finish")
                    .changed()
                {
                    self.model.finish = enabled.then(Default::default);
                }
                if let Some(settings) = self.model.finish.as_mut() {
                    super::shader_finish::controls(ui, settings);
                }
                self.dirty |= before != self.model.finish;
            }
        } else {
            if self.tool == Tool::Material {
                let smooth_supported = self.model.end(i) - self.model.parts[i].start <= 65_536;
                let planar_supported = self.model.shot.is_none()
                    && self.model.planar_receiver(i)
                    && (self.model.parts[i].reflection.is_some()
                        || self
                            .model
                            .parts
                            .iter()
                            .filter(|p| p.reflection.is_some())
                            .count()
                            < super::reflection::MAX_RECEIVERS);
                let p = &mut self.model.parts[i];
                let before = p.color;
                let mut rgb = p.color.unwrap_or(
                    self.model
                        .faces
                        .get(p.start)
                        .map_or([190, 205, 230], |f| f.1),
                );
                ui.horizontal(|ui| {
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        p.color = Some(rgb);
                    }
                    if ui.button("Original colors").clicked() {
                        p.color = None;
                    }
                });
                self.dirty |= before != p.color;
                if !p.group && p.surface.is_none() && self.model.shot.is_none() {
                    if !p.imported.is_empty() {
                        ui.collapsing("Imported surfaces", |ui| {
                            ui.small("Base-color texture and authored normals preserved. Procedural material overrides imported appearance.");
                            ui.add_enabled_ui(p.material.is_none(), |ui| {
                                for (j,r) in p.imported.iter_mut().enumerate() {
                                    ui.label(format!("Surface {} · {} triangles{}",j+1,r.count,if r.texture.is_some(){" · texture"}else{""}));
                                    self.dirty |= ui.add(egui::Slider::new(&mut r.roughness,0. ..=1.).text("Roughness")).changed();
                                    self.dirty |= ui.add(egui::Slider::new(&mut r.metallic,0. ..=1.).text("Metallic")).changed();
                                }
                            });
                        });
                    }
                    self.dirty |= super::material::controls(ui, &mut p.material, smooth_supported);
                    self.dirty |=
                        super::reflection::controls(ui, &mut p.reflection, planar_supported);
                }
            } else {
                self.transform_fields(ui);
                if inline_strip {
                    self.adjustment_bar(ui);
                }
                if !self.compact {
                    let p = &mut self.model.parts[i];
                    ui.small(if p.keys.is_empty() {
                        "Tap the diamond to start animating."
                    } else {
                        "Auto key on · Move the playhead and edit."
                    });
                    if ui.button("Reset transform").clicked() {
                        p.offset = [0.; 3];
                        p.angles = [0.; 3];
                        p.scale = [1.; 3];
                        self.record(false);
                    }
                }
            }
            if !self.compact && self.tool != Tool::Material {
                self.parent_picker(ui);
                if self.tool == Tool::Rotate {
                    ui.horizontal(|ui| {
                        ui.label("Pivot");
                        let part = &mut self.model.parts[i];
                        for (j, v) in part.pivot.iter_mut().enumerate() {
                            self.dirty |= ui
                                .add(
                                    egui::DragValue::new(v)
                                        .prefix(["X ", "Y ", "Z "][j])
                                        .speed(0.002)
                                        .range(-2.0..=2.),
                                )
                                .changed();
                        }
                    });
                }
            }
        }
    }
    fn scene_actions(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.model.parts.iter().all(|p| p.keys.is_empty()),
                    egui::Button::new("Fit scene"),
                )
                .on_disabled_hover_text("Fit the scene before animating objects")
                .clicked()
            {
                self.fit_objects();
            }
            ui.small(format!(
                "{} objects · {} triangles",
                self.model.parts.len(),
                self.model.faces.len()
            ));
        });
    }
    fn view_choices(&mut self, ui: &mut egui::Ui) {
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
    }
    fn use_view(&mut self) {
        self.seq.eye = None;
        self.pose = self.view;
        self.seq.camera = true;
        self.seq.camera_dirty = true;
        self.record(false);
        self.seq.camera = false;
        self.ortho = false;
        self.dirty = true;
        self.message = "Angle set for the timeline".into();
    }
    fn inspection_world(&self) -> Vec<motion::Matrix> {
        self.model.at_time(self.seq.time(), false)
    }
    fn viewport(&mut self, ui: &mut egui::Ui, r: Rect) {
        crate::server::pet::set_studio_view(ui.ctx(), Some(r.intersect(ui.clip_rect())));
        self.draw_view(ui, r, None);
    }
    fn draw_view(&mut self, ui: &mut egui::Ui, r: Rect, flight: Option<bool>) {
        let paint = ui.painter_at(r);
        paint.rect_filled(r, 0., Color32::from_rgb(23, 26, 34));
        let response = ui.interact(r, ui.scope_id().with("orbit"), Sense::click_and_drag());
        let camera = self.seq.camera_view;
        if camera && flight.is_none() && !self.entering() {
            self.camera_gesture(ui, &response);
        }
        let mut proj = if camera {
            Projection::new(self.pose, 1.).translated(self.seq.position)
        } else {
            Projection::new(self.view, 1.)
        };
        if self.ortho && !camera {
            proj.lens = 0.;
        }
        let mut size = Vec2::splat(r.width().min(r.height()) * if camera { 1. } else { self.zoom });
        if camera {
            let ratio = self.model.camera_aspect();
            size = Vec2::new(ratio, 1.) * r.height().min(r.width() / ratio);
        }
        let fly = camera && self.seq.eye.is_some();
        let mut world = if camera && !fly && self.model.shot.is_some() {
            Vec::new()
        } else {
            self.inspection_world()
        };
        // Anchor inspection to a 3D point, so rotating the view or hiding
        // the inspector keeps a focused part in frame even at high zoom.
        let shift = if camera {
            Vec2::ZERO
        } else {
            self.pan
                - self.focus_point.map_or(Vec2::ZERO, |c| {
                    let [x, y, z] = proj.rotate(c);
                    size * Vec2::new(x, y) * proj.zoom / (1. - z * proj.lens).max(0.1)
                })
        };
        let area = Rect::from_center_size(r.center() + shift, size);
        let screen = |p: Point| {
            let [x, y, z] = proj.rotate(p);
            area.center() + size * Vec2::new(x, y) * proj.zoom / (1. - z * proj.lens).max(0.1)
        };
        if self.grid && !camera {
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
        if self.model.parts.is_empty() {
            return;
        }
        let moving = flight.unwrap_or_else(|| {
            self.seq.playing.is_some()
                || response.dragged()
                || ui.input(|i| i.multi_touch().is_some() || (camera && i.pointer.any_down()))
        });
        // Rasterize the visible square at close zoom. Enlarging a thumbnail
        // of the whole world would leave tiny parts with just a few pixels.
        let mut draw = area;
        let mut projection = proj;
        if fly {
            projection = FlightView::new(self.seq.eye.unwrap(), self.pose, self.seq.position)
                .apply(&mut world);
        }
        if !camera && area.width() > r.size().max_elem() {
            let side = r.size().max_elem();
            let half = Vec2::splat(side * 0.5);
            let c = r.center().max(area.min + half).min(area.max - half);
            draw = Rect::from_center_size(c, Vec2::splat(side));
            projection.zoom *= area.width() / side;
            projection.raster_offset = (area.center() - c) / side;
        }
        let window = (projection.zoom, projection.raster_offset);
        if self.window != Some(window) {
            self.window = Some(window);
            self.dirty = true;
        }
        let n = Preview3d::current(ui.ctx()).studio_side(
            (draw.size().max_elem() * ui.ctx().pixels_per_point()).ceil() as usize,
            moving,
        );
        let n = if camera && self.views.main {
            n.min(384)
        } else if self.model.finish.is_some() {
            n.min(1024)
        } else {
            n
        };
        let pictures =
            match self
                .pictures
                .studio(ui.ctx(), &self.model, self.seq.time(), self.seq.fps, n)
            {
                Ok((pictures, changed)) => {
                    self.dirty |= changed;
                    pictures
                }
                Err(e) => {
                    self.message = e;
                    Pictures::default()
                }
            };
        let pick = flight.is_none() && (!camera || !self.views.main);
        let refresh = self.dirty
            || (pick && self.ids.len() != n * n)
            || self.texture.as_ref().is_none_or(|t| t.resolution()[0] != n);
        if refresh {
            self.ids.clear();
            if pick {
                self.ids.resize(n * n, u16::MAX);
            }
            let mut im = if let Some(shot) = self.model.shot.as_ref().filter(|_| camera && !fly) {
                shot.image_at(
                    &self.model,
                    shot.sample(self.seq.time()),
                    n,
                    self.pose,
                    None,
                    &pictures,
                    self.seq.position,
                )
            } else {
                self.model.raster_pictures(
                    projection,
                    n,
                    pick.then_some(self.ids.as_mut_slice()),
                    &world,
                    (!camera)
                        .then(|| self.model.targets(self.kit.level))
                        .as_ref(),
                    &pictures,
                    self.seq.time(),
                )
            };
            // Mark visible silhouette pixels only in the editor texture.
            if !camera && self.model.parts.len() > 1 && self.seq.playing.is_none() {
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
        if camera {
            if flight.is_some() {
                self.camera_image(&paint, area);
                return;
            }
            self.show_camera(ui, r, area, &pictures, refresh, moving);
            return;
        }
        paint.image(
            self.texture.as_ref().unwrap().id(),
            draw,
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
        let center = world[self.active].point(part.pivot);
        let origin = screen(center);
        let mut joints = Vec::new();
        if self.kit.rig && !self.seq.camera_view {
            let scoped = self.model.targets(self.kit.level);
            for i in self.model.editable_joints(self.kit.level) {
                let p = &self.model.parts[i];
                let b = screen(world[i].point(p.pivot));
                if let Some(j) = p.parent.filter(|&j| {
                    j < world.len() && !self.model.parts[j].group && scoped[j] != u16::MAX
                }) {
                    let a = screen(world[j].point(self.model.parts[j].pivot));
                    paint.line_segment([a, b], Stroke::new(2., Color32::YELLOW));
                }
                paint.circle_filled(b, if self.active == i { 7. } else { 5. }, Color32::YELLOW);
                joints.push((i, b));
            }
        }
        let mut handles = Vec::with_capacity(3);
        let triad = Pos2::new(r.right() - 42., r.top() + 78.);
        for j in 0..3 {
            let mut axis = [0.; 3];
            axis[j] = if j == 1 { -1. } else { 1. };
            let [x, y, _] = proj.rotate(axis);
            let v = Vec2::new(x, y);
            let color = AXES[j];
            if !self.compact {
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
            }
            if !part.hidden && matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale) {
                let direction = part
                    .parent
                    .and_then(|i| world.get(i))
                    .map_or(axis, |m| m.vector(axis));
                let direction = self
                    .model
                    .shot
                    .as_ref()
                    .and_then(|shot| shot.placement(&part.name, shot.sample(self.seq.time())))
                    .map_or(direction, |track| track.vector(direction));
                let dir = screen(std::array::from_fn(|k| center[k] + direction[k] * 0.05)) - origin;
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
        let old_zoom = (self.zoom, self.pan);
        if response.hovered() || response.dragged() {
            let anchor = ui
                .input(|i| {
                    i.multi_touch()
                        .map(|m| m.center_pos)
                        .or(i.pointer.hover_pos())
                })
                .unwrap_or(r.center());
            self.zoom_at(pinch * (wheel * 0.002).exp(), anchor - r.center());
            let shift = ui
                .input(|i| i.multi_touch().map(|t| t.translation_delta))
                .unwrap_or_else(|| {
                    if response.dragged_by(egui::PointerButton::Middle) {
                        response.drag_delta()
                    } else {
                        Vec2::ZERO
                    }
                });
            let limit = size * (self.zoom / old_zoom.0);
            self.pan = (self.pan + shift).clamp(-limit, limit);
        }
        let joint = |pos: Pos2| {
            joints
                .iter()
                .filter(|(_, p)| p.distance(pos) < 14.)
                .min_by(|(_, a), (_, b)| a.distance(pos).total_cmp(&b.distance(pos)))
                .map(|(i, _)| *i)
        };
        if response.drag_started() {
            self.joint_drag = start.and_then(joint);
            self.axis = start.and_then(|pos| {
                handles
                    .iter()
                    .find(|(_, tip, _)| pos.distance(*tip) < 19.)
                    .map(|(j, _, dir)| (*j, *dir))
            });
        }
        if response.drag_started() {
            if let Some(i) = self.joint_drag {
                if self.model.parts[i].owner == self.kit.level {
                    self.select(i);
                }
                self.tool = Tool::Rotate;
                self.axis = Some((2, Vec2::X));
            }
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && ui.input(|i| i.multi_touch().is_none())
        {
            let delta = response.drag_delta();
            if let Some(i) = self.joint_drag {
                self.rotate_joint(i, delta.x);
            } else if let Some((j, dir)) = self.axis {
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
                self.record(false);
            } else {
                self.view[0] = (self.view[0] - delta.y * 0.45).clamp(-90., 90.);
                self.view[1] = (self.view[1] + delta.x * 0.45 + 180.).rem_euclid(360.) - 180.;
            }
            self.dirty = true;
        }
        if response.clicked() {
            if let Some(pos) = response
                .interact_pointer_pos()
                .filter(|p| draw.contains(*p))
            {
                let v = (pos - draw.min) / draw.size() * (n as f32);
                let id =
                    self.ids[(v.y as usize).min(n - 1) * n + (v.x as usize).min(n - 1)] as usize;
                if let Some(i) = joint(pos) {
                    self.select_joint(i);
                } else if id < self.model.parts.len() {
                    self.select(id);
                }
            }
        }
        if response.drag_stopped() {
            self.joint_drag = None;
        }
        if self.xray {
            let targets = self.model.targets(self.kit.level);
            let (hidden, _) = self.model.group_styles();
            for (idx, p) in self.model.parts.iter().enumerate() {
                if targets[idx] == u16::MAX || hidden[idx] || p.hidden {
                    continue;
                }
                let end = self.model.end(idx);
                let Some(faces) = self.model.faces.get(p.start..end) else {
                    continue;
                };
                for (tri, _) in faces.iter().step_by((self.model.faces.len() / 1800).max(1)) {
                    let q = tri.map(|v| screen(world[idx].point(v)));
                    for j in 0..3 {
                        paint.line_segment(
                            [q[j], q[(j + 1) % 3]],
                            Stroke::new(
                                0.6,
                                if targets[idx] == self.active as u16 {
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
        if self.compact {
            self.mobile_overlay(ui, r, proj);
        } else {
            ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(7.)), |ui| {
                let old = (self.view, self.ortho);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.menu_button(if self.ortho { "Ortho" } else { "Perspective" }, |ui| {
                        self.view_choices(ui);
                    });
                    if ui.button("Reset").clicked() {
                        self.view = self.pose;
                        self.ortho = false;
                        self.zoom = 1.;
                        self.pan = Vec2::ZERO;
                        self.focus_point = None;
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
                        .button(if self.panel && !self.lanes.expanded {
                            "Hide panel"
                        } else {
                            "Panel"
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
                });
                self.dirty |= old != (self.view, self.ortho);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("−").clicked() {
                            self.zoom_at(1. / 1.2, Vec2::ZERO);
                        }
                        if ui.button("+").clicked() {
                            self.zoom_at(1.2, Vec2::ZERO);
                        }
                        if self.kit.level.is_none() && ui.button("Use view").clicked() {
                            self.use_view();
                        }
                        if self.kit.level.is_none() && ui.button("Camera").clicked() {
                            self.select_camera();
                        }
                        ui.label(format!("{:.0}%", self.zoom * 100.));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.model.parts[self.active].name)
                                    .color(Color32::WHITE),
                            )
                            .truncate(),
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
        }
        if self.dirty || old_zoom != (self.zoom, self.pan) {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_back_commit_preserves_id_history_and_archive() {
        use exomotion_shared::project::{FrameRate, Project};
        let mut project = Project::new(
            "autosave",
            "Autosave",
            160,
            160,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        project.duration_frames = 48;
        let mut s = EditorState::new(project, None);
        let mut st = Studio::new("Imported cube".into(), Model::cube());
        st.initialize(&s);
        st.model.parts[0].angles[2] = 25.;
        st.seq.marks = vec![0.5];
        st.commit_to_main(&mut s).unwrap();
        assert_eq!(s.layers.len(), 1);
        let id = s.selected().unwrap().id.clone();
        assert_eq!(s.undo_stack.len(), 1);
        // A consumed new-scene draft cannot insert a second layer.
        st.commit_to_main(&mut s).unwrap();
        assert_eq!(s.layers.len(), 1);
        assert_eq!(s.undo_stack.len(), 1);
        edit(&mut s);
        let mut st = s.studio.take().unwrap();
        st.model.parts[0].angles[2] = 60.;
        st.model.parts[0].color = Some([120, 20, 80]);
        st.commit_to_main(&mut s).unwrap();
        assert_eq!(s.layers.len(), 1);
        assert_eq!(s.selected().unwrap().id, id);
        assert_eq!(s.undo_stack.len(), 2);
        s.sync_project().unwrap();
        let zip = crate::archive::zip(&s.project).unwrap();
        let mut reopened = EditorState::new(crate::archive::read(&zip).unwrap(), None);
        let layer = &reopened.layers[0];
        assert_eq!(layer.id, id);
        assert_eq!(layer.model.as_ref().unwrap().parts[0].angles[2], 60.);
        assert_eq!(reopened.markers, vec![0.5]);
        reopened.select_layer(Some(id.clone()));
        edit(&mut reopened);
        assert_eq!(
            reopened.studio.as_ref().unwrap().model.parts[0].color,
            Some([120, 20, 80])
        );
        s.undo();
        assert_eq!(s.layers[0].model.as_ref().unwrap().parts[0].angles[2], 25.);
        s.undo();
        assert!(s.layers.is_empty());
        s.redo();
        s.redo();
        assert_eq!(s.layers[0].id, id);
        assert_eq!(s.layers[0].model.as_ref().unwrap().parts[0].angles[2], 60.);
    }

    #[test]
    fn studio_close_validation_keeps_failed_draft_and_empty_new_scene_is_noop() {
        let mut s = crate::export::effect_checks::fixture(128, 128, None);
        let old_layers = s.layers.len();
        let old_history = s.undo_stack.len();
        let mut empty = Studio::new("Empty".into(), Model::default());
        empty.initialize(&s);
        empty.commit_to_main(&mut s).unwrap();
        assert_eq!(s.layers.len(), old_layers);
        assert_eq!(s.undo_stack.len(), old_history);
        let mut st = Studio::new("New".into(), Model::cube());
        st.initialize(&s);
        st.commit_to_main(&mut s).unwrap();
        edit(&mut s);
        let mut st = s.studio.take().unwrap();
        let id = s.selected().unwrap().id.clone();
        st.model.parts[0].angles[2] = 45.;
        // Simulate an outside layer replacement, keeping the same layer id.
        s.selected_mut().unwrap().model = Some(Arc::new(Model::cube()));
        let history = s.undo_stack.len();
        assert!(st.commit_to_main(&mut s).is_err());
        assert_eq!(s.selected().unwrap().id, id);
        assert_eq!(s.undo_stack.len(), history);
        assert_eq!(st.model.parts[0].angles[2], 45.);
        edit(&mut s);
        let mut st = s.studio.take().unwrap();
        st.model.parts.clear();
        st.model.faces = Default::default();
        assert!(st.commit_to_main(&mut s).is_err());
        assert_eq!(s.layers.len(), old_layers + 1);
        assert_eq!(s.undo_stack.len(), history);
    }

    #[test]
    fn fit_scene_keeps_imported_rigid_chain_connected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rig.glb");
        std::fs::write(&path, import::fixtures::joint_chain_glb()).unwrap();
        let (_, mut model) = load(&[path]).unwrap();
        model.parts[0].scale = [1.6; 3];
        model.parts[0].offset = [0.3, 0.1, 0.];
        model.parts[0].angles[2] = 45.;
        model.parts[1].angles[2] = -20.;
        let mut st = Studio::new("Imported rigid chain".into(), model);
        st.fit_objects();
        let m = &st.model;
        assert_eq!(m.parts[1].scale, [1.; 3]);
        let world = m.transforms(None);
        let a = world[0].point(m.faces[0].0[1]);
        let b = world[1].point(m.faces[1].0[0]);
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6));
        let radius = world
            .iter()
            .enumerate()
            .flat_map(|(i, matrix)| {
                m.faces[m.parts[i].start..m.end(i)]
                    .iter()
                    .flat_map(move |(face, _)| {
                        face.iter()
                            .map(|&v| matrix.point(v).iter().map(|c| c * c).sum::<f32>())
                    })
            })
            .fold(0., f32::max)
            .sqrt();
        assert!((radius - 0.44).abs() < 1e-6, "{radius}");
    }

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
                    false,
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

#[cfg(test)]
mod metric_import_tests {
    use super::*;
    fn bounds(model: &Model, parts: std::ops::Range<usize>) -> [Point; 2] {
        let transforms = model.transforms(None);
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in parts {
            for (tri, _) in &model.faces[model.parts[p].start..model.end(p)] {
                for &v in tri {
                    let v = transforms[p].point(v);
                    for k in 0..3 {
                        lo[k] = lo[k].min(v[k]);
                        hi[k] = hi[k].max(v[k]);
                    }
                }
            }
        }
        [lo, hi]
    }
    fn fixture(size: f32, origin: Point) -> Model {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scale.glb");
        std::fs::write(&path, import::fixtures::scaled_glb(size, origin)).unwrap();
        import::load(&[path]).unwrap().1
    }
    #[test]
    fn gltf_append_preserves_authored_sizes_origins_and_camera() {
        let mut scene = Studio::new("Classroom".into(), fixture(6., [0.; 3]));
        let root_geometry = scene.model.faces.clone();
        let root_pose = scene.model.parts[0].pose();
        let camera = (
            scene.pose,
            scene.view,
            scene.zoom,
            scene.pan,
            scene.seq.position,
        );
        let mut incoming = fixture(1., [1., 2., 0.]);
        // Verify translation keys scale alongside geometry and pivot, with
        // existing animation angles and local scales untouched.
        incoming.parts[0].offset = [0.2, 0., 0.];
        let pose = incoming.parts[0].pose();
        incoming.parts[0].keys.push(motion::Key {
            time: 0.,
            pose,
            curve: crate::animation::Curve::Hold,
        });
        scene.add(incoming);
        assert_eq!(scene.model.parts.len(), 2);
        assert_eq!(
            &scene.model.faces[..root_geometry.len()],
            root_geometry.as_slice()
        );
        assert_eq!(scene.model.parts[0].pose(), root_pose);
        assert_eq!(
            (
                scene.pose,
                scene.view,
                scene.zoom,
                scene.pan,
                scene.seq.position
            ),
            camera
        );
        let [lo, hi] = bounds(&scene.model, 0..1);
        let [a, b] = bounds(&scene.model, 1..2);
        assert!(((b[1] - a[1]) / (hi[1] - lo[1]) - 1. / 6.).abs() < 1e-5);
        assert!((scene.model.parts[1].offset[0] - 0.2 / 6.).abs() < 1e-6);
        assert_eq!(
            scene.model.parts[1].keys[0].pose.offset,
            scene.model.parts[1].offset
        );
        // Subsequent imports retain the same anchor, even after save/reopen.
        let bytes = serde_json::to_vec(&scene.model).unwrap();
        let saved = kit::decode(&bytes).unwrap();
        let mut reopened = Studio::new("Saved".into(), saved);
        reopened.add(fixture(2., [0.; 3]));
        let [a, b] = bounds(&reopened.model, 2..3);
        assert!(((b[1] - a[1]) / (hi[1] - lo[1]) - 2. / 6.).abs() < 1e-5);
    }
    #[test]
    fn gltf_larger_append_preserves_scene_and_archive_bounds() {
        let mut scene = Studio::new("Small".into(), fixture(1., [0.; 3]));
        let [lo, hi] = bounds(&scene.model, 0..1);
        scene.add(fixture(10., [0.; 3]));
        assert_eq!(scene.model.parts.len(), 2);
        let [a, b] = bounds(&scene.model, 1..2);
        assert!(((b[1] - a[1]) / (hi[1] - lo[1]) - 10.).abs() < 1e-4);
        assert!(
            scene
                .model
                .faces
                .iter()
                .flat_map(|(f, _)| f.iter().flatten())
                .all(|x| x.abs() <= MAX_AUTHORED_VERTEX)
        );
        let restored = kit::decode(&serde_json::to_vec(&scene.model).unwrap()).unwrap();
        assert_eq!(bounds(&restored, 1..2), [a, b]);
        scene.fit_objects();
        let [lo, hi] = bounds(&scene.model, 0..1);
        scene.add(fixture(2., [0.; 3]));
        let [a, b] = bounds(&scene.model, 2..3);
        assert!(((b[1] - a[1]) / (hi[1] - lo[1]) - 2.).abs() < 1e-4);
    }
    #[test]
    #[ignore = "set EXO_SCALE_ASSET_ROOT to the unpacked real template asset directory"]
    fn actual_classroom_student_metric_proportions() {
        let root = std::path::PathBuf::from(std::env::var_os("EXO_SCALE_ASSET_ROOT").unwrap());
        let room = import::load(&[root.join("worlds/classroom/classroom-native.glb")])
            .unwrap()
            .1;
        let actor = import::load(&[
            root.join("characters/assembled_examples/light_school_uniform_bob_hair.glb")
        ])
        .unwrap()
        .1;
        let room_count = room.parts.len();
        let actor_count = actor.parts.len();
        let separate_room = bounds(&room, 0..room_count);
        let separate_actor = bounds(&actor, 0..actor_count);
        let ratio = |r: [Point; 2], a: [Point; 2]| (a[1][1] - a[0][1]) / (r[1][1] - r[0][1]);
        let unrelated = ratio(separate_room, separate_actor);
        let mut scene = Studio::new("Real room".into(), room);
        scene.add(actor);
        assert_eq!(
            scene.model.parts.len(),
            room_count + actor_count,
            "{}",
            scene.message
        );
        let restored = kit::decode(&serde_json::to_vec(&scene.model).unwrap()).unwrap();
        let actual_room = bounds(&restored, 0..room_count);
        let actual_actor = bounds(&restored, room_count..room_count + actor_count);
        assert_eq!(actual_room, separate_room);
        let corrected = ratio(actual_room, actual_actor);
        assert!(
            (0.47..0.51).contains(&corrected),
            "actor/room ratio: {corrected}"
        );
        assert!(
            unrelated > 2.0,
            "independently normalized old ratio {unrelated}"
        );
        eprintln!(
            "Actual classroom/student: old normalized ratio {unrelated:.4}; authored metric height ratio {corrected:.4}; room {actual_room:?}, actor {actual_actor:?}"
        );
        let image = restored.render([-16., 28., 20.], 768);
        let pixels: Vec<_> = image
            .pixels()
            .iter()
            .flat_map(|p| p.to_array()[..3].to_vec())
            .collect();
        image::save_buffer(
            root.join("metric-classroom-student-qa.jpg"),
            &pixels,
            768,
            768,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}

#[cfg(test)]
mod public_pack_glb_audit {
    use super::*;
    use std::path::{Path, PathBuf};
    fn bounds(model: &Model, range: std::ops::Range<usize>) -> [Point; 2] {
        let transforms = model.transforms(None);
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in range {
            for (tri, _) in &model.faces[model.parts[p].start..model.end(p)] {
                for &v in tri {
                    let v = transforms[p].point(v);
                    assert!(v.iter().all(|x| x.is_finite()));
                    for k in 0..3 {
                        lo[k] = lo[k].min(v[k]);
                        hi[k] = hi[k].max(v[k]);
                    }
                }
            }
        }
        assert!(lo.iter().chain(&hi).all(|v| v.is_finite()));
        [lo, hi]
    }
    fn height(model: &Model, range: std::ops::Range<usize>) -> f32 {
        let [lo, hi] = bounds(model, range);
        hi[1] - lo[1]
    }
    fn source_factor(model: &Model) -> f32 {
        serde_json::to_value(&model.import_normalization).unwrap()["factor"]
            .as_f64()
            .unwrap() as f32
    }
    fn reopen(model: &Model) -> Model {
        let bytes = serde_json::to_vec(model).unwrap();
        assert!(bytes.len() < 64 << 20);
        let restored = kit::decode(&bytes).unwrap();
        assert!(restored.valid_parts());
        assert_eq!(restored.faces, model.faces);
        assert_eq!(restored.parts, model.parts);
        restored
    }
    fn gather(root: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(root).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                gather(&p, out)
            } else if matches!(p.extension().and_then(|e| e.to_str()), Some("glb" | "gltf")) {
                out.push(p)
            }
        }
    }
    #[test]
    #[ignore = "set EXO_PUBLIC_PACK to the verified current loose-folder GLB pack"]
    fn every_public_pack_glb_native_archive_roundtrip() {
        let root = PathBuf::from(std::env::var_os("EXO_PUBLIC_PACK").unwrap());
        let mut files = Vec::new();
        gather(&root, &mut files);
        files.sort();
        let expected = std::env::var("EXO_PUBLIC_PACK_COUNT")
            .ok()
            .map(|v| v.parse::<usize>().unwrap())
            .unwrap_or(19);
        assert_eq!(
            files.len(),
            expected,
            "audit expects every GLB in the verified source inventory"
        );
        for path in files {
            let rel = path.strip_prefix(&root).unwrap();
            let m = load(&[path.clone()])
                .unwrap_or_else(|e| panic!("{}: {e}", rel.display()))
                .1;
            assert!(m.valid_parts(), "{}: invalid part geometry", rel.display());
            assert!(
                m.parts
                    .iter()
                    .all(|p| p.pivot.iter().all(|x| x.is_finite())),
                "{}: nonfinite pivots",
                rel.display()
            );
            let a = bounds(&m, 0..m.parts.len());
            let im = m.render([-16., 28., 20.], 192);
            let visible = im.pixels().iter().filter(|p| p.a() > 0).count();
            assert!(visible > 20, "{}: empty native render", rel.display());
            let restored = reopen(&m);
            assert_eq!(a, bounds(&restored, 0..restored.parts.len()));
            assert_eq!(im.pixels(), restored.render([-16., 28., 20.], 192).pixels());
            eprintln!(
                "PASS {}: {} triangles, {} tracks, {} textures, {} visible pixels, bounds {:?}; {}",
                rel.display(),
                m.faces.len(),
                m.parts.len(),
                m.textures.len(),
                visible,
                a,
                m.import_note
            );
        }
    }
    #[test]
    #[ignore = "set EXO_PUBLIC_PACK to the verified current loose-folder GLB pack"]
    fn public_pack_metric_world_actor_props_both_orders_and_fit() {
        let root = PathBuf::from(std::env::var_os("EXO_PUBLIC_PACK").unwrap());
        let paths = [
            "worlds/classroom/classroom.glb",
            "characters/assembled_examples/light_school_uniform_bob_hair.glb",
            "props/desk/desk.glb",
            "props/chair/chair.glb",
            "props/notebook/notebook.glb",
            "props/pencil/pencil.glb",
        ];
        let models: Vec<_> = paths
            .iter()
            .map(|p| load(&[root.join(p)]).unwrap().1)
            .collect();
        let meters: Vec<_> = models
            .iter()
            .map(|m| height(m, 0..m.parts.len()) / source_factor(m))
            .collect();
        for order in [[0, 1, 2, 3, 4, 5], [1, 0, 2, 3, 4, 5]] {
            let mut scene = Studio::new("Pack metric audit".into(), models[order[0]].clone());
            let mut ranges = vec![(order[0], 0..scene.model.parts.len())];
            for &idx in &order[1..] {
                let first = scene.model.parts.len();
                scene.add(models[idx].clone());
                assert_eq!(
                    scene.model.parts.len(),
                    first + models[idx].parts.len(),
                    "{}",
                    scene.message
                );
                ranges.push((idx, first..scene.model.parts.len()));
            }
            let validate = |m: &Model| {
                let ratio = height(m, ranges[0].1.clone()) / meters[ranges[0].0];
                for (idx, range) in &ranges {
                    let f = height(m, range.clone()) / meters[*idx];
                    assert!(
                        (f / ratio - 1.).abs() < 2e-4,
                        "{} factor {f}, expected {ratio}",
                        paths[*idx]
                    );
                }
                ratio
            };
            let saved = reopen(&scene.model);
            let before = validate(&saved);
            scene.fit_objects();
            let after = validate(&reopen(&scene.model));
            let start = scene.model.parts.len();
            scene.add(models[5].clone());
            let last = height(&scene.model, start..scene.model.parts.len()) / meters[5];
            assert!(
                (last / after - 1.).abs() < 2e-4,
                "after Fit new prop {last} expected {after}"
            );
            eprintln!(
                "PASS metric {} first: meter unit factor {:.6} -> {:.6} after Fit; new prop {:.6}, {} tracks; source heights {:?}",
                paths[order[0]],
                before,
                after,
                last,
                scene.model.parts.len(),
                meters
            );
        }
    }
}
