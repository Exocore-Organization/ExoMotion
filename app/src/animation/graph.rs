//! One segment editor for inspector properties and the scene's local clock.
use super::*;
use crate::widgets::{transport_button, Icon};

const BEZIER: [Curve; 4] = [
    Curve::Preset(BorderShadowEasing::Linear),
    Curve::Cubic([0.42, 0., 1., 1.]),
    Curve::Cubic([0., 0., 0.58, 1.]),
    Curve::Cubic([0.42, 0., 0.58, 1.]),
];

impl Curve {
    fn family(self) -> usize {
        match self {
            Self::Motion { mode, .. } if mode.is_steps() => 2,
            Self::Motion { .. } => 1,
            Self::Hold => 2,
            _ => 0,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Motion { mode, .. } => match mode {
                Motion::Bounce => "Bounce",
                Motion::Elastic => "Elastic",
                Motion::Wave => "Wave",
                Motion::Noise => "Random",
                Motion::Steps => "Steps",
                Motion::SpringSteps => "Elastic steps",
            },
            Self::Hold => "Hold",
            _ => "Cubic Bézier",
        }
    }
}

#[derive(Default)]
pub(crate) struct Action {
    pub back: bool,
    pub jump: i8,
    pub change: Option<Curve>,
    pub copy: Option<Curve>,
    pub all: bool,
    pub track: Option<Channel>,
}

fn plot_point(r: Rect, x: f32, y: f32) -> Pos2 {
    egui::pos2(r.left() + r.width() * x, r.bottom() - r.height() * y)
}

fn line(r: Rect, c: Curve, stroke: Stroke) -> egui::Shape {
    let steps = if r.width() < 50. {
        24
    } else {
        (r.width() * 0.65).clamp(96., 256.) as usize
    };
    let mut points = Vec::with_capacity(steps + 1);
    if let Curve::Motion {
        mode: Motion::Steps,
        handle: [x, 0.],
        reversed,
    } = c
    {
        let n = (1. / x.clamp(0.04, 1.)).round().min(24.) as usize;
        points.push(r.left_bottom());
        for i in 1..=n {
            let a = (i - 1) as f32 / n as f32;
            let b = i as f32 / n as f32;
            points.push(if reversed {
                plot_point(r, a, b)
            } else {
                plot_point(r, b, a)
            });
            points.push(plot_point(r, b, b));
        }
    } else if c == Curve::Hold {
        points.extend([r.left_bottom(), r.right_bottom(), r.right_top()]);
    } else {
        for i in 0..=steps {
            let x = i as f32 / steps as f32;
            points.push(plot_point(r, x, c.sample(x)));
        }
    }
    egui::Shape::line(points, stroke)
}

fn tile(
    ui: &mut egui::Ui,
    rect: Rect,
    family: bool,
    i: usize,
    c: Curve,
    active: bool,
    name: &str,
) -> bool {
    let p = theme::palette();
    let resp = ui
        .interact(
            rect,
            ui.make_persistent_id(("curve-choice", family, i)),
            Sense::click(),
        )
        .on_hover_text(name);
    let paint = ui.painter();
    if active || resp.hovered() {
        paint.rect_filled(
            rect.shrink(3.),
            6.,
            if active { p.panel } else { p.card_hover },
        );
    }
    let ink = if active { p.accent } else { p.text };
    let size = (rect.width().min(rect.height()) * 0.53).min(24.);
    let r = Rect::from_center_size(rect.center(), Vec2::splat(size));
    let grid = Stroke::new(1., p.text_muted.gamma_multiply(0.6));
    for n in 0..=8 {
        let f = n as f32 / 8.;
        for side in [0., 1.] {
            paint.circle_filled(plot_point(r, f, side), 0.7, grid.color);
            paint.circle_filled(plot_point(r, side, f), 0.7, grid.color);
        }
    }
    paint.add(line(r, c, Stroke::new(1.6, ink)));
    if c.family() == 0 {
        let [x, y, z, w] = c.handles();
        for (a, b) in [
            (r.left_bottom(), plot_point(r, x, y)),
            (r.right_top(), plot_point(r, z, w)),
        ] {
            paint.line_segment([a, b], Stroke::new(1., ink));
            paint.circle_filled(b, 1.8, ink);
        }
    }
    resp.clicked()
}

