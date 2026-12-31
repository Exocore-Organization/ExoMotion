//! Native Portrait Rig inspector and viewport control board.
use super::*;
use crate::portrait::{PortraitRig, Pose, CONTROL_NAMES, POINT_NAMES};
use crate::state::FillMediaFit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Controls,
    Poses,
    Motion,
    Video,
    Settings,
}
impl Page {
    const ALL: [Self; 5] = [
        Self::Controls,
        Self::Poses,
        Self::Motion,
        Self::Video,
        Self::Settings,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Controls => "Controls",
            Self::Poses => "Poses",
            Self::Motion => "Motion",
            Self::Video => "Video",
            Self::Settings => "Settings",
        }
    }
}
#[derive(Clone)]
struct Feedback {
    text: String,
    error: bool,
}
#[derive(Clone)]
struct UiState {
    page: Page,
    selected: usize,
    controls: bool,
    adjust: bool,
    draw_region: bool,
    region_draft: Vec<[f32; 2]>,
    duration: f32,
    pending_refresh: bool,
    feedback: Option<Feedback>,
}
impl Default for UiState {
    fn default() -> Self {
        Self {
            page: Page::Controls,
            selected: 0,
            controls: true,
            adjust: false,
            draw_region: false,
            region_draft: vec![],
            duration: 2.,
            pending_refresh: false,
            feedback: None,
        }
    }
}
fn key(s: &EditorState) -> egui::Id {
    egui::Id::unique(("portrait-control-board", &s.project.id))
}
fn settings(ctx: &egui::Context, s: &EditorState) -> UiState {
    ctx.data(|d| d.get_temp(key(s))).unwrap_or_default()
}
fn save_settings(ctx: &egui::Context, s: &EditorState, v: UiState) {
    ctx.data_mut(|d| d.insert_temp(key(s), v));
}
fn local_time(s: &EditorState, l: &Layer) -> f32 {
    (s.playhead_sec - l.start_sec).clamp(0., (l.end_sec - l.start_sec - 1. / s.fps()).max(0.))
}
fn apply(s: &mut EditorState, pose: Pose, keyed: bool) -> Result<(), String> {
    let l = s.selected().ok_or("Select a portrait")?;
    let time = local_time(s, l);
    let r = s
        .selected_mut()
        .and_then(|l| l.portrait.as_mut())
        .ok_or("Create a portrait rig first")?;
    if keyed || !r.keys.is_empty() {
        r.put(time, pose)?
    } else {
        r.base = pose;
    }
    s.dirty = true;
    s.playing = false;
    Ok(())
}
fn feedback(s: &mut EditorState, v: &mut UiState, result: Result<String, String>) {
    let (text, error) = match result {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    s.status = Some(text.clone());
    v.feedback = Some(Feedback { text, error });
}
fn pose_action(s: &mut EditorState, v: &mut UiState, pose: Pose, keyed: bool, label: &str) {
    let before = s.snapshot();
    let result = apply(s, pose, keyed).map(|()| {
        s.record_snapshot(before);
        label.to_owned()
    });
    feedback(s, v, result);
}
fn refresh_landmarks(s: &mut EditorState, v: &mut UiState) {
    if !v.pending_refresh {
        return;
    }
    let Some(id) = s.selected_layer.clone() else {
        return;
    };
    v.pending_refresh = false;
    let result = crate::portrait::refresh_expressions(s, &id)
        .map(|n| format!("Landmarks updated · {n} expression patches"));
    feedback(s, v, result);
}
fn choose_page(s: &mut EditorState, v: &mut UiState, page: Page) {
    if page != v.page {
        v.feedback = None;
        refresh_landmarks(s, v);
        v.page = page;
        v.adjust = false;
        v.draw_region = false;
    }
}

fn paint_path(p: &egui::Painter, center: Pos2, scale: f32, stroke: Stroke, points: &[[f32; 2]]) {
    p.add(egui::Shape::line(
        points
            .iter()
            .map(|[x, y]| center + egui::vec2(*x, *y) * scale)
            .collect(),
        stroke,
    ));
}
fn paint_face(p: &egui::Painter, rect: Rect, expression: &str, color: Color32, accent: Color32) {
    let c = rect.center();
    let k = rect.width().min(rect.height()) * 0.45;
    let point = |x, y| c + egui::vec2(x, y) * k;
    let stroke = Stroke::new((k * 0.105).clamp(1.1, 1.8), color);
    let path = |points: &[[f32; 2]]| paint_path(p, c, k, stroke, points);
    let oval = |x: f32, y: f32, rx: f32, ry: f32| {
        let points = (0..=24)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 24.;
                [x + rx * a.cos(), y + ry * a.sin()]
            })
            .collect::<Vec<_>>();
        path(&points);
    };
    let dot = |x, y, r: f32| {
        p.circle_filled(point(x, y), r * k, color);
    };
    p.circle_stroke(c, k, stroke);
    // Separate brow, eyelid, pupil and mouth silhouettes keep each of the ten
    // expression presets recognizable, even at small mobile scale.
    match expression {
        "happy" => {
            path(&[[-0.63, -0.43], [-0.43, -0.5], [-0.25, -0.45]]);
            path(&[[0.25, -0.45], [0.43, -0.5], [0.63, -0.43]]);
            dot(-0.39, -0.22, 0.105);
            dot(0.39, -0.22, 0.105);
            path(&[
                [-0.44, 0.19],
                [-0.24, 0.39],
                [0., 0.47],
                [0.24, 0.39],
                [0.44, 0.19],
            ]);
        }
        "laughing" => {
            path(&[[-0.62, -0.08], [-0.43, -0.36], [-0.24, -0.08]]);
            path(&[[0.24, -0.08], [0.43, -0.36], [0.62, -0.08]]);
            path(&[
                [-0.43, 0.16],
                [0.43, 0.16],
                [0.32, 0.43],
                [0.08, 0.59],
                [-0.18, 0.56],
                [-0.37, 0.38],
                [-0.43, 0.16],
            ]);
            path(&[[-0.22, 0.49], [0., 0.37], [0.22, 0.49]]);
        }
        "sad" => {
            path(&[[-0.66, -0.32], [-0.43, -0.45], [-0.22, -0.53]]);
            path(&[[0.22, -0.53], [0.43, -0.45], [0.66, -0.32]]);
            dot(-0.39, -0.18, 0.095);
            dot(0.39, -0.18, 0.095);
            path(&[
                [-0.37, 0.46],
                [-0.18, 0.27],
                [0., 0.23],
                [0.18, 0.27],
                [0.37, 0.46],
            ]);
            p.add(egui::Shape::convex_polygon(
                vec![
                    point(0.59, -0.03),
                    point(0.46, 0.21),
                    point(0.51, 0.33),
                    point(0.65, 0.32),
                    point(0.7, 0.2),
                ],
                accent,
                Stroke::NONE,
            ));
        }
        "angry" => {
            path(&[[-0.66, -0.47], [-0.22, -0.21]]);
            path(&[[0.22, -0.21], [0.66, -0.47]]);
            dot(-0.37, -0.05, 0.11);
            dot(0.37, -0.05, 0.11);
            path(&[
                [-0.43, 0.43],
                [-0.21, 0.22],
                [0., 0.2],
                [0.21, 0.22],
                [0.43, 0.43],
            ]);
            path(&[[-0.09, -0.51], [-0.04, -0.34]]);
            path(&[[0.09, -0.51], [0.04, -0.34]]);
        }
        "surprised" => {
            path(&[[-0.61, -0.54], [-0.41, -0.64], [-0.22, -0.54]]);
            path(&[[0.22, -0.54], [0.41, -0.64], [0.61, -0.54]]);
            oval(-0.38, -0.16, 0.15, 0.2);
            oval(0.38, -0.16, 0.15, 0.2);
            dot(-0.38, -0.16, 0.055);
            dot(0.38, -0.16, 0.055);
            oval(0., 0.43, 0.21, 0.26);
        }
        "shy" => {
            path(&[[-0.62, -0.43], [-0.42, -0.5], [-0.22, -0.44]]);
            path(&[[0.22, -0.44], [0.42, -0.5], [0.62, -0.43]]);
            dot(-0.27, -0.12, 0.095);
            dot(0.49, -0.12, 0.095);
            path(&[[-0.2, 0.29], [0., 0.39], [0.18, 0.29]]);
            let blush = Stroke::new(stroke.width, accent);
            for x in [-0.68, -0.52, 0.43, 0.59] {
                p.line_segment([point(x, 0.09), point(x - 0.1, 0.26)], blush);
            }
        }
        "wink" => {
            dot(-0.39, -0.2, 0.11);
            path(&[[0.22, -0.13], [0.41, -0.32], [0.62, -0.12]]);
            path(&[[-0.36, 0.16], [-0.15, 0.34], [0.08, 0.42], [0.37, 0.21]]);
            path(&[[-0.63, -0.44], [-0.43, -0.49], [-0.25, -0.42]]);
        }
        "sleepy" => {
            path(&[[-0.62, -0.23], [-0.41, -0.11], [-0.22, -0.23]]);
            path(&[[0.22, -0.23], [0.41, -0.11], [0.62, -0.23]]);
            path(&[[-0.5, 0.01], [-0.32, -0.08]]);
            path(&[[0.5, 0.01], [0.32, -0.08]]);
            oval(0., 0.39, 0.16, 0.105);
            paint_path(
                p,
                c,
                k,
                Stroke::new(stroke.width, accent),
                &[[0.59, -0.69], [0.86, -0.69], [0.65, -0.91], [0.89, -0.91]],
            );
        }
        "smug" => {
            path(&[[-0.63, -0.42], [-0.43, -0.34], [-0.25, -0.29]]);
            path(&[[0.22, -0.47], [0.40, -0.57], [0.62, -0.55]]);
            path(&[[-0.61, -0.13], [-0.23, -0.09]]);
            path(&[[0.20, -0.14], [0.60, -0.25]]);
            dot(-0.27, -0.02, 0.08);
            dot(0.48, -0.11, 0.08);
            path(&[[-0.36, 0.34], [-0.12, 0.43], [0.16, 0.36], [0.43, 0.12]]);
        }
        _ => {
            path(&[[-0.62, -0.43], [-0.24, -0.43]]);
            path(&[[0.24, -0.43], [0.62, -0.43]]);
            dot(-0.39, -0.16, 0.1);
            dot(0.39, -0.16, 0.1);
            path(&[[-0.3, 0.36], [0.3, 0.36]]);
        }
    }
}
fn paint_motion(p: &egui::Painter, rect: Rect, kind: &str, color: Color32, accent: Color32) {
    let c = rect.center();
    let k = rect.width().min(rect.height()) * 0.44;
    let stroke = Stroke::new(1.6, color);
    let path = |points: &[[f32; 2]]| paint_path(p, c, k, stroke, points);
    let point = |x, y| c + egui::vec2(x, y) * k;
    match kind {
        "yes" => {
            path(&[[-0.73, 0.02], [-0.22, 0.55], [0.76, -0.55]]);
        }
        "no" => {
            path(&[[-0.65, -0.65], [0.65, 0.65]]);
            path(&[[0.65, -0.65], [-0.65, 0.65]]);
        }
        "talk" => {
            let r =
                Rect::from_center_size(c - egui::vec2(0., k * 0.12), Vec2::new(1.64 * k, 1.12 * k));
            p.rect_stroke(r, 4., stroke, egui::StrokeKind::Inside);
            path(&[[-0.42, 0.44], [-0.53, 0.81], [-0.03, 0.44]]);
            for x in [-0.35, 0., 0.35] {
                p.circle_filled(point(x, -0.12), 0.085 * k, color);
            }
        }
        "dance" => widgets::paint_icon(p, Icon::Music, rect.shrink(2.), color),
        "look-around" => {
            path(&[
                [-0.83, 0.06],
                [-0.43, -0.35],
                [0., -0.48],
                [0.43, -0.35],
                [0.83, 0.06],
                [0.43, 0.47],
                [0., 0.60],
                [-0.43, 0.47],
                [-0.83, 0.06],
            ]);
            p.circle_stroke(point(0., 0.06), k * 0.22, stroke);
            paint_path(
                p,
                c,
                k,
                Stroke::new(1.2, accent),
                &[[-0.45, -0.75], [0.45, -0.75], [0.24, -0.98]],
            );
            paint_path(
                p,
                c,
                k,
                Stroke::new(1.2, accent),
                &[[-0.45, -0.75], [-0.24, -0.98]],
            );
        }
        "laugh" => paint_face(p, rect, "laughing", color, accent),
        "sway" => {
            path(&[
                [-0.82, -0.1],
                [-0.48, -0.50],
                [-0.06, -0.58],
                [0.39, -0.34],
                [0.82, 0.13],
            ]);
            path(&[[0.82, 0.13], [0.38, 0.07], [0.67, -0.25]]);
            path(&[[-0.82, -0.1], [-0.4, -0.04], [-0.66, -0.46]]);
            path(&[[-0.58, 0.53], [0., 0.65], [0.58, 0.53]]);
        }
        "body-sway" => {
            // Torso silhouette with a subtle bidirectional motion arrow.
            p.circle_stroke(point(0., -0.61), 0.21 * k, stroke);
            path(&[
                [-0.27, -0.32],
                [-0.62, -0.14],
                [-0.50, 0.2],
                [-0.27, 0.12],
                [-0.22, 0.79],
                [0.22, 0.79],
                [0.27, 0.12],
                [0.50, 0.20],
                [0.62, -0.14],
                [0.27, -0.32],
            ]);
            paint_path(
                p,
                c,
                k,
                Stroke::new(1.4, accent),
                &[[-0.85, 0.43], [-0.52, 0.43], [-0.68, 0.29]],
            );
            paint_path(
                p,
                c,
                k,
                Stroke::new(1.4, accent),
                &[[0.85, 0.43], [0.52, 0.43], [0.68, 0.29]],
            );
        }
        "shake" => {
            path(&[
                [-0.87, -0.43],
                [-0.52, 0.53],
                [-0.15, -0.52],
                [0.2, 0.54],
                [0.55, -0.52],
                [0.87, 0.43],
            ]);
            p.line_segment(
                [point(-0.64, -0.68), point(-0.42, -0.8)],
                Stroke::new(1.2, accent),
            );
            p.line_segment(
                [point(0.43, 0.8), point(0.66, 0.67)],
                Stroke::new(1.2, accent),
            );
        }
        _ => {}
    }
}
fn fitted_text(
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
        font.size = (size * width.max(1.) / actual).max(7.5);
    }
    p.text(at, align, label, font, color);
}
fn tab_bar(ui: &mut egui::Ui, current: Page) -> Option<Page> {
    let p = theme::palette();
    let gap = 3.;
    let width = ((ui.available_width() - gap * 4.) / 5.).max(1.);
    let mut changed = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for page in Page::ALL {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 42.), Sense::click());
            let painter = ui.painter_at(r);
            let active = current == page;
            if active || resp.hovered() {
                painter.rect_filled(
                    r,
                    7.,
                    if active {
                        p.nav_active_bg
                    } else {
                        p.surface_hover
                    },
                );
            }
            let color = if active { p.accent } else { p.text_muted };
            let icon =
                Rect::from_center_size(Pos2::new(r.center().x, r.top() + 13.), Vec2::splat(17.));
            match page {
                Page::Poses => paint_face(&painter, icon, "happy", color, p.accent),
                _ => widgets::paint_icon(
                    &painter,
                    match page {
                        Page::Controls => Icon::Position,
                        Page::Motion => Icon::Curve,
                        Page::Video => Icon::Movie,
                        Page::Settings => Icon::Settings,
                        Page::Poses => unreachable!(),
                    },
                    icon,
                    color,
                ),
            };
            fitted_text(
                &painter,
                page.name(),
                Pos2::new(r.center().x, r.bottom() - 5.),
                Align2::CENTER_BOTTOM,
                r.width() - 4.,
                10.5,
                color,
            );
            if active {
                painter.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(r.center().x, r.bottom() - 1.),
                        Vec2::new(r.width() * 0.45, 2.),
                    ),
                    1.,
                    p.accent,
                );
            }
            if resp.on_hover_text(page.name()).clicked() {
                changed = Some(page);
            }
        }
    });
    changed
}
fn section_title(ui: &mut egui::Ui, title: &str, side: Option<&str>) {
    let p = theme::palette();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::font_bold(12.))
                .color(p.text),
        );
        if let Some(side) = side {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(side)
                        .font(theme::font_regular(10.))
                        .color(p.text_muted),
                );
            });
        }
    });
}
fn note(ui: &mut egui::Ui, value: &str) {
    ui.label(
        egui::RichText::new(value)
            .font(theme::font_regular(10.5))
            .color(theme::palette().text_muted),
    );
}
fn show_feedback(ui: &mut egui::Ui, v: &UiState) {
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
        .corner_radius(6.)
        .inner_margin(egui::Margin::symmetric(7, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.), Sense::hover());
                let color = if f.error { p.danger } else { p.accent };
                paint_motion(
                    ui.painter(),
                    r,
                    if f.error { "no" } else { "yes" },
                    color,
                    color,
                );
                ui.label(
                    egui::RichText::new(&f.text)
                        .font(theme::font_medium(10.5))
                        .color(if f.error { p.text } else { p.accent }),
                );
            });
        });
}
fn toggle_row(
    ui: &mut egui::Ui,
    w: f32,
    label: &str,
    desc: Option<&str>,
    value: &mut bool,
) -> bool {
    let p = theme::palette();
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(w.max(1.), if desc.is_some() { 46. } else { 32. }),
        Sense::click(),
    );
    let painter = ui.painter_at(r);
    painter.rect_filled(
        r,
        7.,
        if resp.hovered() {
            p.surface_hover
        } else {
            p.surface
        },
    );
    let switch = Rect::from_center_size(r.right_center() - Vec2::X * 22., Vec2::new(32., 18.));
    painter.rect_filled(switch, 9., if *value { p.accent } else { p.input_bg });
    painter.circle_filled(
        Pos2::new(
            if *value {
                switch.right() - 9.
            } else {
                switch.left() + 9.
            },
            switch.center().y,
        ),
        6.5,
        if *value { p.panel } else { p.text_muted },
    );
    let text_w = (r.width() - 48.).max(1.);
    fitted_text(
        &painter,
        label,
        r.left_center() + egui::vec2(8., if desc.is_some() { -8. } else { 0. }),
        Align2::LEFT_CENTER,
        text_w,
        11.,
        p.text,
    );
    if let Some(desc) = desc {
        fitted_text(
            &painter,
            desc,
            r.left_center() + egui::vec2(8., 9.),
            Align2::LEFT_CENTER,
            text_w,
            9.5,
            p.text_muted,
        );
    }
    if resp.clicked() {
        *value = !*value;
        true
    } else {
        false
    }
}
fn action_button(ui: &mut egui::Ui, w: f32, label: &str, icon: Icon, primary: bool) -> bool {
    let p = theme::palette();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w.max(1.), 34.), Sense::click());
    let painter = ui.painter_at(r);
    let fill = if primary {
        p.nav_active_bg
    } else if resp.hovered() {
        p.surface_hover
    } else {
        p.surface
    };
    painter.rect_filled(r, 7., fill);
    if primary {
        painter.rect_stroke(
            r,
            7.,
            Stroke::new(1., p.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
    let color = if primary { p.accent } else { p.text };
    widgets::paint_icon(
        &painter,
        icon,
        Rect::from_center_size(r.left_center() + Vec2::X * 17., Vec2::splat(15.)),
        color,
    );
    fitted_text(
        &painter,
        label,
        Pos2::new(r.center().x + 7., r.center().y),
        Align2::CENTER_CENTER,
        (w - 31.).max(1.),
        11.,
        color,
    );
    resp.on_hover_text(label).clicked()
}
fn chip_controls(ui: &mut egui::Ui, selected: &mut usize) {
    let p = theme::palette();
    let width = (ui.available_width() - 4. * 4.) / 5.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (i, label) in CONTROL_NAMES.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(width.max(1.), 31.), Sense::click());
            let active = *selected == i;
            let painter = ui.painter_at(r);
            painter.rect_filled(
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
                painter.rect_stroke(
                    r,
                    6.,
                    Stroke::new(1., p.accent_dark),
                    egui::StrokeKind::Inside,
                );
            }
            fitted_text(
                &painter,
                label,
                r.center(),
                Align2::CENTER_CENTER,
                r.width() - 4.,
                10.5,
                if active { p.accent } else { p.text_muted },
            );
            if resp.clicked() {
                *selected = i;
            }
        }
    });
}
fn control_pad(ui: &mut egui::Ui, value: [f32; 2], selected: usize) -> Option<([f32; 2], bool)> {
    let p = theme::palette();
    let w = ui.available_width().max(1.);
    let height = if ui.ctx().content_rect().width() > 600. {
        118.
    } else {
        88.
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click_and_drag());
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, 9., p.panel_alt);
    paint.rect_stroke(
        rect,
        9.,
        Stroke::new(1., p.border),
        egui::StrokeKind::Inside,
    );
    let center = rect.center();
    let size = rect.size() * egui::vec2(0.38, 0.32);
    let grid = Stroke::new(1., p.border);
    for i in [-0.5, 0.5] {
        paint.line_segment(
            [
                Pos2::new(center.x + size.x * i, center.y - size.y),
                Pos2::new(center.x + size.x * i, center.y + size.y),
            ],
            grid,
        );
    }
    paint.line_segment(
        [
            Pos2::new(center.x - size.x, center.y),
            Pos2::new(center.x + size.x, center.y),
        ],
        Stroke::new(1., p.text_dim),
    );
    paint.line_segment(
        [
            Pos2::new(center.x, center.y - size.y),
            Pos2::new(center.x, center.y + size.y),
        ],
        Stroke::new(1., p.text_dim),
    );
    let guide = Rect::from_center_size(center, Vec2::splat(height * 0.52));
    if selected == 0 {
        paint_face(&paint, guide, "neutral", p.text_dim, p.text_dim);
    } else {
        widgets::paint_icon(
            &paint,
            [
                Icon::Rotation,
                Icon::Eye,
                Icon::Text,
                Icon::Curve,
                Icon::Transform,
            ][selected.min(4)],
            guide.shrink(9.),
            p.text_dim,
        );
    }
    let pos = center + egui::vec2(value[0], value[1]) * size;
    paint.line_segment([center, pos], Stroke::new(1.5, p.accent_dark));
    paint.circle_filled(pos, 10., p.nav_active_bg);
    paint.circle_filled(pos, 6.5, p.accent);
    paint.circle_stroke(pos, 10., Stroke::new(1.25, p.accent));
    let axis = [
        "Head direction",
        "Eye direction",
        "Smile / mouth",
        "Hair sway",
        "Body movement",
    ][selected.min(4)];
    paint.text(
        rect.left_bottom() + egui::vec2(8., -5.),
        Align2::LEFT_BOTTOM,
        axis,
        theme::font_medium(9.5),
        p.text_muted,
    );
    paint.text(
        rect.right_bottom() + egui::vec2(-8., -5.),
        Align2::RIGHT_BOTTOM,
        format!("{:+.2} / {:+.2}", value[0], value[1]),
        theme::font_mono_semibold(9.),
        p.text_muted,
    );
    if response.double_clicked() {
        return Some(([0., 0.], true));
    }
    if response.dragged() || response.clicked() {
        let pos = response.interact_pointer_pos()?;
        let v = ((pos - center) / size).clamp(-Vec2::splat(1.), Vec2::splat(1.));
        return Some(([v.x, v.y], response.drag_started() || response.clicked()));
    }
    response.on_hover_text("Drag to move · Double tap to center");
    None
}
fn slider_line(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    suffix: &str,
) -> egui::Response {
    super::compact::parameter_ruler(
        ui,
        label,
        value,
        min,
        max,
        if suffix == " s" { 1 } else { 2 },
        suffix,
    )
}
fn tile(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    kind: &str,
    expression: bool,
    active: bool,
) -> bool {
    let p = theme::palette();
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(width.max(1.), if expression { 60. } else { 53. }),
        Sense::click(),
    );
    let painter = ui.painter_at(r);
    painter.rect_filled(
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
        painter.rect_stroke(
            r,
            8.,
            Stroke::new(1., p.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
    let color = if active { p.accent } else { p.text };
    let icon = Rect::from_center_size(
        Pos2::new(r.center().x, r.top() + 20.),
        Vec2::splat(if expression { 29. } else { 25. }),
    );
    if expression {
        paint_face(&painter, icon, kind, color, p.accent)
    } else {
        paint_motion(&painter, icon, kind, color, p.accent)
    }
    fitted_text(
        &painter,
        label,
        r.center_bottom() + egui::vec2(0., -6.),
        Align2::CENTER_BOTTOM,
        r.width() - 6.,
        11.,
        color,
    );
    resp.on_hover_text(label).clicked()
}
const EXPRESSIONS: [(&str, &str); 10] = [
    ("neutral", "Neutral"),
    ("happy", "Happy"),
    ("laughing", "Laughing"),
    ("sad", "Sad"),
    ("angry", "Angry"),
    ("surprised", "Surprised"),
    ("shy", "Shy"),
    ("wink", "Wink"),
    ("sleepy", "Sleepy"),
    ("smug", "Smug"),
];
const MOTIONS: [(&str, &str); 9] = [
    ("body-sway", "Body only"),
    ("yes", "Yes"),
    ("no", "No"),
    ("talk", "Talk"),
    ("dance", "Dance"),
    ("look-around", "Look around"),
    ("laugh", "Laugh"),
    ("sway", "Sway"),
    ("shake", "Shake"),
];

pub(crate) fn draw(ui: &mut egui::Ui, s: &mut EditorState) {
    let mobile = crate::mobile::stacked(ui.ctx().content_rect().size());
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(if mobile { 8 } else { 13 }, 5))
        .show(ui, |ui| draw_workspace(ui, s));
}
fn draw_workspace(ui: &mut egui::Ui, s: &mut EditorState) {
    let p = theme::palette();
    let Some(l) = s.selected() else {
        ui.label("Select a still portrait.");
        return;
    };
    if !crate::portrait::usable(l) {
        note(
            ui,
            "Portrait Rig works with embedded PNG, JPEG and WebP still images.",
        );
        return;
    }
    let mut v = settings(ui.ctx(), s);
    if l.portrait.is_none() {
        let id = l.id.clone();
        section_title(ui, "Animate a portrait", None);
        note(ui,"Create an editable 2D character from this image. Set facial landmarks, then animate head, gaze, mouth, hair and body.");
        ui.add_space(8.);
        if action_button(
            ui,
            ui.available_width(),
            "Create character",
            Icon::Parent,
            true,
        ) {
            let result = crate::portrait::create(s, &id)
                .map(|_| "Character ready · drag the controls".to_owned());
            v = UiState::default();
            feedback(s, &mut v, result);
        }
        note(ui,"Your original picture is preserved. Character deformation does not split limbs automatically.");
        show_feedback(ui, &v);
        save_settings(ui.ctx(), s, v);
        return;
    }
    let frame = local_time(s, l);
    let mut pose = l.portrait.as_ref().unwrap().sample(frame, false);
    if let Some(page) = tab_bar(ui, v.page) {
        choose_page(s, &mut v, page);
    }
    ui.add_space(2.);
    ui.separator();
    // Header remains pinned; scroll the content independently of other pages.
    let scroll_id = ("portrait-tool-page", v.page as u8, &s.project.id);
    let pinned_controls = v.page == Page::Controls && !v.adjust && !v.draw_region;
    let content_height = (ui.available_height() - if pinned_controls { 42. } else { 0. }).max(30.);
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .max_height(content_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        match v.page{
            Page::Controls=>{
                let width=ui.available_width();
                ui.horizontal(|ui|{
                    ui.spacing_mut().item_spacing.x=5.;
                    let left=(width-5.)*0.56;
                    if toggle_row(ui,left,"On-screen controls",None,&mut v.controls) && !v.controls && v.adjust {
                        refresh_landmarks(s,&mut v);
                        v.adjust=false;
                    }
                    if action_button(ui,width-left-5.,if v.adjust{"Done"}else{"Adjust points"},Icon::EditShape,v.adjust){
                        if v.adjust {refresh_landmarks(s,&mut v);v.adjust=false;}
                        else {v.adjust=true;v.controls=true;v.feedback=None;}
                    }
                });
                if v.draw_region {
                    section_title(ui,"Character outline",Some("Background lock"));
                    note(ui,"Tap around the visible character on the canvas. Motion fades inside the outline; outside stays fixed.");
                    ui.label(egui::RichText::new(format!("{} / 48 points",v.region_draft.len())).font(theme::font_medium(11.)).color(p.text));
                    let w=(ui.available_width()-5.)/2.;
                    ui.horizontal(|ui|{
                        ui.spacing_mut().item_spacing.x=5.;
                        if action_button(ui,w,"Save outline",Icon::Keyframe,true) {
                            if v.region_draft.len()<3 {feedback(s,&mut v,Err("Tap at least 3 outline points".into()));}
                            else {
                                let before=s.snapshot();
                                let result=s.selected_mut().unwrap().portrait.as_mut().unwrap().set_motion_region(v.region_draft.clone());
                                match result {
                                    Ok(())=>{s.record_snapshot(before);s.dirty=true;v.draw_region=false;feedback(s,&mut v,Ok("Character outline saved".into()));}
                                    Err(e)=>feedback(s,&mut v,Err(e)),
                                }
                            }
                        }
                        if action_button(ui,w,"Undo point",Icon::Undo,false){v.region_draft.pop();}
                    });
                    if action_button(ui,ui.available_width(),"Cancel outline",Icon::Undo,false){v.draw_region=false;}
                } else if v.adjust {
                    section_title(ui,"Match facial landmarks",Some("6 points"));
                    note(ui,"Drag each point onto the matching feature in the preview. Finish with Done.");
                    let labels=POINT_NAMES.join(" · ");
                    ui.label(egui::RichText::new(labels).font(theme::font_regular(10.)).color(p.text_muted));
                } else {
                    chip_controls(ui,&mut v.selected);
                    // Face and hair actions remain separate from body posing.
                    if v.selected==2 {
                        let w=(ui.available_width()-5.)/2.;
                        ui.horizontal(|ui|{
                            ui.spacing_mut().item_spacing.x=5.;
                            if action_button(ui,w,"Close mouth",Icon::Keyframe,pose.mouth[1]>0.8){pose.mouth[1]=1.;pose_action(s,&mut v,pose,true,"Closed mouth keyed");}
                            if action_button(ui,w,"Open mouth",Icon::Curve,pose.mouth[1]< -0.5){pose.mouth[1]= -0.75;pose_action(s,&mut v,pose,true,"Open mouth keyed");}
                        });
                    }
                    if v.selected==3 {
                        let r=s.selected().unwrap().portrait.as_ref().unwrap();
                        let mut follow=r.hair_follow;
                        let mut strength=r.hair_strength;
                        if toggle_row(ui,ui.available_width(),"Hair follow-through",None,&mut follow) {
                            s.record_history();s.selected_mut().unwrap().portrait.as_mut().unwrap().hair_follow=follow;s.dirty=true;
                        }
                        let response=slider_line(ui,"Flex", &mut strength,0.,1.,"");
                        if response.changed(){
                            if response.drag_started()||!response.dragged(){s.record_history();}
                            s.selected_mut().unwrap().portrait.as_mut().unwrap().hair_strength=strength;s.dirty=true;
                        }
                    }
                    if let Some((value,start))=control_pad(ui,pose.control(v.selected),v.selected) {
                        if start{s.record_history();}
                        pose.set_control(v.selected,value);
                        if let Err(e)=apply(s,pose,false){feedback(s,&mut v,Err(e));}
                    }
                    if v.selected==0||v.selected==1{
                        let response=if v.selected==0{slider_line(ui,"Head tilt",&mut pose.tilt,-1.,1.,"")}else{slider_line(ui,"Blink",&mut pose.blink,0.,1.,"")};
                        if response.changed(){
                            if response.drag_started()||!response.dragged(){s.record_history();}
                            if let Err(e)=apply(s,pose,false){feedback(s,&mut v,Err(e));}
                        }
                    }

                }
            }
            Page::Poses=>{
                section_title(ui,"Expressions",Some("10 poses"));
                note(ui,"Tap an expression to key it at the playhead.");
                let cols=if ui.available_width()>=276.{5}else if ui.available_width()>=246.{4}else{3};
                let gap=5.;
                let width=(ui.available_width()-gap*(cols-1)as f32)/cols as f32;
                for row in EXPRESSIONS.chunks(cols){
                    ui.horizontal(|ui|{
                        ui.spacing_mut().item_spacing.x=gap;
                        for (id,label) in row{
                            let preset=PortraitRig::expression(id);
                            let active=preset.is_some_and(|p|p==pose);
                            if tile(ui,width,label,id,true,active){
                                if let Some(pose)=preset{pose_action(s,&mut v,pose,true,&format!("{label} · pose keyed"));}
                            }
                        }
                    });
                }
            }
            Page::Motion=>{
                section_title(ui,"Motion library",Some("9 motions"));
                note(ui,"Choose a motion to write editable keys from the playhead.");
                slider_line(ui,"Duration",&mut v.duration,0.2,12.," s");
                let cols=3;
                let gap=5.;
                let width=(ui.available_width()-gap*(cols-1)as f32)/cols as f32;
                for row in MOTIONS.chunks(cols){
                    ui.horizontal(|ui|{
                        ui.spacing_mut().item_spacing.x=gap;
                        for (id,label) in row{
                            if tile(ui,width,label,id,false,false){
                                let Some(l)=s.selected()else{return;};
                                let start=local_time(s,l);
                                let end=(start+v.duration).min(l.end_sec-l.start_sec-1./s.fps());
                                let before=s.snapshot();
                                let mut copy=l.portrait.clone().unwrap();
                                let result=copy.motion(id,start,end).map(|n|{
                                    s.selected_mut().unwrap().portrait=Some(copy);
                                    s.record_snapshot(before);
                                    s.dirty=true;s.playing=false;
                                    format!("{label} · {n} keys · {:.1} s",end-start)
                                });
                                feedback(s,&mut v,result);
                            }
                        }
                    });
                }
                note(ui,"Use separately rigged limbs for walking and waving.");
            }
            Page::Video=>{
                let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),43.),Sense::hover());
                let painter=ui.painter_at(r);
                painter.rect_filled(r,8.,p.surface);
                widgets::paint_icon(&painter,Icon::Movie,Rect::from_center_size(r.left_center()+Vec2::X*24.,Vec2::splat(22.)),p.text_muted);
                painter.text(r.left_center()+Vec2::X*43.,Align2::LEFT_CENTER,"Video motion transfer",theme::font_bold(12.),p.text);
                section_title(ui,"Unavailable in this build",None);
                note(ui,"Tracking a face from video is not yet implemented. Create editable movement with the native controls or motion library instead.");
                if action_button(ui,ui.available_width(),"Open Motion",Icon::Curve,true){choose_page(s,&mut v,Page::Motion);}
                if action_button(ui,ui.available_width(),"Manual controls",Icon::Position,false){choose_page(s,&mut v,Page::Controls);}
            }
            Page::Settings=>{
                section_title(ui,"Character behavior",None);
                let r=s.selected().unwrap().portrait.as_ref().unwrap();
                let mut idle=r.idle;
                let mut refined=r.refined_expression;
                if toggle_row(ui,ui.available_width(),"Automatic idle motion",Some("Blinking, breathing and hair movement"),&mut idle){
                    s.record_history();
                    s.selected_mut().unwrap().portrait.as_mut().unwrap().idle=idle;
                    s.dirty=true;
                    feedback(s,&mut v,Ok(if idle{"Idle motion on"}else{"Idle motion off"}.to_owned()));
                }
                if toggle_row(ui,ui.available_width(),"Refined expressions",Some("Use generated eye and mouth patches"),&mut refined){
                    s.record_history();
                    s.selected_mut().unwrap().portrait.as_mut().unwrap().refined_expression=refined;
                    s.dirty=true;
                    feedback(s,&mut v,Ok(if refined{"Refined expressions on"}else{"Refined expressions off"}.to_owned()));
                }
                section_title(ui,"Character boundary",None);
                let count=s.selected().unwrap().portrait.as_ref().unwrap().motion_region.len();
                if action_button(ui,ui.available_width(),if count>0{"Edit character outline"}else{"Outline character"},Icon::EditShape,true){
                    let draft=s.selected().unwrap().portrait.as_ref().unwrap().motion_region.clone();
                    choose_page(s,&mut v,Page::Controls);v.draw_region=true;v.controls=true;v.region_draft=draft;
                }
                if count>0 && action_button(ui,ui.available_width(),"Clear outline",Icon::Undo,false){
                    s.record_history();s.selected_mut().unwrap().portrait.as_mut().unwrap().motion_region.clear();s.dirty=true;
                }
                section_title(ui,"Workspace",None);
                toggle_row(ui,ui.available_width(),"Viewport controls",None,&mut v.controls);
                if action_button(ui,ui.available_width(),"Adjust landmarks",Icon::EditShape,false){choose_page(s,&mut v,Page::Controls);v.adjust=true;v.controls=true;}
                if let Some(r)=s.selected().and_then(|l|l.portrait.as_ref()){
                    note(ui,&format!("{} pose keys · {} landmarks · {} expression patches",r.keys.len(),if r.estimated{"Suggested"}else{"Manual/default"},r.patches.len()));
                }
            }
        }
        show_feedback(ui,&v);
    });
    if v.page == Page::Controls && !v.adjust && !v.draw_region {
        let w = (ui.available_width() - 5.) / 2.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if action_button(ui, w, "Key pose", Icon::Keyframe, true) {
                pose_action(s, &mut v, pose, true, "Pose key added at playhead");
            }
            if action_button(ui, w, "Reset", Icon::Undo, false) {
                pose_action(s, &mut v, Pose::default(), false, "Neutral pose restored");
            }
        });
    }
    save_settings(ui.ctx(), s, v);
}
fn art_rect(s: &EditorState, l: &Layer, stage: Rect) -> (Rect, Rect) {
    let size = stage.size() * egui::vec2(l.scale[0].abs(), l.scale[1].abs());
    let mut actual = size;
    let mut uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
    if let Some((_, dim)) = s.image_previews.get(&l.id) {
        let aspect = dim[0] as f32 / dim[1].max(1) as f32;
        let ar = size.x / size.y.max(1.);
        match l.media_display.fit {
            FillMediaFit::Contain => {
                actual = if aspect > ar {
                    egui::vec2(size.x, size.x / aspect)
                } else {
                    egui::vec2(size.y * aspect, size.y)
                };
            }
            FillMediaFit::Cover => {
                if aspect > ar {
                    let w = ar / aspect;
                    uv.min.x = (1. - w) * 0.5;
                    uv.max.x = 1. - uv.min.x;
                } else {
                    let h = aspect / ar;
                    uv.min.y = (1. - h) * 0.5;
                    uv.max.y = 1. - uv.min.y;
                }
            }
            _ => {}
        }
    }
    if l.media_display.flip_x {
        std::mem::swap(&mut uv.min.x, &mut uv.max.x);
    }
    if l.media_display.flip_y {
        std::mem::swap(&mut uv.min.y, &mut uv.max.y);
    }
    (
        Rect::from_center_size(stage.lerp_inside(l.position), actual),
        uv,
    )
}
pub(crate) fn stage(
    ui: &mut egui::Ui,
    s: &mut EditorState,
    stage: Rect,
    bounds: Rect,
    rig: &crate::rig::Frame,
) -> bool {
    if s.tab != InspectorTab::Portrait {
        return false;
    }
    let Some(l) = s.selected() else { return false };
    let Some(r) = l.portrait.as_ref() else {
        return false;
    };
    let mut v = settings(ui.ctx(), s);
    if !v.controls && !v.adjust && !v.draw_region {
        return true;
    }
    let (art, uv) = art_rect(s, l, stage);
    let lid = l.id.clone();
    let time = local_time(s, l);
    let mut pose = r.sample(time, false);
    let pts = r.points;
    let theta = l.rotation.to_radians();
    let (sn, cs) = theta.sin_cos();
    let rotate = |d: Vec2| egui::vec2(cs * d.x - sn * d.y, sn * d.x + cs * d.y);
    let unrotate = |d: Vec2| egui::vec2(cs * d.x + sn * d.y, -sn * d.x + cs * d.y);
    let pixel = |p: [f32; 2]| {
        let x = (p[0] - uv.min.x) / uv.width();
        let y = (p[1] - uv.min.y) / uv.height();
        rig.map(
            l,
            stage,
            art.center() + rotate((egui::vec2(x, y) - Vec2::splat(0.5)) * art.size()),
        )
    };
    let screen = pts.map(pixel);
    let palette = theme::palette();
    let p = ui.painter_at(bounds);
    let mut changed_point = None;
    let mut changed_control = None;
    let mut record = false;
    let mut adjust_finished = false;
    if v.draw_region {
        let area = art.intersect(bounds);
        let response = ui.interact(
            area,
            egui::Id::unique(("portrait-outline", &lid)),
            Sense::click(),
        );
        let pins = v
            .region_draft
            .iter()
            .copied()
            .map(pixel)
            .collect::<Vec<_>>();
        if pins.len() >= 2 {
            p.add(egui::Shape::line(
                pins.clone(),
                Stroke::new(2., palette.accent),
            ));
            if pins.len() > 2 {
                p.line_segment(
                    [*pins.last().unwrap(), pins[0]],
                    Stroke::new(1., Color32::from_white_alpha(140)),
                );
            }
        }
        for pos in pins {
            p.circle_filled(pos, 4., palette.accent);
            p.circle_stroke(pos, 5., Stroke::new(1., Color32::WHITE));
        }
        if response.clicked() && v.region_draft.len() < 48 {
            if let Some(pointer) = response.interact_pointer_pos() {
                let q = rig.unmap(&lid, stage, pointer);
                let local = unrotate(q - art.center()) / art.size() + Vec2::splat(0.5);
                let source = [
                    (uv.min.x + local.x * uv.width()).clamp(0., 1.),
                    (uv.min.y + local.y * uv.height()).clamp(0., 1.),
                ];
                v.region_draft.push(source);
            }
        }
        save_settings(ui.ctx(), s, v);
        return true;
    } else if v.adjust {
        for (i, &pos) in screen.iter().enumerate() {
            let rr = Rect::from_center_size(pos, Vec2::splat(26.));
            let resp = ui.interact(
                rr,
                egui::Id::unique(("portrait-point", &lid, i)),
                Sense::click_and_drag(),
            );
            p.circle_filled(pos, 7., Color32::from_black_alpha(160));
            p.circle_stroke(pos, 9., Stroke::new(1.4, Color32::WHITE));
            p.circle_filled(pos, 4., palette.accent);
            adjust_finished |= resp.drag_stopped() || resp.clicked();
            p.text(
                pos + egui::vec2(10., -8.),
                Align2::LEFT_BOTTOM,
                POINT_NAMES[i],
                theme::font_medium(11.),
                Color32::WHITE,
            );
            if resp.dragged() || resp.clicked() {
                if let Some(pointer) = resp.interact_pointer_pos() {
                    let q = rig.unmap(&lid, stage, pointer);
                    let d = unrotate(q - art.center());
                    let local = d / art.size() + Vec2::splat(0.5);
                    changed_point = Some((
                        i,
                        [
                            (uv.min.x + local.x * uv.width()).clamp(0., 1.),
                            (uv.min.y + local.y * uv.height()).clamp(0., 1.),
                        ],
                    ));
                    record = resp.drag_started() || resp.clicked();
                }
            }
        }
    } else {
        let center = bounds.center();
        let boxw = 52_f32.min(bounds.width() * 0.145);
        let boxh = 50_f32.min((bounds.height() * 0.22).max(38.));
        let left = (art.left() - boxw * 0.65).max(bounds.left() + boxw * 0.5 + 5.);
        let right = (art.right() + boxw * 0.65).min(bounds.right() - boxw * 0.5 - 5.);
        for (i, (x, fy, point)) in [
            (left, 0.28, 0),
            (right, 0.22, 1),
            (right, 0.48, 3),
            (left, 0.58, 4),
            (right, 0.76, 5),
        ]
        .into_iter()
        .enumerate()
        {
            let card = Rect::from_center_size(
                Pos2::new(x, bounds.top() + bounds.height() * fy),
                Vec2::new(boxw, boxh),
            );
            let anchor = if i == 1 {
                screen[1].lerp(screen[2], 0.5)
            } else {
                screen[point]
            };
            let dot = card.center() - egui::vec2(0., 6.)
                + egui::vec2(pose.control(i)[0], pose.control(i)[1]) * 11.;
            let attach = if x < center.x {
                card.right_center()
            } else {
                card.left_center()
            };
            let delta = anchor - attach;
            p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [
                    attach,
                    attach + egui::vec2(delta.x * 0.4, 0.),
                    anchor - egui::vec2(delta.x * 0.3, 0.),
                    anchor,
                ],
                false,
                Color32::TRANSPARENT,
                Stroke::new(
                    1.,
                    if i == v.selected {
                        palette.accent
                    } else {
                        Color32::from_white_alpha(175)
                    },
                ),
            ));
            if i == 1 {
                for eye in [screen[1], screen[2]] {
                    p.line_segment(
                        [attach, eye],
                        Stroke::new(0.75, Color32::from_white_alpha(120)),
                    );
                    p.circle_filled(eye, 3.6, Color32::WHITE);
                    p.circle_filled(eye, 2., palette.accent);
                }
            }
            p.circle_filled(anchor, 4., Color32::WHITE);
            p.circle_filled(anchor, 2.3, palette.accent);
            let resp = ui.interact(
                card,
                egui::Id::unique(("portrait-node", &lid, i)),
                Sense::click_and_drag(),
            );
            p.rect_filled(card, 8., Color32::from_black_alpha(205));
            p.rect_stroke(
                card,
                8.,
                Stroke::new(
                    if i == v.selected { 1.8 } else { 1. },
                    if i == v.selected {
                        palette.accent
                    } else {
                        Color32::from_white_alpha(120)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            p.circle_stroke(
                card.center() - egui::vec2(0., 6.),
                12.,
                Stroke::new(1., Color32::from_white_alpha(120)),
            );
            let origin = card.center() - egui::vec2(0., 6.);
            p.line_segment(
                [origin - Vec2::X * 10., origin + Vec2::X * 10.],
                Stroke::new(0.6, Color32::from_white_alpha(70)),
            );
            p.line_segment(
                [origin - Vec2::Y * 10., origin + Vec2::Y * 10.],
                Stroke::new(0.6, Color32::from_white_alpha(70)),
            );
            p.circle_stroke(dot, 7., Stroke::new(1., palette.accent));
            p.circle_filled(dot, 4.5, palette.accent);
            p.text(
                Pos2::new(card.center().x, card.bottom() - 5.),
                Align2::CENTER_BOTTOM,
                CONTROL_NAMES[i],
                theme::font_medium(10.),
                Color32::WHITE,
            );
            if resp.double_clicked() {
                changed_control = Some((i, [0., 0.]));
                record = true;
            } else if resp.dragged() || resp.clicked() {
                if let Some(q) = resp.interact_pointer_pos() {
                    let u = ((q - (card.center() - egui::vec2(0., 6.))) / 11.)
                        .clamp(-Vec2::splat(1.), Vec2::splat(1.));
                    changed_control = Some((i, [u.x, u.y]));
                    record = resp.drag_started() || resp.clicked();
                }
            }
        }
    }
    if record {
        s.record_history();
    }
    if let Some((i, q)) = changed_point {
        if let Some(r) = s.selected_mut().and_then(|l| l.portrait.as_mut()) {
            let mut pts = r.points;
            pts[i] = q;
            if r.set_points(pts, None).is_ok() {
                s.dirty = true;
                s.playing = false;
                v.pending_refresh = true;
            }
        }
    }
    // Rebuild expensive expression art only once at the end of a landmark
    // gesture, never during the drag ticks. Done / switching pages flush any
    // remaining adjustment. This also keeps patches valid if Back is pressed.
    if adjust_finished && v.pending_refresh {
        refresh_landmarks(s, &mut v);
    }
    if v.adjust {
        save_settings(ui.ctx(), s, v.clone());
    }
    if let Some((i, q)) = changed_control {
        v.selected = i;
        pose.set_control(i, q);
        if let Err(e) = apply(s, pose, false) {
            feedback(s, &mut v, Err(e));
        }
        save_settings(ui.ctx(), s, v);
        ui.ctx().request_repaint();
    }
    true
}
