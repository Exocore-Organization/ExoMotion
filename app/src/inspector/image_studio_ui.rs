//! Native image editing, using actual source pixels and bounded CPU operations.
//! A single isolated worker may process an image at a time. Project mutation
//! always occurs on the UI thread, after checking that the source is still valid.
use super::*;
use crate::image_studio::{self, Operation, Prepared};
use std::sync::{mpsc, Arc, Mutex};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tool {
    #[default]
    Background,
    Character,
    Enhance,
}
impl Tool {
    const ALL: [Self; 3] = [Self::Background, Self::Character, Self::Enhance];
    fn title(self) -> &'static str {
        match self {
            Self::Background => "Remove Background",
            Self::Character => "Remove Character",
            Self::Enhance => "Enhance Image",
        }
    }
    fn action(self) -> &'static str {
        match self {
            Self::Background => "Create cutout",
            Self::Character => "Fill character region",
            Self::Enhance => "Enhance selected image",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Self::Background => Icon::Mask,
            Self::Character => Icon::Eraser,
            Self::Enhance => Icon::Effects,
        }
    }
    fn operation(self) -> Operation {
        match self {
            Self::Background => Operation::RemoveBackground,
            Self::Character => Operation::RemoveCharacter,
            Self::Enhance => Operation::Enhance,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Selection {
    #[default]
    Auto,
    Outline,
    Rig,
}
#[derive(Clone)]
struct Feedback {
    message: String,
    error: bool,
}
#[derive(Clone)]
struct Compare {
    before: String,
    after: String,
}
#[derive(Clone)]
struct Studio {
    source: String,
    tool: Tool,
    selection: Selection,
    outline: Vec<[f32; 2]>,
    scale: u8,
    strength: f32,
    rebuild: bool,
    feedback: Option<Feedback>,
    compare: Option<Compare>,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            source: String::new(),
            tool: Tool::Background,
            selection: Selection::Auto,
            outline: vec![],
            scale: 1,
            strength: 0.65,
            rebuild: false,
            feedback: None,
            compare: None,
        }
    }
}
#[derive(Clone)]
struct Job {
    project: String,
    source: String,
    tool: Tool,
    receiver: Arc<Mutex<mpsc::Receiver<Result<Prepared, String>>>>,
    discard: bool,
}