fn knobs(ui: &mut egui::Ui, r: Rect, mut c: Curve) -> Curve {
    let p = theme::palette();
    let mut points = c.handles();
    let mut count = 2;
    let mut yellow = None;
    match c {
        Curve::Hold => return c,
        Curve::Motion {
            mode,
            handle: [x, y],
            reversed,
        } => {
            points = if mode.is_steps() {
                [x, 1., x, y]
            } else {
                count = 1;
                [x, y, 0., 0.]
            };
            if reversed {
                points = points.map(|v| 1. - v);
            }
            yellow = Some(count - 1);
        }
        _ => {}
    }
    for i in 0..count {
        let j = 2 * i;
        let center = plot_point(r, points[j], points[j + 1]);
        let drag = ui.interact(
            Rect::from_center_size(center, Vec2::splat(34.)),
            ui.make_persistent_id(("curve-knob", i)),
            Sense::drag(),
        );
        if drag.dragged() || drag.drag_stopped() {
            if let Some(pos) = drag.interact_pointer_pos() {
                let x = ((pos.x - r.left()) / r.width()).clamp(0., 1.);
                let y = ((r.bottom() - pos.y) / r.height()).clamp(0., 1.);
                if let Curve::Motion {
                    mode,
                    mut handle,
                    reversed,
                } = c
                {
                    let (x, y) = if reversed { (1. - x, 1. - y) } else { (x, y) };
                    if mode.is_steps() {
                        handle[0] = 1. / (1. / x.max(0.04)).round().clamp(2., 24.);
                        if i == 1 {
                            handle[1] = y.min(0.90);
                        }
                        points = [handle[0], 1., handle[0], handle[1]];
                    } else {
                        handle = [x.clamp(0.04, 0.95), y];
                        points = [handle[0], y, 0., 0.];
                    }
                    if reversed {
                        points = points.map(|v| 1. - v);
                    }
                    c = Curve::Motion {
                        mode,
                        handle,
                        reversed,
                    };
                } else {
                    points[j] = x;
                    points[j + 1] = y;
                    c = Curve::Cubic(points);
                }
            }
        }
    }
    let paint = ui.painter();
    let control = |i: usize| plot_point(r, points[2 * i], points[2 * i + 1]);
    if c.family() == 0 {
        for (i, a) in [r.left_bottom(), r.right_top()].into_iter().enumerate() {
            paint.line_segment([a, control(i)], Stroke::new(2., p.text));
        }
    } else if count == 2 {
        paint.line_segment([control(0), control(1)], Stroke::new(1.5, p.text));
    }
    for i in 0..count {
        let center = control(i);
        let color = if Some(i) == yellow {
            Color32::from_rgb(255, 218, 76)
        } else {
            Color32::WHITE
        };
        paint.circle_filled(center, 10., color);
        paint.circle_stroke(center, 10., Stroke::new(1., p.ink.gamma_multiply(0.5)));
    }
    c
}

