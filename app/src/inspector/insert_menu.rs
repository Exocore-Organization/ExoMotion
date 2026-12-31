//! Compact grouped insert tools shared by the stacked and desktop editors.
//! Only headers live in the rail; opening one uses the existing inspector
//! content area, so long tool lists never cover the canvas or the timeline.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Draw,
    Type,
    Objects,
    Rig,
    Image,
}

impl Group {
    pub(crate) const ALL: [Self; 5] = [
        Self::Draw,
        Self::Type,
        Self::Objects,
        Self::Rig,
        Self::Image,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Draw => "Draw",
            Self::Type => "Type",
            Self::Objects => "Objects",
            Self::Rig => "Rig",
            Self::Image => "Image",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Draw => "Drawing tools",
            Self::Type => "Text tools",
            Self::Objects => "Object & scene tools",
            Self::Rig => "Character & rig tools",
            Self::Image => "Image Studio tools",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Draw => Icon::Drawing,
            Self::Type => Icon::Text,
            Self::Objects => Icon::Group,
            Self::Rig => Icon::Parent,
            Self::Image => Icon::Media,
        }
    }
}

#[derive(Clone, Copy)]
struct OpenGroup {
    tab: AddSubTab,
    group: Group,
}

fn key(s: &EditorState) -> egui::Id {
    egui::Id::unique(("insert-tool-group", &s.project.id))
}

pub(crate) fn active(ctx: &egui::Context, s: &EditorState) -> Option<Group> {
    if s.tab != InspectorTab::Add || !s.inspector_open {
        return None;
    }
    ctx.data(|d| d.get_temp::<OpenGroup>(key(s)))
        .filter(|open| open.tab == s.add_tab)
        .map(|open| open.group)
}

pub(crate) fn clear(ctx: &egui::Context, s: &EditorState) {
    ctx.data_mut(|d| {
        d.remove::<OpenGroup>(key(s));
    });
}

pub(crate) fn select_tab(ctx: &egui::Context, s: &mut EditorState, tab: AddSubTab) {
    clear(ctx, s);
    if tab == AddSubTab::Packs {
        s.media_browser.reset_template_packs();
    }
    s.add_tab = tab;
}

/// Compact, touch-friendly expandable header. Use the same implementation for
/// desktop and phone rails so the actions and expansion state are consistent.
pub(crate) fn rail_header(ui: &mut egui::Ui, s: &EditorState, group: Group, height: f32) {
    let p = theme::palette();
    let open = active(ui.ctx(), s) == Some(group);
    let width = ui.available_width().max(1.);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter_at(rect);
    let card = rect.shrink2(Vec2::new(2., 1.));
    painter.rect_filled(
        card,
        6.,
        if open {
            p.nav_active_bg
        } else if response.hovered() {
            p.surface_hover
        } else {
            p.surface
        },
    );
    let color = if open { p.accent } else { p.text_muted };
    if open {
        painter.rect_filled(
            Rect::from_min_size(
                card.left_top() + Vec2::new(0., 4.),
                Vec2::new(2., (card.height() - 8.).max(0.)),
            ),
            1.,
            p.accent,
        );
    }
    let icon_size = if height >= 42. { 18. } else { 15. };
    widgets::paint_icon(
        &painter,
        group.icon(),
        Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + icon_size * 0.5 + 4.),
            Vec2::splat(icon_size),
        ),
        color,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 5.),
        Align2::CENTER_BOTTOM,
        group.label(),
        theme::font_medium(if width >= 50. { 10. } else { 9. }),
        color,
    );
    let cx = rect.right() - 8.;
    let cy = rect.top() + 9.;
    let sign = if open { -1. } else { 1. };
    painter.line_segment(
        [
            Pos2::new(cx - 3., cy - sign * 1.5),
            Pos2::new(cx, cy + sign * 1.5),
        ],
        Stroke::new(1.0, color),
    );
    painter.line_segment(
        [
            Pos2::new(cx, cy + sign * 1.5),
            Pos2::new(cx + 3., cy - sign * 1.5),
        ],
        Stroke::new(1.0, color),
    );
    if response
        .on_hover_text(format!(
            "{} · {}",
            group.title(),
            if open { "Collapse" } else { "Expand" }
        ))
        .clicked()
    {
        if open {
            clear(ui.ctx(), s);
        } else {
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    key(s),
                    OpenGroup {
                        tab: s.add_tab,
                        group,
                    },
                );
            });
        }
        ui.ctx().request_repaint();
    }
}