#[derive(Clone)]
struct RefineUi {
    project: String,
    layer: String,
    draft: Arc<Mutex<image_studio::mask_refine::Draft>>,
    texture: egui::TextureHandle,
    mode: image_studio::mask_refine::BrushMode,
    diameter: f32,
    hardness: f32,
    last: Option<[f32; 2]>,
}
fn refine_key() -> egui::Id {
    egui::Id::unique("image-studio-mask-refinement")
}
fn refine_get(ctx: &egui::Context) -> Option<RefineUi> {
    ctx.data(|d| d.get_temp(refine_key()))
}
fn refine_put(ctx: &egui::Context, v: RefineUi) {
    ctx.data_mut(|d| d.insert_temp(refine_key(), v));
}
pub(crate) fn end_brush_gesture(ctx: &egui::Context) {
    if let Some(mut v) = refine_get(ctx) {
        v.last = None;
        refine_put(ctx, v);
    }
}
fn refine_clear(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<RefineUi>(refine_key());
    });
}
fn make_preview(d: &image_studio::mask_refine::Draft) -> egui::ColorImage {
    let im = d.preview(1024);
    egui::ColorImage::from_rgba_unmultiplied(
        [im.width() as usize, im.height() as usize],
        im.as_raw(),
    )
}
fn refresh_refine(v: &mut RefineUi) {
    if let Ok(d) = v.draft.lock() {
        v.texture
            .set(make_preview(&d), egui::TextureOptions::LINEAR);
    }
}
fn start_refinement(ctx: &egui::Context, s: &mut EditorState) -> Result<(), String> {
    let id = s.selected_layer.clone().ok_or("Select a cutout layer")?;
    let draft = image_studio::mask_refine::Draft::open(s, &id)?;
    let texture = ctx.load_texture(
        "image-mask-refinement",
        make_preview(&draft),
        egui::TextureOptions::LINEAR,
    );
    refine_put(
        ctx,
        RefineUi {
            project: s.project.id.clone(),
            layer: id,
            draft: Arc::new(Mutex::new(draft)),
            texture,
            mode: image_studio::mask_refine::BrushMode::Erase,
            diameter: 45.,
            hardness: 0.8,
            last: None,
        },
    );
    s.playing = false;
    Ok(())
}
fn draw_refinement(ui: &mut egui::Ui, s: &mut EditorState, mut v: RefineUi) {
    use image_studio::mask_refine::BrushMode;
    heading(ui, "Refine Mask");
    note(ui,"Brush the actual cutout on the canvas. Restore brings back original pixels; Erase makes them transparent.");
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 5.) / 2.;
        ui.spacing_mut().item_spacing.x = 5.;
        if option(ui, w, "Erase", v.mode == BrushMode::Erase) {
            v.mode = BrushMode::Erase;
        }
        if option(ui, w, "Restore", v.mode == BrushMode::Restore) {
            v.mode = BrushMode::Restore;
        }
    });
    super::compact::parameter_ruler(ui, "Brush size", &mut v.diameter, 1., 512., 0, " px");
    super::compact::parameter_ruler(ui, "Hardness", &mut v.hardness, 0., 1., 2, "");
    let can_undo = v.draft.lock().is_ok_and(|d| d.can_undo());
    if ui
        .add_enabled(can_undo, egui::Button::new("Undo brush stroke"))
        .clicked()
    {
        if let Ok(mut d) = v.draft.lock() {
            d.undo();
        }
        refresh_refine(&mut v);
    }
    ui.separator();
    let w = (ui.available_width() - 5.) / 2.;
    let mut finish = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        if option(ui, w, "Apply mask", true) {
            let result = v
                .draft
                .lock()
                .map_err(|_| "Mask session unavailable".to_string())
                .and_then(|d| d.commit(s));
            match result {
                Ok(id) => {
                    crate::app::load_project_images(ui.ctx(), s, 2048);
                    s.status = Some("Mask refinement saved".into());
                    s.select_layer(Some(id));
                    s.tab = InspectorTab::ImageStudio;
                    finish = true;
                }
                Err(e) => s.status = Some(e),
            }
        }
        if option(ui, w, "Cancel", false) {
            s.status = Some("Mask changes discarded".into());
            finish = true;
        }
    });
    if finish {
        refine_clear(ui.ctx());
    } else {
        refine_put(ui.ctx(), v);
    }
}
pub(crate) fn refinement_stage(
    ui: &mut egui::Ui,
    s: &mut EditorState,
    bounds: Rect,
    allow_input: bool,
) -> bool {
    if s.tab != InspectorTab::ImageStudio {
        return false;
    }
    let Some(mut v) = refine_get(ui.ctx()) else {
        return false;
    };
    if v.project != s.project.id || s.selected_layer.as_deref() != Some(v.layer.as_str()) {
        refine_clear(ui.ctx());
        return false;
    }
    let Ok(dim) = v.draft.lock().map(|d| d.dimensions()) else {
        return false;
    };
    let aspect = dim[0] as f32 / dim[1].max(1) as f32;
    let fit = crate::viewport::fit_stage(bounds, aspect, 5.);
    let area = Rect::from_center_size(
        fit.center() + crate::viewport::canvas_offset(s, bounds),
        fit.size() * (s.zoom_pct as f32 / 100.),
    );
    let painter = ui.painter_at(bounds);
    painter.rect_filled(bounds, 0., theme::palette().viewport);
    // Paint only the editable image stage; pointer coordinates map to full-resolution source.
    let clip = area.intersect(bounds);
    checker(&painter, clip);
    painter.image(
        v.texture.id(),
        area,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
    let response = ui.interact(
        clip,
        egui::Id::unique(("mask-refine-canvas", &v.layer)),
        if allow_input {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(("mask-refine-rect", &s.project.id)), area));
    if allow_input && (response.clicked() || response.dragged() || response.drag_started()) {
        if let Some(pos) = response
            .interact_pointer_pos()
            .filter(|p| clip.contains(*p))
        {
            let local = ((pos - area.min) / area.size()).clamp(Vec2::ZERO, Vec2::splat(1.));
            let pt = [local.x, local.y];
            let from = v.last.unwrap_or(pt);
            if let Ok(mut draft) = v.draft.lock() {
                if v.last.is_none() {
                    draft.begin_stroke();
                }
                let _ = draft.brush(v.mode, v.diameter, v.hardness, from, pt);
            }
            v.last = Some(pt);
            refresh_refine(&mut v);
            ui.ctx().request_repaint();
        }
    }
    if response.drag_stopped() || response.clicked() || !ui.input(|i| i.pointer.primary_down()) {
        v.last = None;
    }
    if let Some(pos) = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|p| allow_input && clip.contains(*p))
    {
        let radius = v.diameter * 0.5 * area.width() / dim[0].max(1) as f32;
        let c = if v.mode == image_studio::mask_refine::BrushMode::Erase {
            Color32::from_rgb(255, 131, 120)
        } else {
            theme::palette().accent
        };
        painter.circle_stroke(pos, radius.max(2.), Stroke::new(1.5, Color32::BLACK));
        painter.circle_stroke(pos, radius.max(2.), Stroke::new(0.95, c));
    }
    refine_put(ui.ctx(), v);
    true
}
fn state_key(s: &EditorState) -> egui::Id {
    egui::Id::unique(("image-studio", &s.project.id))
}
fn job_key() -> egui::Id {
    egui::Id::unique("image-studio-single-worker")
}
fn state(ctx: &egui::Context, s: &EditorState) -> Studio {
    let mut v = ctx
        .data(|d| d.get_temp::<Studio>(state_key(s)))
        .unwrap_or_default();
    let selected = s.selected_layer.as_deref().unwrap_or_default();
    if v.source != selected {
        v = Studio {
            source: selected.to_owned(),
            ..Default::default()
        };
    }
    v
}
fn save(ctx: &egui::Context, s: &EditorState, v: Studio) {
    ctx.data_mut(|d| d.insert_temp(state_key(s), v));
}
fn job(ctx: &egui::Context) -> Option<Job> {
    ctx.data(|d| d.get_temp(job_key()))
}
fn put_job(ctx: &egui::Context, value: Job) {
    ctx.data_mut(|d| d.insert_temp(job_key(), value));
}
fn clear_job(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<Job>(job_key());
    });
}
pub(crate) fn usable(layer: &Layer) -> bool {
    crate::portrait::usable(layer)
}
pub(crate) fn open(ctx: &egui::Context, s: &mut EditorState, id: String, tool: Tool) {
    s.select_layer(Some(id.clone()));
    s.tab = InspectorTab::ImageStudio;
    s.inspector_open = true;
    save(
        ctx,
        s,
        Studio {
            source: id,
            tool,
            ..Default::default()
        },
    );
}
fn report(s: &mut EditorState, v: &mut Studio, result: Result<String, String>) {
    let (message, error) = match result {
        Ok(message) => (message, false),
        Err(message) => (message, true),
    };
    s.status = Some(message.clone());
    v.feedback = Some(Feedback { message, error });
}