pub(crate) fn panel(
    ui: &mut egui::Ui,
    initial: Option<Curve>,
    count: usize,
    progress: f32,
    clip: Option<Curve>,
    channel: Option<Channel>,
) -> Action {
    let mut action = Action::default();
    let p = theme::palette();
    let size = ui.available_size();
    let h = size.y.min(320.).min(size.x * 0.83).max(106.);
    let (a, _) = ui.allocate_exact_size(Vec2::new(size.x, h), Sense::hover());
    let rail = (a.width() / 6.).clamp(34., 58.);
    let plot = Rect::from_min_max(
        a.left_top() + Vec2::X * rail,
        a.right_bottom() - Vec2::X * 2. * rail,
    );
    let families = Rect::from_min_max(a.right_top() - Vec2::X * rail, a.max);
    let paint = ui.painter().clone();
    paint.rect_filled(a, 0., p.panel_alt);
    paint.rect_filled(plot, 0., p.card);
    paint.rect_filled(families, 0., p.tracks);
    let row = |x: f32, w: f32, i: usize, n: usize| {
        let dy = h / n as f32;
        Rect::from_min_size(egui::pos2(x, a.top() + dy * i as f32), Vec2::new(w, dy))
    };
    let left = |i| row(a.left(), rail, i, 4);
    action.back =
        transport_button(ui, left(0), Icon::ArrowLeft, 20., false, "Back to controls").clicked();
    let mut c = initial.unwrap_or(BEZIER[0]);
    let menu = transport_button(ui, left(3), Icon::More, 20., false, "Curve actions");
    egui::Popup::menu(&menu).show(|ui| {
        ui.spacing_mut().interact_size.y = 32.;
        if let Some(track) = channel {
            ui.menu_button("Transform track", |ui| {
                action.track = super::track_menu(ui, track);
            });
        }
        if initial.is_some() {
            if ui.button("Copy Curve").clicked() {
                action.copy = Some(c);
                ui.close();
            }
            if let Some(saved) = clip {
                if ui.button("Paste Curve").clicked() {
                    c = saved;
                    ui.close();
                }
                if ui.button("Paste to all segments").clicked() {
                    c = saved;
                    action.all = true;
                    ui.close();
                }
            }
            if ui.button("Hold").clicked() {
                c = Curve::Hold;
                ui.close();
            }
        }
    });
    if initial.is_none() {
        if count < 2 {
            let id = ui.make_persistent_id("missing-curve-keys");
            let dialog=egui::Modal::new(id).show(ui.ctx(),|ui|{
                ui.set_width((size.x-56.).clamp(160.,294.));
                ui.heading("Keyframes Required");
                ui.label("Add two keyframes on the same property to edit its easing. If another property has keys, select that property first.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|ui.button("OK").clicked()).inner
            });
            action.back = dialog.inner || dialog.should_close();
        } else {
            let grid = plot.shrink2(Vec2::new(10., 20.));
            for i in 0..=24 {
                let t = i as f32 / 24.;
                let pen = Stroke::new(0.6, p.border);
                paint.hline(grid.x_range(), egui::lerp(grid.y_range(), t), pen);
                paint.vline(egui::lerp(grid.x_range(), t), grid.y_range(), pen);
            }
            for (side, dir) in [(false, -1), (true, 1)] {
                let x = if side {
                    plot.right() - 15.
                } else {
                    plot.left() + 15.
                };
                let rect =
                    Rect::from_center_size(egui::pos2(x, plot.bottom() - 16.), Vec2::splat(30.));
                if transport_button(
                    ui,
                    rect,
                    Icon::Next(side),
                    15.,
                    false,
                    "Jump to keyed interval",
                )
                .clicked()
                {
                    action.jump = dir
                }
            }
        }
        return action;
    }
    let flip = Rect::from_center_size(
        egui::pos2(left(0).center().x, a.center().y + h * 0.08),
        Vec2::new(rail, h * 0.28),
    );
    let reverse = ui
        .interact(flip, ui.make_persistent_id("reverse-curve"), Sense::click())
        .on_hover_text("Reverse easing");
    let color = if c == c.reversed() {
        p.text_dim
    } else {
        p.text
    };
    for side in [-1., 1.] {
        let center = flip.center();
        let pt = |x: f32, y: f32| center + Vec2::new(side * x, side * y);
        let pen = Stroke::new(1.6, color);
        paint.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [pt(-12., -6.), pt(1., -6.), pt(-1., 6.), pt(12., 6.)],
            false,
            Color32::TRANSPARENT,
            pen,
        ));
        paint.add(egui::Shape::line(
            vec![pt(8., 2.), pt(12., 6.), pt(8., 10.)],
            pen,
        ));
    }
    if reverse.clicked() {
        c = c.reversed();
    }
    for (i, (preview, tip)) in [
        (BEZIER[3], "Cubic Bézier"),
        (Motion::Bounce.curve(), "Bounce and wave"),
        (Motion::Steps.curve(), "Steps"),
    ]
    .into_iter()
    .enumerate()
    {
        if tile(
            ui,
            row(families.left(), rail, i, 3),
            true,
            i,
            preview,
            c.family() == i,
            tip,
        ) && c.family() != i
        {
            c = if i == 0 { BEZIER[0] } else { preview };
        }
    }
    let presets = match c.family() {
        0 => BEZIER,
        1 => [Motion::Bounce, Motion::Elastic, Motion::Wave, Motion::Noise].map(Motion::curve),
        _ => [
            Motion::Steps.curve(),
            Motion::SpringSteps.curve(),
            Curve::Hold,
            Curve::Hold,
        ],
    };
    let count = if c.family() == 2 { 2 } else { 4 };
    for (i, v) in presets.into_iter().take(count).enumerate() {
        let same = match (c, v) {
            (Curve::Motion { mode: a, .. }, Curve::Motion { mode: b, .. }) => a == b,
            _ => c == v,
        };
        let tip = if v.family() == 0 {
            ["Linear", "Ease in", "Ease out", "Smooth"][i]
        } else {
            v.name()
        };
        if tile(
            ui,
            row(plot.right(), rail, i, count),
            false,
            i,
            v,
            same,
            tip,
        ) {
            c = v;
        }
    }
    let foot = h.min(210.) * 0.17;
    let pad = (plot.width() * 0.10).clamp(13., 22.);
    let grid = Rect::from_min_max(
        plot.min + Vec2::new(pad, 11.),
        plot.max - Vec2::new(pad, foot + 4.),
    );
    let r = Rect::from_min_max(
        grid.min + Vec2::Y * grid.height() * 0.20,
        grid.max - Vec2::Y * 6.,
    );
    if r.width() < 12. || r.height() < 12. {
        return action;
    }
    for i in 0..=32 {
        let f = i as f32 / 32.;
        let color = p
            .text_muted
            .gamma_multiply(if i % 4 == 0 { 0.16 } else { 0.07 });
        let pt = plot_point(grid, f, f);
        paint.vline(pt.x, grid.y_range(), Stroke::new(0.8, color));
        paint.hline(grid.x_range(), pt.y, Stroke::new(0.8, color));
    }
    for y in [r.top(), r.bottom()] {
        paint.add(egui::Shape::dashed_line(
            &[egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
            Stroke::new(1., p.text_muted),
            2.,
            2.,
        ));
    }
    let x = plot_point(r, progress.clamp(0., 1.), 0.).x;
    paint.add(egui::Shape::dashed_line(
        &[egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
        Stroke::new(1., p.text),
        3.,
        2.,
    ));
    let ink = paint.with_clip_rect(ui.clip_rect().intersect(plot));
    let curve_shape = ink.add(egui::Shape::Noop);
    c = knobs(ui, r, c);
    ink.set(curve_shape, line(r, c, Stroke::new(2.8, p.accent)));
    for pt in [r.left_bottom(), r.right_top()] {
        paint.circle_filled(pt, 3., p.accent);
    }
    let nav = |right| {
        Rect::from_center_size(
            egui::pos2(
                if right {
                    plot.right() - 16.
                } else {
                    plot.left() + 16.
                },
                plot.bottom() - foot * 0.5,
            ),
            Vec2::new(32., foot),
        )
    };
    for (right, icon, tip) in [
        (false, Icon::Next(false), "Previous key"),
        (true, Icon::Next(true), "Next key"),
    ] {
        paint.rect_filled(nav(right).shrink(3.), 5., p.panel_alt);
        if transport_button(ui, nav(right), icon, 15., false, tip).clicked() {
            action.jump = if right { 1 } else { -1 };
        }
    }
    let text = match c {
        Curve::Motion { mode, handle, .. } if mode.is_steps() => {
            format!("{} · {:.0}", c.name(), 1. / handle[0].clamp(0.04, 1.))
        }
        _ => c.name().to_owned(),
    };
    paint.text(
        egui::pos2(plot.center().x, plot.bottom() - foot * 0.5),
        Align2::CENTER_CENTER,
        text,
        theme::font_semibold(if plot.width() < 164. { 10. } else { 11. }),
        p.text_muted,
    );
    if initial != Some(c) || action.all {
        action.change = Some(c);
    }
    action
}