fn action(ui: &mut egui::Ui, icon: Icon, label: &str, description: &str) -> bool {
    let p = theme::palette();
    let width = ui.available_width().max(1.);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 42.), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        6.,
        if response.hovered() {
            p.surface_hover
        } else {
            p.surface
        },
    );
    widgets::paint_icon(
        &painter,
        icon,
        Rect::from_center_size(rect.left_center() + Vec2::X * 20., Vec2::splat(18.)),
        p.text,
    );
    let x = rect.left() + 37.;
    painter.text(
        Pos2::new(x, rect.center().y - 5.),
        Align2::LEFT_CENTER,
        label,
        theme::font_medium(11.5),
        p.text,
    );
    painter.text(
        Pos2::new(x, rect.center().y + 10.),
        Align2::LEFT_CENTER,
        description,
        theme::font_regular(9.5),
        p.text_muted,
    );
    response
        .on_hover_text(format!("{label}\n{description}"))
        .clicked()
}

fn change_tab(ui: &egui::Ui, s: &mut EditorState, tab: AddSubTab) {
    select_tab(ui.ctx(), s, tab);
}

/// Returns true when an expanded group was drawn. All entries dispatch to the
/// native editor/Studio/rig handlers; no duplicate or stub tool implementation.
pub(super) fn content(ui: &mut egui::Ui, s: &mut EditorState) -> bool {
    let Some(group) = active(ui.ctx(), s) else {
        return false;
    };
    let p = theme::palette();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(group.title())
                .font(theme::font_bold(12.))
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("×")
                .on_hover_text("Collapse insert tools")
                .clicked()
            {
                clear(ui.ctx(), s);
            }
        });
    });
    ui.separator();
    match group {
        Group::Draw => {
            if action(
                ui,
                Icon::Polygon,
                "Vector Drawing",
                "Editable points and paths",
            ) {
                clear(ui.ctx(), s);
                insert_tool(s, Icon::Polygon);
            } else if action(ui, Icon::Drawing, "Freehand Drawing", "Pencil strokes") {
                clear(ui.ctx(), s);
                insert_tool(s, Icon::Drawing);
                s.draw_tool = DrawTool::Pencil;
            } else if action(
                ui,
                Icon::Brush,
                "Brush drawing",
                "Paint with the native brush",
            ) {
                clear(ui.ctx(), s);
                insert_tool(s, Icon::Drawing);
                s.draw_tool = DrawTool::Brush;
            } else if action(
                ui,
                Icon::EditShape,
                "Shapes library",
                "Browse geometric shapes",
            ) {
                change_tab(ui, s, AddSubTab::Shape);
            }
        }
        Group::Type => {
            if action(ui, Icon::Text, "Text", "Create editable text") {
                clear(ui.ctx(), s);
                insert_tool(s, Icon::Text);
            } else if action(ui, Icon::Template, "Text styles", "Browse text FX presets") {
                change_tab(ui, s, AddSubTab::Template);
            } else if action(
                ui,
                Icon::Polygon,
                "3D text & scene",
                "Open native Studio tools",
            ) {
                change_tab(ui, s, AddSubTab::Scene);
            }
        }
        Group::Objects => {
            if action(ui, Icon::Camera, "Camera", "Add a camera layer") {
                clear(ui.ctx(), s);
                add_timed_layer(
                    s,
                    LayerKind::Camera,
                    "Camera",
                    LayerKind::Camera.timeline_color(),
                    0.5,
                );
                s.tab = InspectorTab::Camera;
            } else if action(ui, Icon::Null, "Null", "Add a transform parent") {
                clear(ui.ctx(), s);
                s.add_layer(
                    LayerKind::Null,
                    "Null",
                    "Null",
                    LayerKind::Null.timeline_color(),
                );
                s.tab = InspectorTab::Transform;
            } else if action(ui, Icon::Group, "Empty Group", "Organize layers") {
                clear(ui.ctx(), s);
                s.create_empty_group();
            } else if action(
                ui,
                Icon::Polygon,
                "Import 3D model",
                "Choose a supported model",
            ) {
                clear(ui.ctx(), s);
                s.media_browser.pick_model(ui.ctx());
            } else if action(ui, Icon::Polygon, "3D Studio", "3D scene and model tools") {
                change_tab(ui, s, AddSubTab::Scene);
            }
        }
        Group::Image => {
            use super::image_studio_ui::{self, Tool};
            let images = s
                .active_layers()
                .iter()
                .filter(|l| l.visible && image_studio_ui::usable(l))
                .map(|l| (l.id.clone(), l.name.clone()))
                .collect::<Vec<_>>();
            let selected = s
                .selected()
                .filter(|l| image_studio_ui::usable(l))
                .map(|l| (l.id.clone(), l.name.clone()));
            if let Some((id, name)) =
                selected.or_else(|| (images.len() == 1).then(|| images[0].clone()))
            {
                ui.label(
                    egui::RichText::new(format!("Image · {name}"))
                        .font(theme::font_medium(10.5))
                        .color(p.text_muted),
                );
                for (tool, icon, label, description) in [
                    (
                        Tool::Background,
                        Icon::Mask,
                        "Remove Background",
                        "Keep the subject · transparent cutout",
                    ),
                    (
                        Tool::Character,
                        Icon::Eraser,
                        "Remove Character",
                        "Fill the selected region",
                    ),
                    (
                        Tool::Enhance,
                        Icon::Effects,
                        "Enhance Image",
                        "Detail and optional 2× upscale",
                    ),
                ] {
                    if action(ui, icon, label, description) {
                        clear(ui.ctx(), s);
                        image_studio_ui::open(ui.ctx(), s, id.clone(), tool);
                        return true;
                    }
                }
            } else if images.is_empty() {
                if action(
                    ui,
                    Icon::Media,
                    "Import image",
                    "Choose a still image to edit",
                ) {
                    change_tab(ui, s, AddSubTab::Media);
                    return true;
                }
            } else {
                ui.label(
                    egui::RichText::new("Choose the image to edit.")
                        .font(theme::font_regular(10.5))
                        .color(p.text_muted),
                );
                for (id, name) in images {
                    if action(ui, Icon::Media, &name, "Open Image Studio") {
                        clear(ui.ctx(), s);
                        image_studio_ui::open(ui.ctx(), s, id, Tool::Background);
                        return true;
                    }
                }
            }
        }
        Group::Rig => {
            if action(
                ui,
                Icon::Layers,
                "Character packs",
                "Browse installed 2D resources",
            ) {
                change_tab(ui, s, AddSubTab::Packs);
            } else if action(
                ui,
                Icon::Polygon,
                "3D character tools",
                "Open Studio character tools",
            ) {
                change_tab(ui, s, AddSubTab::Scene);
            } else {
                ui.label(
                    egui::RichText::new("Portrait Rig")
                        .font(theme::font_medium(11.5))
                        .color(p.text),
                );
                let portraits = s
                    .active_layers()
                    .iter()
                    .filter(|l| l.visible && crate::portrait::usable(l))
                    .map(|l| (l.id.clone(), l.name.clone()))
                    .collect::<Vec<_>>();
                if portraits.is_empty() {
                    if action(
                        ui,
                        Icon::Media,
                        "Import portrait",
                        "Choose an image, then create a rig",
                    ) {
                        change_tab(ui, s, AddSubTab::Media);
                        return true;
                    }
                } else {
                    for (id, name) in portraits {
                        if action(
                            ui,
                            Icon::Parent,
                            &name,
                            "Open single-image portrait controls",
                        ) {
                            clear(ui.ctx(), s);
                            s.select_layer(Some(id));
                            s.tab = InspectorTab::Portrait;
                            return true;
                        }
                    }
                }
                ui.label(
                    egui::RichText::new("2D joints")
                        .font(theme::font_medium(11.5))
                        .color(p.text),
                );
                let candidates = rig_controls::entry_candidates(s);
                if candidates.is_empty() {
                    ui.label(egui::RichText::new("Place separate, unanimated sibling art first, or select an existing character rig.").font(theme::font_regular(10.5)).color(p.text_muted));
                } else {
                    ui.label(
                        egui::RichText::new("Choose a part or existing rig.")
                            .font(theme::font_regular(10.5))
                            .color(p.text_muted),
                    );
                    for (layer_id, name) in candidates {
                        if action(ui, Icon::Parent, &name, "Open 2D joint controls") {
                            clear(ui.ctx(), s);
                            s.select_layer(Some(layer_id));
                            s.tab = InspectorTab::Rig;
                            return true;
                        }
                    }
                }
            }
        }
    }
    true
}