fn enqueue(
    ctx: &egui::Context,
    s: &EditorState,
    v: &Studio,
    outline: &[[f32; 2]],
) -> Result<(), String> {
    if job(ctx).is_some() {
        return Err("An image is already processing. Wait for it to finish.".into());
    }
    let req = image_studio::request(
        s,
        &v.source,
        if v.tool == Tool::Character && v.rebuild {
            Operation::RebuildBackground
        } else {
            v.tool.operation()
        },
        outline,
        v.scale,
        v.strength,
    )?;
    let (tx, rx) = mpsc::sync_channel(1);
    let wake = ctx.clone();
    std::thread::Builder::new()
        .name("exo-image-studio".into())
        .spawn(move || {
            let result = image_studio::process(req);
            let _ = tx.send(result);
            wake.request_repaint();
        })
        .map_err(|error| format!("Could not start image worker: {error}"))?;
    put_job(
        ctx,
        Job {
            project: s.project.id.clone(),
            source: v.source.clone(),
            tool: v.tool,
            receiver: Arc::new(Mutex::new(rx)),
            discard: false,
        },
    );
    Ok(())
}

/// Poll on the main native editor loop. Leaving the image tool, switching the
/// project or changing the source cancels the pending commit, not just its UI.
pub(crate) fn poll(ctx: &egui::Context, s: &mut EditorState) {
    if let Some(v) = refine_get(ctx) {
        if s.tab != InspectorTab::ImageStudio
            || !s.inspector_open
            || v.draft.lock().map_or(true, |d| !d.matches(s))
        {
            refine_clear(ctx);
        }
    }
    let Some(mut active) = job(ctx) else {
        return;
    };
    if active.project != s.project.id
        || s.tab != InspectorTab::ImageStudio
        || !s.inspector_open
        || s.selected_layer.as_deref() != Some(active.source.as_str())
    {
        if !active.discard {
            active.discard = true;
            put_job(ctx, active.clone());
        }
    }
    let message = match active.receiver.lock() {
        Ok(rx) => match rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("Image processing was interrupted".into()))
            }
        },
        Err(_) => Some(Err("Image worker is unavailable".into())),
    };
    let Some(message) = message else {
        return;
    };
    clear_job(ctx);
    if active.discard {
        ctx.request_repaint();
        return;
    }
    let mut v = state(ctx, s);
    match message.and_then(|prepared| image_studio::commit(s, prepared)) {
        Ok(id) => {
            let message = s
                .status
                .clone()
                .unwrap_or_else(|| "New image layer created · original preserved".into());
            // The source preview may have been cloned by duplicate_layer.
            // Decode the actual committed result rather than displaying a
            // copy of the old texture as a fake "after".
            s.image_previews.remove(&id);
            crate::app::load_project_images(ctx, s, 2048);
            s.select_layer(Some(id.clone()));
            s.tab = InspectorTab::ImageStudio;
            s.inspector_open = true;
            s.playing = false;
            v.source = id.clone();
            v.tool = active.tool;
            v.outline.clear();
            v.selection = Selection::Auto;
            v.compare = Some(Compare {
                before: active.source,
                after: id,
            });
            report(s, &mut v, Ok(message));
        }
        Err(error) => report(s, &mut v, Err(error)),
    }
    save(ctx, s, v);
    ctx.request_repaint();
}
fn text_fit(
    p: &egui::Painter,
    label: &str,
    at: Pos2,
    align: Align2,
    width: f32,
    size: f32,
    color: Color32,
) {
    let mut font = theme::font_medium(size);
    let actual = p
        .layout_no_wrap(label.to_owned(), font.clone(), color)
        .size()
        .x;
    if actual > width.max(1.) {
        font.size = (size * width.max(1.) / actual).max(8.);
    }
    p.text(at, align, label, font, color);
}
fn note(ui: &mut egui::Ui, message: &str) {
    ui.label(
        egui::RichText::new(message)
            .font(theme::font_regular(10.5))
            .color(theme::palette().text_muted),
    );
}
fn heading(ui: &mut egui::Ui, message: &str) {
    ui.label(
        egui::RichText::new(message)
            .font(theme::font_bold(12.))
            .color(theme::palette().text),
    );
}
fn tool_tabs(ui: &mut egui::Ui, v: &mut Studio) {
    let p = theme::palette();
    let gap = 5.;
    let w = (ui.available_width() - 2. * gap) / 3.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for tool in Tool::ALL {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w.max(1.), 50.), Sense::click());
            let paint = ui.painter_at(r);
            let active = v.tool == tool;
            paint.rect_filled(
                r,
                8.,
                if active {
                    p.nav_active_bg
                } else if resp.hovered() {
                    p.surface_hover
                } else {
                    p.surface
                },
            );
            if active {
                paint.rect_stroke(
                    r,
                    8.,
                    Stroke::new(1., p.accent_dark),
                    egui::StrokeKind::Inside,
                );
            }
            let color = if active { p.accent } else { p.text_muted };
            widgets::paint_icon(
                &paint,
                tool.icon(),
                Rect::from_center_size(Pos2::new(r.center().x, r.top() + 17.), Vec2::splat(21.)),
                color,
            );
            text_fit(
                &paint,
                tool.title(),
                r.center_bottom() - Vec2::Y * 6.,
                Align2::CENTER_BOTTOM,
                r.width() - 5.,
                11.,
                color,
            );
            if resp.on_hover_text(tool.title()).clicked() {
                v.tool = tool;
                v.feedback = None;
                v.compare = None;
            }
        }
    });
}
fn option(ui: &mut egui::Ui, width: f32, label: &str, active: bool) -> bool {
    let p = theme::palette();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width.max(1.), 30.), Sense::click());
    let paint = ui.painter_at(r);
    paint.rect_filled(
        r,
        6.,
        if active {
            p.nav_active_bg
        } else if resp.hovered() {
            p.surface_hover
        } else {
            p.surface
        },
    );
    if active {
        paint.rect_stroke(
            r,
            6.,
            Stroke::new(1., p.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
    text_fit(
        &paint,
        label,
        r.center(),
        Align2::CENTER_CENTER,
        r.width() - 4.,
        11.,
        if active { p.accent } else { p.text },
    );
    resp.clicked()
}
fn checker(p: &egui::Painter, area: Rect) {
    let palette = theme::palette();
    p.rect_filled(area, 4., palette.panel_alt);
    let side = 10.;
    let nx = (area.width() / side).ceil().max(1.) as usize;
    let ny = (area.height() / side).ceil().max(1.) as usize;
    for y in 0..ny {
        for x in 0..nx {
            if (x + y) % 2 == 0 {
                let r = Rect::from_min_size(
                    area.min + egui::vec2(x as f32 * side, y as f32 * side),
                    Vec2::splat(side),
                )
                .intersect(area);
                p.rect_filled(r, 0., palette.surface_hover);
            }
        }
    }
}
fn art_preview(ui: &egui::Ui, area: Rect, texture: &egui::TextureHandle, dim: [u32; 2]) -> Rect {
    let ar = dim[0].max(1) as f32 / dim[1].max(1) as f32;
    let size = if ar > area.width() / area.height().max(1.) {
        Vec2::new(area.width(), area.width() / ar)
    } else {
        Vec2::new(area.height() * ar, area.height())
    };
    let r = Rect::from_center_size(area.center(), size);
    let painter = ui.painter_at(area);
    checker(&painter, r);
    painter.image(
        texture.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
    r
}
const MAX_OUTLINE: usize = 48;
fn outline_view(ui: &mut egui::Ui, s: &EditorState, v: &mut Studio) {
    let Some((texture, dim)) = s.image_previews.get(&v.source) else {
        note(ui, "Preparing source preview…");
        return;
    };
    ui.horizontal(|ui| {
        heading(ui, &format!("Outline · {}/48 points", v.outline.len()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Clear").clicked() {
                v.outline.clear();
            }
            if ui.small_button("Undo point").clicked() {
                v.outline.pop();
            }
        });
    });
    let desired: f32 = if ui.ctx().content_rect().width() > 600. {
        190.
    } else if v.tool == Tool::Character {
        104.
    } else {
        132.
    };
    let visible = ui.clip_rect().bottom() - ui.cursor().top() - 22.;
    let height = desired.min(visible.max(64.));
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let r = art_preview(ui, area, texture, *dim);
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::unique(("image-studio-outline-rect", &s.project.id)),
            r,
        )
    });
    let resp = ui.interact(
        r,
        egui::Id::unique(("image-studio-outline", &s.project.id, &v.source)),
        Sense::click_and_drag(),
    );
    if (resp.clicked() || resp.dragged()) && v.outline.len() < MAX_OUTLINE {
        if let Some(pos) = resp.interact_pointer_pos().filter(|p| r.contains(*p)) {
            let local = ((pos - r.min) / r.size()).clamp(Vec2::ZERO, Vec2::splat(1.));
            if v.outline
                .last()
                .is_none_or(|p| egui::vec2(p[0] - local.x, p[1] - local.y).length() > 0.025)
            {
                v.outline.push([local.x, local.y]);
            }
        }
    }
    let paint = ui.painter_at(r);
    let p = theme::palette();
    let mut points: Vec<_> = v
        .outline
        .iter()
        .map(|p| r.lerp_inside(egui::vec2(p[0], p[1])))
        .collect();
    if points.len() >= 3 {
        points.push(points[0]);
    }
    if points.len() >= 2 {
        paint.add(egui::Shape::line(points.clone(), Stroke::new(2., p.accent)));
    }
    for point in points.iter().take(v.outline.len()) {
        paint.circle_filled(*point, 3.5, p.accent);
        paint.circle_stroke(*point, 4.5, Stroke::new(1., Color32::WHITE));
    }
    note(
        ui,
        "Tap or drag around the character. The polygon closes automatically after 3 points.",
    );
}
#[cfg(test)]
pub(crate) fn worker_busy(ctx: &egui::Context) -> bool {
    job(ctx).is_some()
}
#[cfg(test)]
pub(crate) fn outline_test_rect(ctx: &egui::Context, s: &EditorState) -> Option<Rect> {
    ctx.data(|d| {
        d.get_temp(egui::Id::unique((
            "image-studio-outline-rect",
            &s.project.id,
        )))
    })
}
fn selected_outline<'a>(s: &'a EditorState, v: &'a Studio) -> &'a [[f32; 2]] {
    match v.selection {
        Selection::Auto => &[],
        Selection::Outline => &v.outline,
        Selection::Rig => s
            .selected()
            .and_then(|l| l.portrait.as_ref())
            .map(|rig| rig.motion_region.as_slice())
            .unwrap_or(&[]),
    }
}
fn character_mode(ui: &mut egui::Ui, v: &mut Studio) {
    let width = (ui.available_width() - 5.) / 2.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        if option(ui, width, "Fill missing", !v.rebuild) {
            v.rebuild = false;
            v.compare = None;
        }
        if option(ui, width, "Rebuild background", v.rebuild) {
            v.rebuild = true;
            v.compare = None;
        }
    });
}
fn region_controls(ui: &mut egui::Ui, s: &EditorState, v: &mut Studio) {
    heading(ui, "Subject selection");
    let rig = s
        .selected()
        .and_then(|l| l.portrait.as_ref())
        .is_some_and(|r| (3..=MAX_OUTLINE).contains(&r.motion_region.len()));
    if v.selection == Selection::Rig && !rig {
        v.selection = Selection::Auto;
    }
    let count = if rig { 3 } else { 2 };
    let gap = 5.;
    let width = (ui.available_width() - gap * (count - 1) as f32) / count as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if option(ui, width, "Auto", v.selection == Selection::Auto) {
            v.selection = Selection::Auto;
            v.compare = None;
        }
        if option(ui, width, "Outline", v.selection == Selection::Outline) {
            v.selection = Selection::Outline;
            v.compare = None;
        }
        if rig && option(ui, width, "Rig outline", v.selection == Selection::Rig) {
            v.selection = Selection::Rig;
            v.compare = None;
        }
    });
    match v.selection {
        Selection::Outline => outline_view(ui, s, v),
        Selection::Auto => note(
            ui,
            if rig {
                "Uses the existing rig outline when available. Choose Outline to override."
            } else {
                "Estimates the subject automatically. Use Outline for a precise boundary."
            },
        ),
        Selection::Rig => note(ui, "Uses the current portrait motion-region outline."),
    }
}
fn enhance_controls(ui: &mut egui::Ui, v: &mut Studio) {
    heading(ui, "Output scale");
    let width = (ui.available_width() - 5.) / 2.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        if option(ui, width, "1× original", v.scale == 1) {
            v.scale = 1;
        }
        if option(ui, width, "2× upscale", v.scale == 2) {
            v.scale = 2;
        }
    });
    let mut strength = v.strength * 100.;
    if super::compact::parameter_ruler(ui, "Strength", &mut strength, 0., 100., 0, "%").changed() {
        v.strength = strength / 100.;
    }
    note(
        ui,
        "Enhances existing detail and contrast; it does not invent missing features.",
    );
}
fn compare(ui: &mut egui::Ui, s: &EditorState, v: &Studio) {
    let Some(c) = &v.compare else {
        return;
    };
    let before = s.image_previews.get(&c.before);
    let after = s.image_previews.get(&c.after);
    let (Some((b, bd)), Some((a, ad))) = (before, after) else {
        note(ui, "Preparing processed preview…");
        return;
    };
    heading(ui, "Actual processed pixels");
    let gap = 6.;
    let width = (ui.available_width() - gap) / 2.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (label, texture, dim) in [("Original", b, *bd), ("Result", a, *ad)] {
            ui.vertical(|ui| {
                ui.set_width(width);
                let (r, _) = ui.allocate_exact_size(
                    Vec2::new(
                        width,
                        if ui.ctx().content_rect().width() > 600. {
                            128.
                        } else if v.tool == Tool::Enhance {
                            58.
                        } else {
                            78.
                        },
                    ),
                    Sense::hover(),
                );
                art_preview(ui, r, texture, dim);
                let p = theme::palette();
                ui.label(
                    egui::RichText::new(label)
                        .font(theme::font_medium(10.5))
                        .color(p.text_muted),
                );
            });
        }
    });
}
fn feedback_ui(ui: &mut egui::Ui, v: &Studio) {
    let Some(f) = &v.feedback else {
        return;
    };
    let p = theme::palette();
    egui::Frame::new()
        .fill(if f.error {
            p.danger_soft
        } else {
            p.nav_active_bg
        })
        .corner_radius(7.)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(&f.message)
                    .font(theme::font_medium(11.))
                    .color(if f.error { p.text } else { p.accent }),
            );
        });
}
pub(crate) fn draw(ui: &mut egui::Ui, s: &mut EditorState) {
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(if mobile{8}else{14},6)).show(ui,|ui|{
        let Some(layer)=s.selected()else{note(ui,"Select a still image in the timeline.");return;};
        if !usable(layer){note(ui,"Image Studio supports embedded PNG, JPEG and WebP still images.");return;}
        if let Some(refine)=refine_get(ui.ctx()) {
            if refine.project==s.project.id&&s.selected_layer.as_deref()==Some(refine.layer.as_str()) {
                draw_refinement(ui,s,refine);return;
            }
        }
        if job(ui.ctx()).is_none() && super::sprite_animation_ui::draw_if_open(ui,s) { return; }
        let mut v=state(ui.ctx(),s);
        let active=job(ui.ctx());
        let busy=active.is_some();
        if let Some(active)=&active {
            ui.horizontal(|ui|{
                ui.add(egui::Spinner::new().size(18.));
                heading(ui,if active.discard{"Finishing canceled work…"}else{"Processing image…"});
            });
            note(ui,if active.discard{"No result will be added. Wait for the active worker to finish."}else{"Processing real image pixels. The original layer stays unchanged until completion."});
            if !active.discard&&ui.button("Discard result").clicked(){
                let mut canceled=active.clone();canceled.discard=true;put_job(ui.ctx(),canceled);
                report(s,&mut v,Ok("Result discarded".into()));
            }
        }else{
            tool_tabs(ui,&mut v);
            ui.separator();
            // Keep the action reachable while long manual-outline or result
            // previews scroll independently of the fixed tool header.
            let content_height=(ui.available_height()-42.).max(30.);
            egui::ScrollArea::vertical().id_salt(("image-studio-page",v.tool as u8)).max_height(content_height).auto_shrink([false,false]).show(ui,|ui|{
                ui.spacing_mut().item_spacing.y=5.;
                feedback_ui(ui,&v);
                compare(ui,s,&v);
                if v.tool==Tool::Background && image_studio::mask_refine::available(s,&v.source) {
                    if option(ui,ui.available_width(),"Refine Mask · Erase / Restore",false){
                        match start_refinement(ui.ctx(),s){Ok(())=>ui.ctx().request_repaint(),Err(e)=>report(s,&mut v,Err(e))}
                    }
                }
                match v.tool{
                    Tool::Background=>{
                        if v.selection != Selection::Outline {
                            heading(ui,"Keep the subject");
                            note(ui,"Replace the surrounding background with transparency.");
                        }
                        region_controls(ui,s,&mut v);
                    }
                    Tool::Character=>{
                        if v.selection != Selection::Outline {
                            heading(ui,"Remove and fill");
                        }
                        character_mode(ui,&mut v);
                        if v.selection != Selection::Outline {
                            note(ui,if v.rebuild {
                                "Creates a new defocused background from sampled color and texture. It does not recreate the original architecture."
                            } else {
                                "Fill the subject area with nearby image pixels. Complex details may be approximate."
                            });
                        } else if v.rebuild {
                            note(ui,"New background · original architecture not reconstructed.");
                        }
                        region_controls(ui,s,&mut v);
                    }
                    Tool::Enhance=>{
                        if v.compare.is_none(){heading(ui,"Improve image detail");note(ui,"Adjust clarity and optionally upscale the existing image.");}
                        enhance_controls(ui,&mut v);
                    }
                }
            });
            let outline=selected_outline(s,&v).to_vec();
            let ready=v.tool==Tool::Enhance||v.selection==Selection::Auto||(3..=MAX_OUTLINE).contains(&outline.len());
            let p=theme::palette();
            let button=egui::Button::new(egui::RichText::new(if v.tool==Tool::Character&&v.rebuild {"Rebuild background image"}else{v.tool.action()}).font(theme::font_bold(12.)).color(if ready{p.accent}else{p.text_dim})).fill(p.nav_active_bg).stroke(Stroke::new(1.,p.accent_dark)).min_size(Vec2::new(ui.available_width(),34.));
            if ui.add_enabled(ready&&!busy,button).clicked(){
                match enqueue(ui.ctx(),s,&v,&outline){
                    Ok(())=>{v.feedback=None;s.playing=false;s.status=Some("Processing image…".into());}
                    Err(e)=>report(s,&mut v,Err(e)),
                }
                ui.ctx().request_repaint();
            }
        }
        save(ui.ctx(),s,v);
    });
}

#[cfg(test)]
pub(crate) fn refinement_changed(ctx: &egui::Context) -> bool {
    refine_get(ctx)
        .and_then(|v| v.draft.lock().ok().map(|d| d.changed()))
        .unwrap_or(false)
}
#[cfg(test)]
pub(crate) fn capture_refine(ctx: &egui::Context, s: &mut EditorState) -> Result<(), String> {
    start_refinement(ctx, s)
}
#[cfg(test)]
pub(crate) fn capture_comparison(
    ctx: &egui::Context,
    s: &EditorState,
    before: String,
    after: String,
    tool: Tool,
    rebuild: bool,
) {
    save(
        ctx,
        s,
        Studio {
            source: after.clone(),
            tool,
            rebuild,
            compare: Some(Compare { before, after }),
            ..Default::default()
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn fixture() -> EditorState {
        let project = exomotion_shared::project::Project::new(
            "studio-cancel",
            "Cancel",
            64,
            64,
            exomotion_shared::project::FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        let mut s = EditorState::new(project, None);
        s.add_layer(LayerKind::Media, "Source", "media", Color32::WHITE);
        let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([120, 170, 210, 255]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        s.selected_mut().unwrap().source = Some(
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(encoded.into_inner())
            )
            .into(),
        );
        s.tab = InspectorTab::ImageStudio;
        s.inspector_open = true;
        s
    }
    #[test]
    fn image_studio_worker_discard_and_stale_source_protect_project() {
        for leave in [true, false] {
            let ctx = egui::Context::default();
            let mut s = fixture();
            let id = s.selected_layer.clone().unwrap();
            let old = s.selected().unwrap().source.clone();
            let v = Studio {
                source: id.clone(),
                tool: Tool::Enhance,
                scale: 2,
                ..Default::default()
            };
            enqueue(&ctx, &s, &v, &[]).unwrap();
            assert!(
                enqueue(&ctx, &s, &v, &[]).is_err(),
                "worker concurrency is bounded"
            );
            if leave {
                s.tab = InspectorTab::LayerActions;
            } else {
                s.selected_mut().unwrap().source = Some("data:image/png;base64,changed".into());
            }
            for _ in 0..240 {
                poll(&ctx, &mut s);
                if job(&ctx).is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(job(&ctx).is_none());
            assert_eq!(
                s.layers.len(),
                1,
                "discarded/stale result must not create a layer"
            );
            assert_eq!(s.selected_layer.as_deref(), Some(id.as_str()));
            if leave {
                assert_eq!(s.selected().unwrap().source, old);
            } else {
                assert!(s
                    .status
                    .as_deref()
                    .is_some_and(|message| message.contains("Source image changed")));
            }
        }
    }
}
