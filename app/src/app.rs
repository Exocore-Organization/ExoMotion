mod composition;
mod connect;
#[cfg(not(target_os = "android"))]
mod desktop_update;
mod home;
mod library;
mod preferences;
pub(crate) use home::LESSONS;
pub(crate) use library::cover;
mod leave;
mod output;
mod remote;
#[cfg(any(target_os = "android", test))]
mod session;
mod shortcuts;
mod startup;
mod template_browser;
#[cfg(test)]
mod sonic_capture_test;
mod workbench;
use crate::state::{EditorState, InspectorTab, ProjectPage};
use crate::{inspector, state, theme, timeline, viewport, widgets};
use eframe::egui::{self, Color32, RichText, Vec2};
use exomotion_shared::project::Project;
pub(crate) use output::element;
#[cfg(target_os = "android")]
pub(crate) use session::flush_on_pause;
use std::path::PathBuf;
use std::time::Instant;

struct EditorPanelWidths {
    left_rail: f32,
    right_rail: f32,
    inspector_min: f32,
    inspector_max: f32,
    inspector_default: f32,
}

const MOBILE_LAYOUT_BREAKPOINT: f32 = 600.0;
const HOME_MOBILE_BREAKPOINT: f32 = 767.0;
const TABLET_LAYOUT_BREAKPOINT: f32 = 1023.0;
const SIDEBAR_AUTO_COLLAPSE_BREAKPOINT: f32 = 1200.0;
const SIDEBAR_EXPANDED_WIDTH: f32 = 244.0;
const SIDEBAR_COLLAPSED_WIDTH: f32 = 76.0;
const CONTENT_MAX_WIDTH: f32 = 1180.0;
const CONTENT_SIDE_PADDING: [f32; 3] = [26.0, 22.0, 10.0];
pub(crate) fn is_mobile_layout(width: f32) -> bool {
    width <= MOBILE_LAYOUT_BREAKPOINT
}

fn is_home_mobile_layout(width: f32) -> bool {
    width <= HOME_MOBILE_BREAKPOINT
}

fn content_side_padding(viewport_width: f32) -> f32 {
    if viewport_width <= HOME_MOBILE_BREAKPOINT {
        CONTENT_SIDE_PADDING[2]
    } else if viewport_width <= TABLET_LAYOUT_BREAKPOINT {
        CONTENT_SIDE_PADDING[1]
    } else {
        CONTENT_SIDE_PADDING[0]
    }
}

fn content_layout_widths(available_width: f32, viewport_width: f32) -> (f32, f32, f32, f32) {
    let container_width = available_width.min(CONTENT_MAX_WIDTH);
    let centering_padding = ((available_width - container_width) * 0.5).max(0.0);
    let side_padding = content_side_padding(viewport_width).min(container_width * 0.5);
    let inner_width = (container_width - side_padding * 2.0).max(0.0);
    (
        container_width,
        centering_padding,
        side_padding,
        inner_width,
    )
}

fn desktop_header_control_rects(
    header_rect: egui::Rect,
    viewport_width: f32,
    search_width: f32,
    upload_width: f32,
) -> (egui::Rect, egui::Rect, egui::Rect) {
    let (container_width, centering_padding, side_padding, _) =
        content_layout_widths(header_rect.width(), viewport_width);
    let container_left = header_rect.left() + centering_padding;
    let content_left = container_left + side_padding;
    let content_right = container_left + container_width - side_padding;
    let center_y = header_rect.center().y;
    let search_rect = egui::Rect::from_center_size(
        egui::Pos2::new(content_left + search_width * 0.5, center_y),
        Vec2::new(search_width, 40.0),
    );
    let menu_rect = egui::Rect::from_center_size(
        egui::Pos2::new(content_right - 19.0, center_y),
        Vec2::splat(38.0),
    );
    let upload_rect = egui::Rect::from_center_size(
        egui::Pos2::new(menu_rect.left() - 10.0 - upload_width * 0.5, center_y),
        Vec2::new(upload_width, 38.0),
    );
    (search_rect, upload_rect, menu_rect)
}

fn sidebar_collapsed_by_default(width: f32) -> bool {
    width < SIDEBAR_AUTO_COLLAPSE_BREAKPOINT
}

fn sidebar_collapsed_for_width(width: f32, manual_override: Option<bool>) -> bool {
    manual_override.unwrap_or_else(|| sidebar_collapsed_by_default(width))
}

fn project_grid_layout(available_width: f32, mobile: bool) -> (usize, f32, f32) {
    let gap = if mobile { 12.0 } else { 16.0 };
    let columns = if mobile {
        1
    } else {
        (((available_width + gap) / (305.0 + gap)).floor() as usize).clamp(1, 3)
    };
    let card_width = (available_width - gap * columns.saturating_sub(1) as f32) / columns as f32;
    (columns, gap, card_width)
}

fn started_grid_layout(available_width: f32, mobile: bool) -> (usize, f32, f32) {
    let gap = if mobile { 12.0 } else { 18.0 };
    let columns = if mobile {
        1
    } else {
        (((available_width + gap) / (280.0 + gap)).floor() as usize).clamp(1, 2)
    };
    let card_width = (available_width - gap * columns.saturating_sub(1) as f32) / columns as f32;
    (columns, gap, card_width)
}

const LIBRARY_NAV: [(ProjectPage, &str, MobileNavIcon); 4] = [
    (ProjectPage::Home, "Home", MobileNavIcon::Home),
    (
        ProjectPage::Tutorials,
        "Tutorials",
        MobileNavIcon::Tutorials,
    ),
    (ProjectPage::Projects, "Projects", MobileNavIcon::Projects),
    (
        ProjectPage::Templates,
        "Templates",
        MobileNavIcon::Templates,
    ),
];

fn draw_desktop_navigation(
    ui: &mut egui::Ui,
    page: &mut ProjectPage,
    collapsed_target: &mut bool,
    collapse_progress: f32,
    settings_open: &mut bool,
    create_dialog: &mut bool,
    project_count: usize,
) {
    let palette = theme::palette();
    let area = ui.available_rect_before_wrap();
    let collapsed = collapse_progress >= 0.99;
    let label_alpha = (1.0 - collapse_progress / 0.25).clamp(0.0, 1.0);
    let compact = area.height() < 440.0;
    let padding = egui::lerp(14.0..=10.0, collapse_progress);
    let inner_width = (area.width() - padding * 2.0).max(44.0);
    let top_padding = if compact { 6.0 } else { 18.0 };
    let header_height = if collapsed {
        64.0
    } else if compact {
        38.0
    } else {
        30.0
    };
    let create_height = if compact { 48.0 } else { 44.0 };
    let nav_gap = if compact { 8.0 } else { 16.0 };
    let settings_height = if compact { 40.0 } else { 42.0 };
    let profile_height = if collapsed {
        if compact { 42.0 } else { 48.0 }
    } else if compact {
        54.0
    } else {
        54.0
    };
    let footer_height = settings_height + 8.0 + profile_height + 8.0;

    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0.0, palette.panel);
    painter.line_segment(
        [area.right_top(), area.right_bottom()],
        egui::Stroke::new(1.0, palette.border),
    );

    ui.add_space(top_padding);
    let (header_rect, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, header_height), egui::Sense::hover());
    draw_sidebar_header(
        ui,
        header_rect,
        collapsed,
        collapse_progress,
        label_alpha,
        collapsed_target,
    );
    ui.add_space(if collapsed {
        8.0
    } else if compact {
        8.0
    } else {
        14.0
    });

    let (create_slot, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, create_height), egui::Sense::hover());
    draw_sidebar_create_button(ui, create_slot, collapse_progress, collapsed, create_dialog);
    ui.add_space(nav_gap);

    let nav_height = (ui.available_height() - footer_height).max(0.0);
    let (nav_rect, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, nav_height), egui::Sense::hover());
    ui.scope_builder(egui::UiBuilder::new().max_rect(nav_rect), |ui| {
        ui.set_width(nav_rect.width());
        egui::ScrollArea::vertical()
            .id_salt("library-sidebar-nav")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_width(nav_rect.width());
                ui.spacing_mut().item_spacing.y = 4.0;
                for (target_page, label, icon) in LIBRARY_NAV {
                    if draw_sidebar_nav_item(
                        ui,
                        page,
                        target_page,
                        label,
                        icon,
                        collapsed,
                        collapse_progress,
                        label_alpha,
                    ) {
                        *page = target_page;
                    }
                }
            });
    });

    let (settings_rect, _) = ui.allocate_exact_size(
        Vec2::new(inner_width, settings_height),
        egui::Sense::hover(),
    );
    if draw_sidebar_settings_button(ui, settings_rect, collapsed, collapse_progress, label_alpha) {
        *settings_open = true;
    }
    ui.add_space(8.0);
    let (profile_rect, _) =
        ui.allocate_exact_size(Vec2::new(inner_width, profile_height), egui::Sense::hover());
    draw_sidebar_profile(
        ui,
        profile_rect,
        collapsed,
        collapse_progress,
        label_alpha,
        project_count,
    );
}

fn sidebar_text_color(color: Color32, alpha: f32) -> Color32 {
    color_with_opacity(color, alpha)
}

fn color_with_opacity(color: Color32, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * opacity).round() as u8,
    )
}

fn draw_sidebar_header(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
    collapsed_target: &mut bool,
) {
    let palette = theme::palette();
    let painter = ui.painter().clone();
    let brand_center = egui::Pos2::new(
        if collapsed {
            rect.center().x
        } else {
            rect.left() + 14.0
        },
        if collapsed {
            rect.top() + 13.0
        } else {
            rect.center().y
        },
    );
    widgets::paint_icon(
        &painter,
        widgets::Icon::Brand,
        egui::Rect::from_center_size(brand_center, Vec2::splat(25.0)),
        palette.text,
    );
    if !collapsed {
        painter.text(
            egui::Pos2::new(rect.left() + 36.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "ExoMotion",
            theme::font_extrabold(18.0),
            sidebar_text_color(palette.text, label_alpha),
        );
    }

    let toggle_rect = egui::Rect::from_center_size(
        egui::Pos2::new(
            if collapsed {
                rect.center().x
            } else {
                rect.right() - 15.0
            },
            if collapsed {
                rect.top() + 49.0
            } else {
                rect.center().y
            },
        ),
        Vec2::splat(30.0),
    );
    let response = ui.interact(
        toggle_rect,
        ui.make_persistent_id("sidebar-toggle"),
        egui::Sense::click(),
    );
    if response.hovered() {
        painter.rect_filled(toggle_rect, 8.0, palette.surface_hover);
    }
    if response.has_focus() {
        painter.rect_stroke(
            toggle_rect,
            8.0,
            egui::Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }

    let angle = collapse_progress * std::f32::consts::PI;
    let (sin, cos) = angle.sin_cos();
    let rotate = |offset: Vec2| {
        egui::Pos2::new(
            toggle_rect.center().x + offset.x * cos - offset.y * sin,
            toggle_rect.center().y + offset.x * sin + offset.y * cos,
        )
    };
    painter.line_segment(
        [rotate(Vec2::new(2.5, -5.0)), rotate(Vec2::new(-2.5, 0.0))],
        egui::Stroke::new(2.0, palette.text_muted),
    );
    painter.line_segment(
        [rotate(Vec2::new(-2.5, 0.0)), rotate(Vec2::new(2.5, 5.0))],
        egui::Stroke::new(2.0, palette.text_muted),
    );
    if response
        .on_hover_text(if *collapsed_target {
            "Expand sidebar"
        } else {
            "Collapse sidebar"
        })
        .clicked()
    {
        *collapsed_target = !*collapsed_target;
    }
}

fn draw_sidebar_create_button(
    ui: &mut egui::Ui,
    slot: egui::Rect,
    collapse_progress: f32,
    collapsed: bool,
    create_dialog: &mut bool,
) {
    let palette = theme::palette();
    let button_size = Vec2::new(
        egui::lerp(slot.width()..=slot.height().min(52.0), collapse_progress),
        slot.height(),
    );
    let rect = egui::Rect::from_center_size(slot.center(), button_size);
    let response = ui.interact(
        rect,
        ui.make_persistent_id("sidebar-create"),
        egui::Sense::click(),
    );
    let painter = ui.painter();
    let corner_radius = egui::lerp(12.0..=16.0, collapse_progress);
    painter.rect_filled(rect, corner_radius, palette.accent);
    if response.hovered() {
        painter.rect_filled(rect, corner_radius, palette.accent_dark);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            corner_radius,
            egui::Stroke::new(1.5, palette.text),
            egui::StrokeKind::Inside,
        );
    }
    let icon_color = palette.accent_text;
    let center = egui::Pos2::new(
        egui::lerp(rect.left() + 24.0..=rect.center().x, collapse_progress),
        rect.center().y,
    );
    painter.line_segment(
        [
            egui::Pos2::new(center.x - 7.0, center.y),
            egui::Pos2::new(center.x + 7.0, center.y),
        ],
        egui::Stroke::new(2.5, icon_color),
    );
    painter.line_segment(
        [
            egui::Pos2::new(center.x, center.y - 7.0),
            egui::Pos2::new(center.x, center.y + 7.0),
        ],
        egui::Stroke::new(2.5, icon_color),
    );
    if !collapsed && collapse_progress < 0.25 {
        painter.text(
            egui::Pos2::new(rect.left() + 48.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Create New",
            theme::font_bold(16.0),
            icon_color,
        );
        let shortcut_rect = egui::Rect::from_center_size(
            egui::Pos2::new(rect.right() - 21.0, rect.center().y),
            Vec2::new(18.0, 18.0),
        );
        painter.rect_filled(shortcut_rect, 5.0, palette.accent_soft);
        painter.text(
            shortcut_rect.center(),
            egui::Align2::CENTER_CENTER,
            "N",
            theme::font_mono(10.0),
            icon_color,
        );
    }
    if response.on_hover_text("Create New Project (N)").clicked() {
        *create_dialog = true;
    }
}

fn draw_sidebar_nav_item(
    ui: &mut egui::Ui,
    page: &ProjectPage,
    target_page: ProjectPage,
    label: &str,
    icon: MobileNavIcon,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
) -> bool {
    let palette = theme::palette();
    let row_height = egui::lerp(42.0..=52.0, collapse_progress);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), row_height),
        egui::Sense::click(),
    );
    let active = *page == target_page;
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 11.0, palette.nav_active_bg);
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::Pos2::new(rect.left(), rect.top() + 9.0),
                egui::Pos2::new(rect.left() + 3.0, rect.bottom() - 9.0),
            ),
            2.0,
            palette.accent_dark,
        );
    } else if response.hovered() || response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 11.0, palette.surface);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            11.0,
            egui::Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }

    let icon_center_x = egui::lerp(rect.left() + 25.0..=rect.center().x, collapse_progress);
    let icon_rect = egui::Rect::from_center_size(
        egui::Pos2::new(icon_center_x, rect.center().y),
        Vec2::splat(20.0),
    );
    draw_mobile_nav_icon(
        painter,
        icon,
        icon_rect,
        if active {
            palette.text
        } else {
            palette.text_muted
        },
    );
    if !collapsed {
        if target_page == ProjectPage::Projects {
            let badge = egui::Rect::from_center_size(
                egui::Pos2::new(rect.right() - 30.0, rect.center().y),
                Vec2::new(36.0, 18.0),
            );
            painter.rect_filled(badge, 6.0, palette.badge_new_bg);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "NEW",
                theme::font_extrabold(9.5),
                palette.badge_new_fg,
            );
        }
        painter.text(
            egui::Pos2::new(rect.left() + 50.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            if active {
                theme::font_semibold(14.0)
            } else {
                theme::font_medium(14.0)
            },
            sidebar_text_color(
                if active {
                    palette.text
                } else {
                    palette.text_muted
                },
                label_alpha,
            ),
        );
    }

    if collapsed {
        response.on_hover_text(label).clicked()
    } else {
        response.clicked()
    }
}

fn draw_sidebar_settings_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
) -> bool {
    let palette = theme::palette();
    let response = ui.interact(
        rect,
        ui.make_persistent_id("sidebar-settings"),
        egui::Sense::click(),
    );
    let painter = ui.painter();
    if response.hovered() || response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 12.0, palette.surface_hover);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let icon_center = egui::Pos2::new(
        egui::lerp(rect.left() + 25.0..=rect.center().x, collapse_progress),
        rect.center().y,
    );
    widgets::paint_icon(
        painter,
        widgets::Icon::Settings,
        egui::Rect::from_center_size(icon_center, Vec2::splat(21.0)),
        palette.text_muted,
    );
    if !collapsed {
        painter.text(
            egui::Pos2::new(rect.left() + 50.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Settings",
            theme::font_medium(14.0),
            sidebar_text_color(palette.text_muted, label_alpha),
        );
    }
    if collapsed {
        response.on_hover_text("Settings").clicked()
    } else {
        response.clicked()
    }
}

fn draw_sidebar_profile(
    ui: &mut egui::Ui,
    slot: egui::Rect,
    collapsed: bool,
    collapse_progress: f32,
    label_alpha: f32,
    project_count: usize,
) {
    let palette = theme::palette();
    let target_size = slot.height().min(44.0);
    let rect_width = egui::lerp(slot.width()..=target_size, collapse_progress);
    let rect = egui::Rect::from_center_size(slot.center(), Vec2::new(rect_width, slot.height()));
    let response = ui.interact(
        rect,
        ui.make_persistent_id("sidebar-profile"),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    if !collapsed {
        painter.rect_filled(
            rect,
            egui::lerp(16.0..=rect.width() * 0.5, collapse_progress),
            palette.surface,
        );
    } else if response.hovered() {
        painter.circle_filled(rect.center(), rect.width() * 0.5, palette.surface_hover);
    }
    let avatar_center = egui::Pos2::new(
        egui::lerp(rect.left() + 22.0..=rect.center().x, collapse_progress),
        rect.center().y,
    );
    let avatar_radius = egui::lerp(17.0..=20.0, collapse_progress);
    painter.circle_filled(avatar_center, avatar_radius, palette.avatar_bg);
    painter.circle_stroke(
        avatar_center + Vec2::new(0.0, -4.5),
        4.0,
        egui::Stroke::new(1.8, palette.text_on_art),
    );
    painter.add(egui::Shape::line(
        vec![
            avatar_center + Vec2::new(-8.0, 9.0),
            avatar_center + Vec2::new(-6.0, 3.0),
            avatar_center + Vec2::new(0.0, 0.0),
            avatar_center + Vec2::new(6.0, 3.0),
            avatar_center + Vec2::new(8.0, 9.0),
        ],
        egui::Stroke::new(1.8, palette.text_on_art),
    ));
    if !collapsed && label_alpha > 0.0 {
        let text_x = rect.left() + 48.0;
        painter.text(
            egui::Pos2::new(text_x, rect.center().y - 7.0),
            egui::Align2::LEFT_CENTER,
            "Local Workspace",
            theme::font_bold(13.5),
            sidebar_text_color(palette.text, label_alpha),
        );
        painter.text(
            egui::Pos2::new(text_x, rect.center().y + 9.0),
            egui::Align2::LEFT_CENTER,
            format!(
                "{project_count} project{} saved",
                if project_count == 1 { "" } else { "s" }
            ),
            theme::font_regular(11.5),
            sidebar_text_color(palette.text_muted, label_alpha),
        );
    }
    if collapsed {
        response.on_hover_text("Local Workspace");
    }
}

#[derive(Clone, Copy)]
enum MobileNavIcon {
    Home,
    Tutorials,
    Projects,
    Templates,
}

fn draw_mobile_nav_icon(
    painter: &egui::Painter,
    kind: MobileNavIcon,
    rect: egui::Rect,
    color: Color32,
) {
    let stroke = egui::Stroke::new(1.7, color);
    match kind {
        MobileNavIcon::Home => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 3.0, rect.center().y - 1.0),
                    egui::Pos2::new(rect.center().x, rect.top() + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 2.0),
                    egui::Pos2::new(rect.right() - 3.0, rect.center().y - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 4.0, rect.center().y - 1.0),
                    egui::Pos2::new(rect.left() + 4.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 4.0, rect.bottom() - 3.0),
                    egui::Pos2::new(rect.right() - 4.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 4.0, rect.bottom() - 3.0),
                    egui::Pos2::new(rect.right() - 4.0, rect.center().y - 1.0),
                ],
                stroke,
            );
        }
        MobileNavIcon::Tutorials => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                    egui::Pos2::new(rect.center().x, rect.top() + 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 3.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 8.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 8.0),
                    egui::Pos2::new(rect.center().x, rect.top() + 12.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 12.0),
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 5.0, rect.top() + 11.0),
                    egui::Pos2::new(rect.left() + 5.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 5.0, rect.top() + 11.0),
                    egui::Pos2::new(rect.right() - 5.0, rect.bottom() - 3.0),
                ],
                stroke,
            );
        }
        MobileNavIcon::Projects => {
            let project_rect = egui::Rect::from_min_max(
                egui::Pos2::new(rect.left() + 3.0, rect.top() + 4.0),
                egui::Pos2::new(rect.right() - 3.0, rect.bottom() - 3.0),
            );
            painter.rect_stroke(project_rect, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x - 3.0, rect.center().y - 3.0),
                    egui::Pos2::new(rect.center().x + 3.0, rect.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x + 3.0, rect.center().y),
                    egui::Pos2::new(rect.center().x - 3.0, rect.center().y + 3.0),
                ],
                stroke,
            );
        }
        MobileNavIcon::Templates => {
            let template_rect = egui::Rect::from_min_max(
                egui::Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
            );
            painter.rect_stroke(template_rect, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 7.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 7.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 7.0, rect.top() + 7.0),
                    egui::Pos2::new(rect.left() + 7.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
        }
    }
}

fn draw_mobile_search_icon(painter: &egui::Painter, rect: egui::Rect) {
    let stroke = egui::Stroke::new(1.8, theme::palette().text_dim);
    painter.circle_stroke(
        egui::Pos2::new(rect.center().x - 1.5, rect.center().y - 1.5),
        5.5,
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x + 2.5, rect.center().y + 2.5),
            egui::Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
        ],
        stroke,
    );
}

fn draw_upload_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let stroke = egui::Stroke::new(1.8, color);
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x, rect.top() + 2.0),
            egui::Pos2::new(rect.center().x, rect.center().y + 3.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x - 4.0, rect.top() + 6.0),
            egui::Pos2::new(rect.center().x, rect.top() + 2.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.center().x, rect.top() + 2.0),
            egui::Pos2::new(rect.center().x + 4.0, rect.top() + 6.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.left() + 2.0, rect.center().y),
            egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
            egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
            egui::Pos2::new(rect.right() - 2.0, rect.center().y),
        ],
        stroke,
    );
}

fn draw_header_search(ui: &mut egui::Ui, search_text: &mut String, width: f32) {
    let palette = theme::palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), egui::Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 11.0, palette.input_bg);
    painter.rect_stroke(
        rect,
        11.0,
        egui::Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    draw_mobile_search_icon(
        &painter,
        egui::Rect::from_center_size(
            egui::Pos2::new(rect.left() + 18.0, rect.center().y),
            Vec2::splat(16.0),
        ),
    );

    let trailing_width = if search_text.is_empty() { 30.0 } else { 34.0 };
    let input_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left() + 36.0, rect.top()),
        egui::Pos2::new(rect.right() - trailing_width, rect.bottom()),
    );
    let search = egui::TextEdit::singleline(search_text)
        .hint_text(
            RichText::new("Search projects, templates, or tutorials...").color(palette.text_dim),
        )
        .font(theme::font_regular(13.5))
        .text_color(palette.text)
        .desired_width(input_rect.width())
        .margin(Vec2::ZERO)
        .align(egui::Align2::LEFT_CENTER)
        .frame(egui::Frame::NONE);
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(input_rect), |ui| {
            ui.add_sized(input_rect.size(), search)
        })
        .inner;

    if search_text.is_empty() {
        painter.text(
            egui::Pos2::new(rect.right() - 15.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            "/",
            theme::font_mono(11.0),
            palette.text_dim,
        );
    } else {
        let clear_rect = egui::Rect::from_center_size(
            egui::Pos2::new(rect.right() - 17.0, rect.center().y),
            Vec2::splat(28.0),
        );
        let clear = ui.interact(
            clear_rect,
            ui.make_persistent_id("header-search-clear"),
            egui::Sense::click(),
        );
        if clear.hovered() {
            painter.circle_filled(clear_rect.center(), 13.0, palette.surface_hover);
        }
        let center = clear_rect.center();
        for (start, end) in [
            (Vec2::new(-3.5, -3.5), Vec2::new(3.5, 3.5)),
            (Vec2::new(3.5, -3.5), Vec2::new(-3.5, 3.5)),
        ] {
            painter.line_segment(
                [center + start, center + end],
                egui::Stroke::new(1.5, palette.text_muted),
            );
        }
        if clear.clicked() {
            search_text.clear();
        }
    }

    if response.has_focus() {
        painter.rect_stroke(
            rect,
            11.0,
            egui::Stroke::new(1.5, palette.accent_dark),
            egui::StrokeKind::Inside,
        );
    }
}

const UPLOAD_LABEL: &str = "Upload ZIP";

fn draw_header_upload_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let font = theme::font_semibold(13.0);
    let button_width = header_upload_button_width(ui);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(button_width, 38.0), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        10.0,
        if response.hovered() {
            palette.upload_hover
        } else {
            palette.upload_bg
        },
    );
    draw_upload_icon(
        painter,
        egui::Rect::from_min_size(
            egui::Pos2::new(rect.left() + 14.0, rect.top() + 11.0),
            Vec2::splat(16.0),
        ),
        palette.upload_fg,
    );
    painter.text(
        egui::Pos2::new(rect.left() + 37.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        UPLOAD_LABEL,
        font,
        palette.upload_fg,
    );
    response.on_hover_text("Upload an ExoMotion project ZIP")
}

fn draw_header_menu_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::click());
    let painter = ui.painter();
    painter.circle_filled(
        rect.center(),
        19.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    for y in [-6.0, 0.0, 6.0] {
        painter.line_segment(
            [
                egui::Pos2::new(rect.center().x - 7.0, rect.center().y + y),
                egui::Pos2::new(rect.center().x + 7.0, rect.center().y + y),
            ],
            egui::Stroke::new(
                1.8,
                if response.hovered() {
                    palette.text
                } else {
                    palette.text_muted
                },
            ),
        );
    }
    response.on_hover_text("Settings")
}

fn draw_header(
    ui: &mut egui::Ui,
    remote: &remote::Client,
    connections: &mut connect::Panel,
    search_text: &mut String,
    settings_open: &mut bool,
) -> Option<HeaderAction> {
    let mut action = None;
    let palette = theme::palette();
    let header_area = ui.available_rect_before_wrap();
    {
        let viewport_width = ui.ctx().input(|input| input.content_rect().width());
        let available_width = ui.available_width();
        let (_, _, _, controls_width) = content_layout_widths(available_width, viewport_width);
        let upload_width = header_upload_button_width(ui);
        let search_width = (controls_width - upload_width - 38.0 - 10.0)
            .min(460.0)
            .max(180.0);
        let (mut search_rect, upload_rect, menu_rect) =
            desktop_header_control_rects(header_area, viewport_width, search_width, upload_width);
        let mcp = egui::Rect::from_center_size(
            upload_rect.left_center() - egui::vec2(33., 0.),
            egui::vec2(50., 34.),
        );
        connections.trigger(ui, mcp);
        search_rect.max.x = search_rect.right().min(mcp.left() - 8.);
        if remote.active() && !theme::is_exocore() {
            let right = mcp.left() - 8.;
            search_rect.max.x = search_rect
                .right()
                .min((right - 204.).max(search_rect.left() + 115.));
            let area = egui::Rect::from_min_max(
                search_rect.right_top() + Vec2::X * 8.,
                egui::pos2(right, search_rect.bottom()),
            );
            remote.badge(ui, area, false);
        }
        let search_width = search_rect.width();
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(search_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| draw_header_search(ui, search_text, search_width),
        );
        if ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(upload_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                draw_header_upload_button,
            )
            .inner
            .clicked()
        {
            action = Some(HeaderAction::OpenProject);
        }
        if ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(menu_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                draw_header_menu_button,
            )
            .inner
            .clicked()
        {
            action = Some(HeaderAction::Settings);
        }
    }
    ui.painter_at(header_area).line_segment(
        [header_area.left_bottom(), header_area.right_bottom()],
        egui::Stroke::new(1.0, palette.border),
    );
    if action == Some(HeaderAction::Settings) {
        *settings_open = true;
    }
    action
}

fn header_upload_button_width(ui: &egui::Ui) -> f32 {
    let label_width = ui.ctx().fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                UPLOAD_LABEL.to_owned(),
                theme::font_semibold(13.0),
                theme::palette().upload_fg,
            )
            .size()
            .x
    });
    14.0 + 16.0 + 7.0 + label_width + 14.0
}

fn draw_section_header(ui: &mut egui::Ui, title: &str, show_view_all: bool) -> bool {
    let palette = theme::palette();
    let mut view_all = false;
    let width = ui.available_width();
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    let title_font = theme::font_extrabold(if mobile { 18.0 } else { 20.0 });
    let title_width = ui
        .painter()
        .layout_no_wrap(title.to_owned(), title_font.clone(), palette.text)
        .size()
        .x;
    let stacked = show_view_all && title_width + 80. > width;
    if stacked {
        ui.label(
            RichText::new(title)
                .font(title_font.clone())
                .color(palette.text),
        );
    }
    ui.allocate_ui_with_layout(
        Vec2::new(width, 32.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            if !stacked {
                ui.label(RichText::new(title).font(title_font).color(palette.text));
            }
            if show_view_all {
                let font = theme::font_medium(13.5);
                let color = palette.text_muted;
                let button_width = ui.ctx().fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap("View all ›".to_owned(), font.clone(), color)
                        .size()
                        .x
                });
                let right = ui.max_rect().right();
                let button_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(right - button_width, ui.max_rect().top()),
                    Vec2::new(button_width, 32.0),
                );
                let response = ui.interact(
                    button_rect,
                    ui.make_persistent_id(("section-view-all", title)),
                    egui::Sense::click(),
                );
                ui.painter().text(
                    egui::Pos2::new(button_rect.right(), button_rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "View all ›",
                    font,
                    if response.hovered() {
                        palette.text
                    } else {
                        color
                    },
                );
                view_all = response.clicked();
            }
        },
    );
    ui.add_space(if mobile { 11.0 } else { 14.0 });
    view_all
}

pub(crate) fn project_fps(project: &serde_json::Value) -> u64 {
    let numerator = project["frame_rate"]["numerator"].as_u64().unwrap_or(0);
    let denominator = project["frame_rate"]["denominator"]
        .as_u64()
        .unwrap_or(1)
        .max(1);
    numerator / denominator
}

fn project_ratio(project: &serde_json::Value) -> &'static str {
    let width = project["width"].as_u64().unwrap_or(1920);
    let height = project["height"].as_u64().unwrap_or(1080);
    if width * 9 == height * 16 {
        "16:9"
    } else if width * 16 == height * 9 {
        "9:16"
    } else if width == height {
        "1:1"
    } else if width * 5 == height * 4 {
        "4:5"
    } else if width * 3 == height * 4 {
        "4:3"
    } else {
        "Custom"
    }
}

fn project_resolution(project: &serde_json::Value) -> &'static str {
    let height = project["height"].as_u64().unwrap_or(1080);
    match height {
        2160 => "4K",
        720 => "720p",
        _ => "1080p",
    }
}

fn draw_dashed_rect(painter: &egui::Painter, rect: egui::Rect, stroke: egui::Stroke) {
    let rect = rect.shrink(0.75);
    let radius = rect.width().min(rect.height()).min(16.0);
    let corners = [
        (
            egui::Pos2::new(rect.right() - radius, rect.top() + radius),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::Pos2::new(rect.right() - radius, rect.bottom() - radius),
            0.0,
        ),
        (
            egui::Pos2::new(rect.left() + radius, rect.bottom() - radius),
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::Pos2::new(rect.left() + radius, rect.top() + radius),
            std::f32::consts::PI,
        ),
    ];
    let mut points = vec![egui::Pos2::new(rect.left() + radius, rect.top())];
    for (center, start_angle) in corners {
        points.push(center + Vec2::new(start_angle.cos() * radius, start_angle.sin() * radius));
        for step in 1..=8 {
            let angle = start_angle + std::f32::consts::FRAC_PI_2 * step as f32 / 8.0;
            points.push(center + Vec2::new(angle.cos() * radius, angle.sin() * radius));
        }
    }

    let mut drawing_dash = true;
    let mut remaining: f32 = 6.0;
    for index in 0..points.len() {
        let from = points[index];
        let to = points[(index + 1) % points.len()];
        let delta = to - from;
        let length = delta.length();
        if length <= 0.0 {
            continue;
        }
        let mut offset = 0.0;
        while offset < length {
            let segment_length = remaining.min(length - offset);
            if drawing_dash {
                painter.line_segment(
                    [
                        from + delta * (offset / length),
                        from + delta * ((offset + segment_length) / length),
                    ],
                    stroke,
                );
            }
            offset += segment_length;
            remaining -= segment_length;
            if remaining <= f32::EPSILON {
                drawing_dash = !drawing_dash;
                remaining = if drawing_dash { 6.0 } else { 4.0 };
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ProjectMetaIcon {
    Aspect,
    Resolution,
    Folder,
    Fps,
}

fn draw_project_meta_icon(
    painter: &egui::Painter,
    kind: ProjectMetaIcon,
    rect: egui::Rect,
    color: Color32,
) {
    let stroke = egui::Stroke::new(1.35, color);
    match kind {
        ProjectMetaIcon::Aspect => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 6.0),
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                    egui::Pos2::new(rect.left() + 6.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 6.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                    egui::Pos2::new(rect.right() - 6.0, rect.top() + 2.0),
                ],
                stroke,
            );
        }
        ProjectMetaIcon::Resolution => {
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                    egui::Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                ),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        ProjectMetaIcon::Folder => {
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::Pos2::new(rect.left() + 1.0, rect.top() + 4.0),
                    egui::Pos2::new(rect.right() - 1.0, rect.bottom() - 2.0),
                ),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 2.0, rect.top() + 4.0),
                    egui::Pos2::new(rect.left() + 5.0, rect.top() + 1.0),
                ],
                stroke,
            );
        }
        ProjectMetaIcon::Fps => {
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.top() + 1.0),
                    egui::Pos2::new(rect.right() - 1.0, rect.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.right() - 1.0, rect.center().y),
                    egui::Pos2::new(rect.center().x, rect.bottom() - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.center().x, rect.bottom() - 1.0),
                    egui::Pos2::new(rect.left() + 1.0, rect.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(rect.left() + 1.0, rect.center().y),
                    egui::Pos2::new(rect.center().x, rect.top() + 1.0),
                ],
                stroke,
            );
        }
    }
}

fn create_project_card(ui: &mut egui::Ui, mobile: bool) -> egui::Response {
    let palette = theme::palette();
    let height = if mobile { 78.0 } else { 112.0 };
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::click(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        16.0,
        if response.hovered() {
            palette.card_hover
        } else {
            palette.card
        },
    );
    draw_dashed_rect(
        &painter,
        rect,
        egui::Stroke::new(
            2.0,
            if response.hovered() {
                palette.accent_dark
            } else {
                palette.border_dashed
            },
        ),
    );
    let label_size = if mobile { 15.0 } else { 16.5 };
    let label_font = theme::font_semibold(label_size);
    let label_color = palette.text;
    let label_width = ui.ctx().fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                "Create New Project".to_owned(),
                label_font.clone(),
                label_color,
            )
            .size()
            .x
    });
    let group_width = 38.0 + 12.0 + label_width;
    let group_left = rect.center().x - group_width * 0.5;
    let circle_rect = egui::Rect::from_center_size(
        egui::Pos2::new(group_left + 19.0, rect.center().y),
        Vec2::splat(38.0),
    );
    painter.circle_filled(circle_rect.center(), 19.0, palette.accent);
    for d in [Vec2::X, Vec2::Y] {
        painter.line_segment(
            [circle_rect.center() - d * 7., circle_rect.center() + d * 7.],
            egui::Stroke::new(1.7, palette.accent_text),
        );
    }
    let label_pos = egui::Pos2::new(group_left + 50.0, rect.center().y);
    painter.text(
        label_pos,
        egui::Align2::LEFT_CENTER,
        "Create New Project",
        label_font,
        label_color,
    );
    response
}

fn truncate_project_title(
    ui: &egui::Ui,
    title: &str,
    max_width: f32,
    font: egui::FontId,
    color: Color32,
) -> String {
    ui.ctx().fonts_mut(|fonts| {
        let mut characters: Vec<char> = title.chars().collect();
        loop {
            let mut candidate: String = characters.iter().collect();
            if candidate != title {
                candidate.push('…');
            }
            if fonts
                .layout_no_wrap(candidate.clone(), font.clone(), color)
                .size()
                .x
                <= max_width
            {
                return candidate;
            }
            if characters.pop().is_none() {
                return "…".to_owned();
            }
        }
    })
}

fn project_card(
    ui: &mut egui::Ui,
    project: &serde_json::Value,
    mobile: bool,
    selecting: bool,
    selected: bool,
    trash: bool,
) -> Option<ProjectCardAction> {
    let palette = theme::palette();
    let height = if mobile { 88.0 } else { 112.0 };
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::click(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, if response.hovered() { 1.0 } else { 2.0 }))
            .expand(if response.hovered() { 4.0 } else { 2.0 }),
        16.0,
        palette.shadow_color,
    );
    painter.rect_filled(
        rect,
        16.0,
        if response.hovered() {
            palette.card_hover
        } else {
            palette.card
        },
    );
    painter.rect_stroke(
        rect,
        16.0,
        egui::Stroke::new(
            1.0,
            if response.hovered() {
                palette.accent_dark
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let padding = if mobile { 10.0 } else { 12.0 };
    let thumb_width = if mobile { 72.0 } else { 92.0 };
    let thumb_height = if mobile { 72.0 } else { 84.0 };
    let thumb = egui::Rect::from_min_size(
        egui::Pos2::new(rect.left() + padding, rect.center().y - thumb_height * 0.5),
        Vec2::new(thumb_width, thumb_height),
    );
    library::thumbnail(&painter, thumb, project);
    if selected {
        painter.rect_stroke(
            rect,
            14.,
            egui::Stroke::new(2., palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let badge_rect = egui::Rect::from_center_size(
        egui::Pos2::new(thumb.center().x, thumb.bottom() - 10.0),
        Vec2::new(60.0, 16.0),
    );
    painter.rect_filled(badge_rect, 6.0, palette.thumbnail_overlay);
    painter.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        {
            let secs =
                project["duration_frames"].as_u64().unwrap_or(0) / project_fps(project).max(1);
            format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
        },
        theme::font_mono_semibold(10.0),
        palette.text_on_art,
    );
    let title = project["title"].as_str().unwrap_or("Untitled Project");
    let id = project["id"].as_str().unwrap_or_default().to_owned();
    let text_left = thumb.right() + 14.0;
    let title_pos = egui::Pos2::new(text_left, rect.top() + 23.0);
    let title_color = palette.text;
    let title_font = theme::font_bold(if mobile { 14.5 } else { 15.5 });
    let title_right = rect.right() - if mobile { 42.0 } else { 48.0 };
    let title_display = truncate_project_title(
        ui,
        title,
        (title_right - text_left).max(0.0),
        title_font.clone(),
        title_color,
    );
    painter.text(
        title_pos,
        egui::Align2::LEFT_CENTER,
        title_display,
        title_font,
        title_color,
    );
    let meta_color = palette.text_muted;
    let meta_y = rect.top() + 55.0;
    let meta_col2 = text_left + ((rect.right() - text_left - 4.) * 0.5).min(82.0);
    let meta_row2 = meta_y + 18.0;
    let meta_icon_size = Vec2::splat(12.0);
    let meta_font = theme::font_regular(if rect.width() < 265. { 9.5 } else { 11. });

    let ratio_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(text_left + 6.0, meta_y), meta_icon_size);
    draw_project_meta_icon(
        &painter,
        ProjectMetaIcon::Aspect,
        ratio_icon_rect,
        meta_color,
    );
    painter.text(
        egui::Pos2::new(text_left + 16.0, meta_y),
        egui::Align2::LEFT_CENTER,
        project_ratio(project),
        meta_font.clone(),
        meta_color,
    );
    let resolution_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(meta_col2 + 6.0, meta_y), meta_icon_size);
    draw_project_meta_icon(
        &painter,
        ProjectMetaIcon::Resolution,
        resolution_icon_rect,
        meta_color,
    );
    painter.text(
        egui::Pos2::new(meta_col2 + 16.0, meta_y),
        egui::Align2::LEFT_CENTER,
        project_resolution(project),
        meta_font.clone(),
        meta_color,
    );
    let folder_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(text_left + 6.0, meta_row2), meta_icon_size);
    draw_project_meta_icon(
        &painter,
        ProjectMetaIcon::Folder,
        folder_icon_rect,
        palette.folder_icon,
    );
    painter.text(
        egui::Pos2::new(text_left + 16.0, meta_row2),
        egui::Align2::LEFT_CENTER,
        {
            let kb = project["bytes"].as_u64().unwrap_or(0).div_ceil(1024);
            if kb >= 1024 {
                format!("{:.1}MB", kb as f32 / 1024.)
            } else {
                format!("{kb}KB")
            }
        },
        meta_font.clone(),
        meta_color,
    );
    let fps_icon_rect =
        egui::Rect::from_center_size(egui::Pos2::new(meta_col2 + 6.0, meta_row2), meta_icon_size);
    draw_project_meta_icon(&painter, ProjectMetaIcon::Fps, fps_icon_rect, meta_color);
    painter.text(
        egui::Pos2::new(meta_col2 + 16.0, meta_row2),
        egui::Align2::LEFT_CENTER,
        format!("{}fps", project_fps(project)),
        meta_font,
        meta_color,
    );
    let more_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.right() - 24.0, rect.top() + 24.0),
        Vec2::splat(32.0),
    );
    if selecting || trash {
        let color = if selected {
            palette.accent
        } else {
            palette.text_muted
        };
        painter.circle_stroke(more_rect.center(), 10., egui::Stroke::new(1.5, color));
        if selected {
            painter.circle_filled(more_rect.center(), 6.5, color);
        }
        return response.clicked().then_some(ProjectCardAction::Toggle(id));
    }
    if response.secondary_clicked()
        || (response.clicked() && ui.input(|i| i.modifiers.command || i.modifiers.shift))
    {
        return Some(ProjectCardAction::Toggle(id));
    }
    let more_response = ui.interact(
        more_rect,
        ui.make_persistent_id(("project-more", &id)),
        egui::Sense::click(),
    );
    if more_response.hovered() {
        painter.circle_filled(more_rect.center(), 16.0, palette.surface);
    }
    for offset in [-5.0, 0.0, 5.0] {
        painter.circle_filled(
            more_rect.center() + Vec2::new(offset, 0.0),
            1.5,
            if more_response.hovered() {
                palette.text
            } else {
                meta_color
            },
        );
    }
    let mut action = None;
    egui::Popup::menu(&more_response).show(|ui| {
        use widgets::Icon;
        ui.set_min_width(178.);
        ui.spacing_mut().item_spacing.y = 3.;
        for (label, icon, choice) in [
            (
                "Open in Editor",
                Icon::PlayOutline,
                ProjectCardAction::Open(id.clone()),
            ),
            ("Select", Icon::Multi, ProjectCardAction::Toggle(id.clone())),
            (
                "Rename",
                Icon::Pencil,
                ProjectCardAction::Rename(id.clone()),
            ),
            (
                "Duplicate",
                Icon::Duplicate,
                ProjectCardAction::Duplicate(id.clone()),
            ),
            (
                "Delete",
                Icon::Delete,
                ProjectCardAction::Delete(id.clone()),
            ),
        ] {
            let danger = matches!(choice, ProjectCardAction::Delete(_));
            if danger {
                ui.separator();
            }
            let color = if danger { palette.danger } else { palette.text };
            let (row, hit) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.), egui::Sense::click());
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            if hit.hovered() || hit.has_focus() || hit.is_pointer_button_down_on() {
                ui.painter().rect_filled(
                    row,
                    8,
                    if danger {
                        palette.danger_soft
                    } else {
                        palette.upload_bg
                    },
                );
            }
            widgets::paint_icon(
                ui.painter(),
                icon,
                egui::Rect::from_center_size(
                    row.left_center() + Vec2::new(20., 0.),
                    Vec2::splat(19.),
                ),
                color,
            );
            ui.painter().text(
                row.left_center() + Vec2::new(40., 0.),
                egui::Align2::LEFT_CENTER,
                label,
                theme::font_semibold(14.),
                color,
            );
            if hit.clicked() {
                action = Some(choice);
                ui.close();
            }
        }
    });
    if response.clicked() {
        action = Some(ProjectCardAction::Open(id));
    }
    action
}

fn draw_project_grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    app: &mut MotionApp,
    include_create: bool,
    limit: Option<usize>,
) {
    let mobile = is_home_mobile_layout(ui.ctx().input(|input| input.content_rect().width()));
    let projects = app.filtered_projects();
    let project_count = projects.len().min(limit.unwrap_or(usize::MAX));
    let mut action = None;
    if projects.is_empty() && !include_create {
        ui.label(
            RichText::new("No projects yet. Create one or open an ExoMotion project file.")
                .color(theme::palette().text_muted),
        );
        return;
    }
    let (columns, gap, card_width) = project_grid_layout(ui.available_width(), mobile);
    let item_count = project_count + usize::from(include_create);
    let create_height = if mobile { 78.0 } else { 112.0 };
    let project_height = if mobile { 88.0 } else { 112.0 };
    for row_start in (0..item_count).step_by(columns) {
        let row_end = (row_start + columns).min(item_count);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for item_index in row_start..row_end {
                if item_index > row_start {
                    ui.add_space(gap);
                }
                if include_create && item_index == 0 {
                    ui.allocate_ui(Vec2::new(card_width, create_height), |ui| {
                        if create_project_card(ui, mobile).clicked() {
                            app.create_dialog = true;
                        }
                    });
                } else {
                    let project_index = item_index - usize::from(include_create);
                    if let Some(project) = projects.get(project_index) {
                        ui.allocate_ui(Vec2::new(card_width, project_height), |ui| {
                            if let Some(project_action) = project_card(
                                ui,
                                project,
                                mobile,
                                app.library.selecting,
                                app.library
                                    .selected
                                    .contains(project["id"].as_str().unwrap_or("")),
                                app.page == ProjectPage::Projects
                                    && app.library_section == LibrarySection::Trash,
                            ) {
                                action = Some(project_action);
                            }
                        });
                    }
                }
            }
        });
    }
    if let Some(action) = action {
        app.card_action(ctx, action);
    }
}

pub(crate) const TUTORIALS: [(&str, &str); 3] = [
    (
        "Getting Started - Part One",
        "Learn the basics of layers and the timeline.",
    ),
    (
        "Getting Started - Part Two",
        "Move a shape with position keyframes.",
    ),
    ("Smooth Transitions", "Fine-tune speed with easing curves."),
];

fn draw_settings_close_button(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.circle_filled(rect.center(), 18.0, palette.surface);
    widgets::paint_icon(
        &painter,
        widgets::Icon::Close,
        rect.shrink(10.),
        palette.text_muted,
    );
    response
}

fn draw_settings_toggle(ui: &mut egui::Ui, value: &mut bool) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(46.0, 26.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        13.0,
        if *value {
            palette.accent
        } else {
            palette.surface_hover
        },
    );
    let knob_x = if *value {
        rect.right() - 13.0
    } else {
        rect.left() + 13.0
    };
    painter.circle_filled(
        egui::Pos2::new(knob_x, rect.center().y),
        10.0,
        palette.panel,
    );
    if response.clicked() {
        *value = !*value;
    }
    response
}

fn draw_settings_link_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let palette = theme::palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        14.0,
        if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        },
    );
    painter.text(
        egui::Pos2::new(rect.left() + 16.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        palette.text,
    );
    painter.text(
        egui::Pos2::new(rect.right() - 16.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "›",
        egui::FontId::proportional(18.0),
        palette.text_muted,
    );
    response
}

fn draw_workspace_choice(ui: &mut egui::Ui, workspace: &mut theme::WorkspaceTheme, open: &mut bool) {
    let p = theme::palette();
    let (header, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.), egui::Sense::click());
    let painter = ui.painter_at(header);
    if response.hovered() || response.has_focus() { painter.rect_filled(header, 7., p.surface_hover); }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true,
        format!("Themes, active {}, {}", workspace.label(), if *open { "collapse" } else { "expand" })));
    painter.text(header.left_top()+Vec2::new(3., 5.), egui::Align2::LEFT_TOP, "Themes", theme::font_bold(15.), p.text);
    painter.text(header.left_top()+Vec2::new(3., 27.), egui::Align2::LEFT_TOP,
        format!("Active: {}", workspace.label()), theme::font_regular(11.), p.text_muted);
    let button = egui::Rect::from_center_size(header.right_center()-Vec2::X*30.,Vec2::new(56.,29.));
    painter.rect_filled(button, 6., p.panel);
    painter.text(button.center()-Vec2::X*5.,egui::Align2::CENTER_CENTER,if *open {"Close"} else {"Open"},theme::font_semibold(10.),p.accent);
    let c=button.right_center()-Vec2::X*8.;
    let dy = if *open {-3.} else {3.};
    painter.line_segment([c+Vec2::new(-3.,-dy*0.5),c+Vec2::new(0.,dy*0.5)],egui::Stroke::new(1.3,p.accent));
    painter.line_segment([c+Vec2::new(0.,dy*0.5),c+Vec2::new(3.,-dy*0.5)],egui::Stroke::new(1.3,p.accent));
    if response.clicked() { *open = !*open; ui.ctx().request_repaint(); }
    if !*open { return; }
    ui.separator();
    ui.label(RichText::new("Choose a workspace. Projects and tools are shared by every theme.").size(12.).color(p.text_muted));
    for option in theme::WorkspaceTheme::ALL {
        let description=option.description();
        let selected = *workspace == option;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.), egui::Sense::click());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8., if selected { p.nav_active_bg } else { p.panel });
        painter.rect_stroke(rect, 8., egui::Stroke::new(1., if selected { p.accent } else { p.border }), egui::StrokeKind::Inside);
        painter.text(rect.left_top() + Vec2::new(12., 10.), egui::Align2::LEFT_TOP, option.label(), theme::font_semibold(14.), p.text);
        painter.text(rect.left_top() + Vec2::new(12., 30.), egui::Align2::LEFT_TOP, description, theme::font_regular(10.), p.text_muted);
        let center = rect.right_center() - Vec2::new(15., 0.);
        painter.circle_stroke(center, 7., egui::Stroke::new(1.4, if selected { p.accent } else { p.text_dim }));
        if selected { painter.circle_filled(center, 3.5, p.accent); }
        if response.clicked() {
            *workspace = option;
            ui.ctx().request_repaint();
        }
    }
}

fn draw_settings_appearance(ui: &mut egui::Ui, mode: &mut theme::ThemeMode) {
    let palette = theme::palette();
    ui.label(
        RichText::new("Appearance")
            .size(12.0)
            .strong()
            .color(palette.text_muted),
    );
    egui::Frame::new()
        .fill(palette.panel)
        .inner_margin(4.0)
        .corner_radius(14.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| {
                let button_width = (ui.available_width() - 8.0) / 3.0;
                for (option, label) in [
                    (theme::ThemeMode::Light, "LIGHT"),
                    (theme::ThemeMode::Dark, "DARK"),
                    (theme::ThemeMode::System, "SYSTEM"),
                ] {
                    let active = *mode == option;
                    if ui
                        .add_sized(
                            [button_width, 32.0],
                            egui::Button::new(
                                RichText::new(label).size(12.0).strong().color(if active {
                                    palette.accent
                                } else {
                                    palette.text
                                }),
                            )
                            .fill(if active {
                                palette.segmented_active_bg
                            } else {
                                palette.panel
                            })
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(10.0),
                        )
                        .clicked()
                    {
                        *mode = option;
                    }
                }
            });
        });
}

fn draw_settings_drawer(
    ctx: &egui::Context,
    app: &mut MotionApp,
    just_opened: bool,
) -> Option<egui::Rect> {
    if !app.settings_open {
        return None;
    }
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        app.settings_open = false;
        return None;
    }

    let content_rect = ctx.content_rect();
    let phone = is_home_mobile_layout(content_rect.width());
    let drawer_width = (content_rect.width() * if phone { 0.80 } else { 0.92 })
        .clamp(230., 356.)
        .min(content_rect.width());
    let drawer_size = Vec2::new(drawer_width, content_rect.height());
    let drawer_rect = egui::Rect::from_min_size(
        egui::Pos2::new(
            if phone {
                content_rect.left()
            } else {
                content_rect.right() - drawer_width
            },
            content_rect.top(),
        ),
        drawer_size,
    );
    let palette = theme::palette();
    // A tapped Area can be raised within Foreground on the next pass.
    // Keep the scrim and its hit target entirely outside the drawer.
    let mut outside = content_rect;
    if phone {
        outside.min.x = drawer_rect.right();
    } else {
        outside.max.x = drawer_rect.left();
    }
    let backdrop_response = egui::Area::new(egui::Id::unique("settings-drawer-backdrop"))
        .movable(false)
        .interactable(true)
        .sense(egui::Sense::click())
        .constrain(false)
        .order(egui::Order::Foreground)
        .fixed_pos(outside.min)
        .default_size(outside.size())
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(outside.size(), egui::Sense::hover());
            ui.painter_at(rect).rect_filled(rect, 0.0, palette.scrim);
        });
    let pointer_clicked_outside = ctx.input(|input| {
        input.pointer.primary_clicked()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|position| !drawer_rect.contains(position))
    });
    let backdrop_clicked = backdrop_response.response.clicked() || pointer_clicked_outside;
    if backdrop_clicked && !just_opened {
        app.settings_open = false;
        return None;
    }

    let drawer_response = egui::Area::new(egui::Id::unique("settings-drawer"))
        .movable(false)
        .interactable(true)
        .sense(egui::Sense::click())
        .constrain(false)
        .order(egui::Order::Foreground)
        .fixed_pos(drawer_rect.min)
        .default_size(drawer_size)
        .show(ctx, |ui| {
            ui.set_min_size(drawer_size);
            ui.set_max_size(drawer_size);
            ui.allocate_ui(drawer_size, |ui| {
                egui::Frame::new()
                    .fill(palette.panel)
                    .inner_margin(egui::Margin {
                        left: 18,
                        right: 18,
                        top: 20,
                        bottom: 28,
                    })
                    .shadow(egui::Shadow {
                        offset: [-8, 0],
                        blur: 28,
                        spread: 0,
                        color: palette.shadow_color,
                    })
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("settings-drawer-scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 14.0;
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Settings")
                                                .size(21.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if draw_settings_close_button(ui).clicked() {
                                                    app.settings_open = false;
                                                }
                                            },
                                        );
                                    });

                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(12.0)
                                        .corner_radius(12.0)
                                        .show(ui, |ui| draw_workspace_choice(ui, &mut app.workspace_theme, &mut app.themes_open));
                                    // Keep the preview memory control reachable on small displays.
                                    // The new theme panel must not push it below the first screen.
                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(12.0)
                                        .corner_radius(12.0)
                                        .show(ui, |ui| app.playback_meter.settings(ui, &mut app.ram_limit_mib));
                                    app.connections.update_card(ui);
                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(12.0)
                                        .corner_radius(14.0)
                                        .show(ui, |ui| app.voice_panel.settings_draw(ui));
                                    egui::Frame::new()
                                        .fill(palette.surface)
                                        .inner_margin(16.0)
                                        .corner_radius(18.0)
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 16.0;
                                            draw_settings_appearance(ui, &mut app.theme_mode);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if drawer_width < 260. {
                                                        "Reduce motion"
                                                    } else {
                                                        "Reduce Home motion"
                                                    })
                                                    .size(13.)
                                                    .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        draw_settings_toggle(
                                                            ui,
                                                            &mut app.feed.reduced,
                                                        );
                                                    },
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if drawer_width < 260. {
                                                        "Low quality"
                                                    } else {
                                                        "Low Quality Preview"
                                                    })
                                                    .size(14.0)
                                                    .strong()
                                                    .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if draw_settings_toggle(
                                                            ui,
                                                            &mut app.low_quality_preview,
                                                        )
                                                        .clicked()
                                                        {
                                                            app.preview_mode = if app
                                                                .low_quality_preview
                                                            {
                                                                crate::playback::Quality::Quarter
                                                            } else {
                                                                crate::playback::Quality::Auto
                                                            };
                                                        }
                                                    },
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Playback stats")
                                                        .size(14.)
                                                        .strong()
                                                        .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        draw_settings_toggle(
                                                            ui,
                                                            &mut app.show_performance,
                                                        );
                                                    },
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(if drawer_width < 300. {
                                                        "Layer duration"
                                                    } else {
                                                        "Default Layer Duration"
                                                    })
                                                    .size(14.0)
                                                    .strong()
                                                    .color(palette.text),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut().interact_size.y = 38.0;
                                                        ui.style_mut()
                                                            .visuals
                                                            .widgets
                                                            .inactive
                                                            .bg_fill = palette.panel;
                                                        ui.style_mut()
                                                            .visuals
                                                            .widgets
                                                            .inactive
                                                            .bg_stroke =
                                                            egui::Stroke::new(1.0, palette.border);
                                                        ui.style_mut()
                                                            .visuals
                                                            .widgets
                                                            .inactive
                                                            .corner_radius =
                                                            egui::CornerRadius::same(12);
                                                        let duration_width = if drawer_width < 300.0
                                                        {
                                                            55.0
                                                        } else {
                                                            96.0
                                                        };
                                                        egui::ComboBox::from_id_salt(
                                                            "default-layer-duration",
                                                        )
                                                        .selected_text(&app.default_duration)
                                                        .width(duration_width)
                                                        .show_ui(ui, |ui| {
                                                            for duration in ["1s", "2s", "3s", "5s"]
                                                            {
                                                                ui.selectable_value(
                                                                    &mut app.default_duration,
                                                                    duration.to_owned(),
                                                                    duration,
                                                                );
                                                            }
                                                        });
                                                    },
                                                );
                                            });
                                            ui.label(
                                                RichText::new("Audio Resampling")
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.text_muted),
                                            );
                                            egui::Frame::new()
                                                .fill(palette.panel)
                                                .inner_margin(4.0)
                                                .corner_radius(14.0)
                                                .show(ui, |ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    ui.horizontal(|ui| {
                                                        let button_width =
                                                            (ui.available_width() - 8.0) / 3.0;
                                                        for option in ["LOW", "HIGH", "ULTRA"] {
                                                            let active =
                                                                app.audio_resampling == option;
                                                            let response = ui.add_sized(
                                                                [button_width, 32.0],
                                                                egui::Button::new(
                                                                    RichText::new(option)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(if active {
                                                                            palette.accent
                                                                        } else {
                                                                            palette.text
                                                                        }),
                                                                )
                                                                .fill(if active {
                                                                    palette.segmented_active_bg
                                                                } else {
                                                                    palette.panel
                                                                })
                                                                .stroke(egui::Stroke::NONE)
                                                                .corner_radius(10.0),
                                                            );
                                                            if response.clicked() {
                                                                app.audio_resampling =
                                                                    option.to_owned();
                                                            }
                                                        }
                                                    });
                                                });
                                        });

                                    crate::server::pet::settings_ui(ui);
                                    for label in [
                                        "About",
                                        "Privacy Settings",
                                        "Open Source Libraries",
                                        "Get Support",
                                    ] {
                                        if draw_settings_link_row(ui, label).clicked() {
                                            app.settings_open = false;
                                            app.feed.info = Some(label);
                                        }
                                    }
                                });
                            });
                    });
            });
        });
    Some(drawer_response.response.rect)
}

fn draw_content(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut MotionApp) {
    let page = app.page;
    let available_width = ui.available_width();
    let viewport_width = ctx.input(|input| input.content_rect().width());
    let (content_width, centering_padding, side_padding, inner_width) =
        content_layout_widths(available_width, viewport_width);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if centering_padding > 0.0 {
            ui.add_space(centering_padding);
        }
        ui.vertical(|ui| {
            ui.set_width(content_width);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side_padding);
                ui.vertical(|ui| {
                    ui.set_width(inner_width);
                    let progress = app.feed.progress(ctx, page);
                    ui.set_opacity(0.5 + progress * 0.5);
                    ui.add_space((1. - progress) * 9.);
                    if page != ProjectPage::Projects && app.library.selecting {
                        app.library.cancel();
                    }
                    match page {
                        ProjectPage::Home => home::feed(ui, ctx, app),
                        ProjectPage::Projects => library::projects(ui, ctx, app),
                        ProjectPage::Templates => home::templates(ui, app),
                        ProjectPage::Tutorials => home::tutorials(ui, app),
                        ProjectPage::Editor => {}
                    }
                    if !app.status.is_empty() && app.page != ProjectPage::Editor {
                        ui.add_space(14.0);
                        ui.label(RichText::new(&app.status).color(theme::palette().accent));
                    }
                });
            });
        });
    });
}

fn responsive_editor_widths(editor_width: f32) -> EditorPanelWidths {
    EditorPanelWidths {
        left_rail: 48.0,
        right_rail: 56.0,
        inspector_min: 256.0,
        inspector_max: 310.0,
        inspector_default: (editor_width * 0.24).clamp(256.0, 310.0),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EditorPanel { Rails, Header, CommandBar, Timeline }

fn editor_panel_order(workspace: theme::WorkspaceTheme) -> [EditorPanel; 4] {
    use EditorPanel::*;
    match workspace {
        theme::WorkspaceTheme::Exocore => [Header, CommandBar, Timeline, Rails],
        theme::WorkspaceTheme::Classic => [Rails, Header, Timeline, CommandBar],
    }
}

fn selection_header(ui: &mut egui::Ui, state: &mut EditorState) -> bool {
    use state::{GroupMode::*, LayerAlignment::*};
    use widgets::{Icon, header_button as action};
    let p = theme::palette();
    if state.is_multi() {
        let w = ui.available_width();
        let size = (w / 10.0 - 3.0).clamp(16.0, 34.0);
        ui.spacing_mut().item_spacing.x = 3.0;
        if action(ui, Icon::Close, "Exit Multi-Select", size).clicked() {
            state.multi_select_mode = false;
            state.ms_align_open = false;
            state.select_layer(None);
            return true;
        }
        if state.ms_align_open {
            if action(ui, Icon::Next(false), "Back", size).clicked() {
                state.ms_align_open = false;
            }
            for (alignment, tip) in [
                (Left, "Align Left"),
                (CenterH, "Align Center H"),
                (Right, "Align Right"),
                (Top, "Align Top"),
                (CenterV, "Align Center V"),
                (Bottom, "Align Bottom"),
                (DistributeH, "Distribute H"),
                (DistributeV, "Distribute V"),
            ] {
                if action(ui, Icon::Align(alignment), tip, size).clicked() {
                    state.align_selected(alignment);
                }
            }
        } else {
            let n = state.selected_ids.len();
            let label = if w < 295. {
                n.to_string()
            } else if w < 340.0 {
                format!("{n} selected")
            } else {
                format!("{n} layer{} selected", if n == 1 { "" } else { "s" })
            };
            ui.label(
                RichText::new(label)
                    .font(theme::font_bold(13.0))
                    .color(p.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action(ui, Icon::Next(true), "Alignment & Distribution", size).clicked() {
                    state.ms_align_open = true;
                }
                if action(ui, Icon::Delete, "Delete Selected", size).clicked() {
                    state.delete_selected_layers();
                }
                for (mode, tip) in [
                    (Exclude, "Group & Exclude"),
                    (Mask, "Group & Mask"),
                    (Normal, "Group"),
                ] {
                    if action(ui, Icon::GroupBox(mode), tip, size).clicked() {
                        state.create_group_from_selection(mode);
                    }
                }
                if n > 0 {
                    crate::rig::parent_button(ui, state, size);
                }
            });
        }
        return true;
    }
    if let Some(group) = state.selected().filter(|l| l.is_group) {
        let mut name = group.name.clone();
        if widgets::icon_button(ui, Icon::ArrowLeft, false, "Deselect").clicked() {
            state.select_layer(None);
            return true;
        }
        let rename = ui.add(
            egui::TextEdit::singleline(&mut name)
                .desired_width((ui.available_width() - 200.0).clamp(46.0, 200.0))
                .font(theme::font_semibold(13.0)),
        );
        state.update_selected_group_name(name, rename.gained_focus(), rename.lost_focus());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::Delete, false, "Delete Group").clicked() {
                state.delete_selected_layers();
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("✎ Edit Group").color(p.accent).strong())
                        .stroke(egui::Stroke::new(1.0, p.accent.gamma_multiply(0.45))),
                )
                .clicked()
            {
                state.enter_selected_group();
            }
            if widgets::icon_button(ui, Icon::Group, false, "Ungroup").clicked() {
                state.ungroup_selected();
            }
        });
        return true;
    }
    if !state.group_path.is_empty() {
        let mut depth = None;
        let width = (ui.available_width() - 124.0).max(70.0);
        egui::ScrollArea::horizontal()
            .id_salt("breadcrumbs")
            .max_width(width)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .small_button(format!("« {}", state.project.title))
                        .clicked()
                    {
                        depth = Some(0);
                    }
                    for (i, id) in state.group_path.iter().enumerate() {
                        ui.label("‹");
                        if ui
                            .small_button(state.layer_name(id).unwrap_or("Group"))
                            .clicked()
                        {
                            depth = Some(i + 1);
                        }
                    }
                });
            });
        if let Some(depth) = depth {
            state.set_group_path(state.group_path[..depth].to_vec());
            state.select_layer(None);
        }
        if ui.small_button("+ New Sub-Group").clicked() {
            state.create_empty_group();
        }
        return true;
    }
    false
}

fn update_inspector_selection(
    selected_layer: &Option<String>,
    previous_selection: &mut Option<String>,
    inspector_open: &mut bool,
    tab: &mut InspectorTab,
    multi_select_active: bool,
) {
    if multi_select_active {
        previous_selection.clone_from(selected_layer);
        *inspector_open = false;
        return;
    }

    if selected_layer == previous_selection {
        return;
    }

    previous_selection.clone_from(selected_layer);
    if selected_layer.is_some() {
        *inspector_open = true;
        if !matches!(
            *tab,
            InspectorTab::Drawing
                | InspectorTab::EditShape
                | InspectorTab::Camera
                | InspectorTab::Audio
                | InspectorTab::Add
                | InspectorTab::Transform
                | InspectorTab::Rig
                | InspectorTab::Portrait
                | InspectorTab::ImageStudio
                | InspectorTab::SkyReplacement
        ) {
            *tab = InspectorTab::LayerActions;
        }
    } else {
        *inspector_open = false;
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
enum LibrarySection {
    #[default]
    Projects,
    Templates,
    Elements,
    Trash,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(dead_code)]
enum ProjectSort {
    #[default]
    Date,
    Name,
    Fps,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HeaderAction {
    OpenProject,
    Settings,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ProjectCardAction {
    Open(String),
    Rename(String),
    Duplicate(String),
    Delete(String),
    Toggle(String),
}

pub(crate) struct MotionApp {
    startup: Option<startup::Loading>,
    #[cfg(any(target_os = "android", test))]
    session: session::Session,
    preferences: Option<preferences::Settings>,
    connections: connect::Panel,
    voice_panel: crate::elevenlabs::ui::Panel,
    remote: remote::Client,
    feed: home::Feed,
    library: library::Library,
    pub(crate) page: ProjectPage,
    pub(crate) editor: Option<EditorState>,
    pub(crate) project_name: String,
    composition: composition::Composition,
    create_dialog: bool,
    search_text: String,
    sidebar_override: Option<bool>,
    library_section: LibrarySection,
    project_sort: ProjectSort,
    settings_open: bool,
    themes_open: bool,
    preview_mode: crate::playback::Quality,
    preview_3d_mode: crate::playback::Quality,
    fly_controls: crate::spatial::FlyControls,
    low_quality_preview: bool,
    show_performance: bool,
    ram_limit_mib: Option<u32>,
    playback_meter: crate::playback::Meter,
    default_duration: String,
    audio_resampling: String,
    inspector_open: bool,
    inspector_selection: Option<String>,
    status: String,
    theme_mode: theme::ThemeMode,
    workspace_theme: theme::WorkspaceTheme,
    previous_frame: Instant,
    sound: crate::audio::Playback,
    videos: crate::media::Videos,
    available_storage: Option<u64>,
    output: output::Queue,
    exit: leave::Exit,
    session_sync_enabled: bool,
    projects: Vec<serde_json::Value>,
    projects_loaded: bool,
}

impl Default for MotionApp {
    fn default() -> Self {
        Self {
            startup: None,
            #[cfg(any(target_os = "android", test))]
            session: Default::default(),
            preferences: None,
            connections: Default::default(),
            voice_panel: Default::default(),
            remote: Default::default(),
            feed: Default::default(),
            library: Default::default(),
            page: ProjectPage::Home,
            editor: None,
            project_name: "Untitled Project".to_owned(),
            composition: Default::default(),
            create_dialog: false,
            search_text: String::new(),
            sidebar_override: None,
            library_section: LibrarySection::Projects,
            project_sort: ProjectSort::Date,
            settings_open: false,
            themes_open: false,
            preview_mode: Default::default(),
            preview_3d_mode: Default::default(),
            fly_controls: Default::default(),
            low_quality_preview: false,
            show_performance: false,
            ram_limit_mib: None,
            playback_meter: Default::default(),
            default_duration: "2s".to_owned(),
            audio_resampling: "ULTRA".to_owned(),
            inspector_open: false,
            inspector_selection: None,
            status: String::new(),
            theme_mode: theme::ThemeMode::System,
            workspace_theme: Default::default(),
            previous_frame: Instant::now(),
            sound: Default::default(),
            videos: Default::default(),
            available_storage: None,
            output: Default::default(),
            exit: Default::default(),
            session_sync_enabled: false,
            projects: Vec::new(),
            projects_loaded: false,
        }
    }
}

impl MotionApp {
    fn filtered_projects(&self) -> Vec<serde_json::Value> {
        let query = self.search_text.trim().to_ascii_lowercase();
        let trash =
            self.page == ProjectPage::Projects && self.library_section == LibrarySection::Trash;
        let elements =
            self.page == ProjectPage::Projects && self.library_section == LibrarySection::Elements;
        let source = if trash {
            &self.library.trash
        } else {
            &self.projects
        };
        let mut projects: Vec<_> = source
            .iter()
            .filter(|p| trash || (p["element"] == true) == elements)
            .filter(|project| {
                query.is_empty()
                    || project["title"]
                        .as_str()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&query)
                    || project["width"].to_string().contains(&query)
                    || project["height"].to_string().contains(&query)
            })
            .cloned()
            .collect();
        match self.project_sort {
            ProjectSort::Date => projects.sort_by(|left, right| {
                right["updated"]
                    .as_u64()
                    .cmp(&left["updated"].as_u64())
                    .then_with(|| {
                        left["title"]
                            .as_str()
                            .unwrap_or_default()
                            .cmp(right["title"].as_str().unwrap_or_default())
                    })
            }),
            ProjectSort::Name => projects.sort_by(|left, right| {
                left["title"]
                    .as_str()
                    .unwrap_or_default()
                    .cmp(right["title"].as_str().unwrap_or_default())
            }),
            ProjectSort::Fps => {
                projects.sort_by_key(|project| std::cmp::Reverse(project_fps(project)))
            }
        }
        projects
    }

    fn install_project(
        &mut self,
        ctx: &egui::Context,
        (project, document): (Project, String),
        project_path: Option<PathBuf>,
        status: impl Into<String>,
    ) {
        self.remote.document = document;
        self.remote.conflict = false;
        self.library.cancel();
        self.create_dialog = false;
        self.exit = leave::Exit::default();
        self.composition.installed(&project);
        self.project_name = project.title.clone();
        let mut editor = EditorState::new(project, project_path);
        editor.show_grid = !crate::mobile::stacked(ctx.content_rect().size());
        crate::pixel_effects::clear_sources(ctx);
        load_image_previews(
            ctx,
            &mut editor,
            self.low_quality_preview || self.playback_meter.constrained(),
        );
        self.editor = Some(editor);
        self.inspector_selection = None;
        self.page = ProjectPage::Editor;
        self.status = status.into();
        self.session_sync_enabled = true;
        self.projects_loaded = false;
    }

    fn refresh_projects(&mut self, _ctx: &egui::Context) {
        {
            match crate::server::ui_projects() {
                Ok(result) => {
                    self.apply_library(result);
                }
                Err(error) => {
                    self.projects_loaded = true;
                    self.status = format!("Could not list projects: {error}");
                }
            }
        }
    }

    fn open_library_project(&mut self, ctx: &egui::Context, id: &str) {
        match crate::server::snapshot(|| crate::server::open_project_from_library(id)) {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Opened project from library",
            ),
            Err(error) => self.status = format!("Could not open project: {error}"),
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let system_theme = ctx.input(|input| input.raw.system_theme);
        theme::apply_workspace(ctx, self.theme_mode, system_theme, self.workspace_theme);
    }

    fn open_shared_project(&mut self, ctx: &egui::Context) {
        match crate::server::snapshot(crate::server::active_project) {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                "Opened active shared project",
            ),
            Err(error) => self.status = format!("Could not open shared project: {error}"),
        }
    }

    fn open_project(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        crate::android::request(ctx, crate::android::Import::Project);
        #[cfg(not(target_os = "android"))]
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ExoMotion project ZIP", &["zip"])
            .pick_file()
        {
            self.import_zip(ctx, path);
        }
    }

    fn import_zip(&mut self, ctx: &egui::Context, path: PathBuf) {
        match crate::archive::read_upload(&path)
            .and_then(|p| crate::server::snapshot(|| crate::server::import_project(p)))
        {
            Ok(project) => self.install_project(
                ctx,
                project,
                Some(active_session_path()),
                format!("Opened and shared {}", path.display()),
            ),
            Err(error) => self.status = format!("Open failed: {error}"),
        }
    }

    fn save_to_session(&mut self, _ctx: &egui::Context) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if !self.project_name.trim().is_empty() {
            editor.project.title = self.project_name.trim().to_owned();
        }
        if let Err(error) = editor.sync_project() {
            self.status = format!("Could not prepare project for saving: {error}");
            return;
        }
        match self.remote.save(&editor.project) {
            Ok(()) => {
                editor.dirty = false;
                self.session_sync_enabled = true;
                self.status = "Saved shared project".to_owned();
            }
            Err(error) => self.status = format!("Session save failed: {error}"),
        }
    }

    fn home_ui(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.voice_panel.is_open() {
            self.voice_panel.workspace_draw(root_ui, None);
            return;
        }
        let palette = theme::palette();
        let settings_was_open = self.settings_open;
        let before_page = self.page;
        let root_width = ctx.input(|input| input.content_rect().width());
        let mobile_layout = is_home_mobile_layout(root_width);
        let create_shortcut = ctx.input(|input| {
            input.key_pressed(egui::Key::N) && input.modifiers == egui::Modifiers::NONE
        });
        if shortcuts::available(ctx)
            && !self.connections.open
            && !self.settings_open
            && !self.create_dialog
            && !self.library.has_prompt()
            && self.feed.lesson.is_none()
            && self.feed.info.is_none()
            && !self.feed.profile
        {
            if create_shortcut {
                self.create_dialog = true;
            } else if self.page != ProjectPage::Projects && shortcuts::open_mcp(ctx) {
                self.connections.open_panel();
            }
        }
        let mut header_action = None;
        if mobile_layout {
            egui::Panel::top("library_header_mobile")
                .default_size(56.)
                .size_range(56.0..=56.0)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(home::paper()))
                .show(root_ui, |ui| home::header(ui, self));
        } else if self.workspace_theme == theme::WorkspaceTheme::Exocore {
            egui::Panel::top("exo_library_navigation")
                .default_size(54.).size_range(54.0..=54.0).resizable(false)
                .frame(egui::Frame::NONE.fill(palette.panel).inner_margin(egui::Margin::symmetric(16, 0)))
                .show(root_ui, |ui| workbench::home_navigation(ui, self));
            egui::Panel::top("exo_library_search")
                .default_size(54.).size_range(54.0..=54.0).resizable(false)
                .frame(egui::Frame::NONE.fill(palette.panel_alt))
                .show(root_ui, |ui| { header_action = draw_header(ui, &self.remote, &mut self.connections, &mut self.search_text, &mut self.settings_open); });
        } else {
            let collapsed_target = sidebar_collapsed_for_width(root_width, self.sidebar_override);
            let mut sidebar_target = collapsed_target;
            let collapse_progress = ctx.animate_bool_with_time_and_easing(
                root_ui.make_persistent_id("library-sidebar-collapse"),
                collapsed_target,
                0.22,
                egui::emath::easing::cubic_out,
            );
            let sidebar_width = egui::lerp(
                SIDEBAR_EXPANDED_WIDTH..=SIDEBAR_COLLAPSED_WIDTH,
                collapse_progress,
            );
            egui::Panel::left("library_navigation")
                .default_size(sidebar_width)
                .size_range(sidebar_width..=sidebar_width)
                .resizable(false)
                .show(root_ui, |ui| {
                    draw_desktop_navigation(
                        ui,
                        &mut self.page,
                        &mut sidebar_target,
                        collapse_progress,
                        &mut self.settings_open,
                        &mut self.create_dialog,
                        self.projects.len(),
                    );
                });
            if sidebar_target != collapsed_target {
                self.sidebar_override = Some(sidebar_target);
            }
            egui::Panel::top("library_header")
                .default_size(64.0)
                .size_range(64.0..=64.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(palette.panel)
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(root_ui, |ui| {
                    header_action = draw_header(
                        ui,
                        &self.remote,
                        &mut self.connections,
                        &mut self.search_text,
                        &mut self.settings_open,
                    );
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root_ui, |ui| {
                let area = ui.available_rect_before_wrap();
                ui.painter().rect_filled(area, 0, home::paper());
                let mut content = area;
                if mobile_layout {
                    content.max.y = (area.bottom() - 72.).max(area.top());
                }
                let mut body = ui.new_child(egui::UiBuilder::new().max_rect(content));
                body.set_clip_rect(content);
                let page = self.page;
                egui::ScrollArea::vertical()
                    .id_salt(("home-page", page as u8))
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        if self.library.busy {
                            ui.disable();
                        }
                        draw_content(ui, ctx, self);
                        ui.add_space(34.);
                    });
                if mobile_layout {
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(area.left(), content.bottom()),
                        area.max,
                    );
                    let mut foot = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    home::navigation(&mut foot, self);
                }
            });
        if let Some(action) = header_action {
            match action {
                HeaderAction::OpenProject => self.open_project(ctx),
                HeaderAction::Settings => self.settings_open = true,
            }
        }
        if before_page != self.page && self.page != ProjectPage::Projects {
            self.library.cancel();
        }
        self.confirm_library(ctx);
        home::overlays(ctx, self);
        composition::create(ctx, self);
        let settings_just_opened = !settings_was_open && self.settings_open;
        let _ = draw_settings_drawer(ctx, self, settings_just_opened);
        if !self.settings_open {
            self.voice_panel.clear_secret();
        }
    }

    fn editor_ui(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context, dt: f32) {
        let rect=root_ui.max_rect().intersect(ctx.content_rect());
        crate::server::presence::clear_geometry(ctx);
        self.editor_ui_inner(root_ui,ctx,dt);
        if self.page==ProjectPage::Editor {
            if let Some(state)=&self.editor {
                crate::server::presence::paint(ctx,rect,&state.project.id,self.remote.reused_port.is_some());
                crate::server::pet::paint(ctx,rect,&state.project.id,self.remote.reused_port.is_some(),self.feed.reduced);
            }
        }
    }

    fn editor_ui_inner(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context, dt: f32) {
        let Some(state) = self.editor.as_mut() else {
            self.page = ProjectPage::Home;
            return;
        };
        crate::media::poll(ctx, state);
        inspector::image_studio_ui::poll(ctx, state);
        if state.tab != InspectorTab::Add || !state.inspector_open {
            inspector::insert_menu::clear(ctx, state);
        }
        let mut voice = std::mem::take(&mut state.voice_panel);
        voice.poll_editor(ctx, state);
        if voice.is_open() {
            state.playing = false;
            voice.workspace_draw(root_ui, Some(state));
            state.voice_panel = voice;
            return;
        }
        if state.tab != InspectorTab::Add
            || state.add_tab != state::AddSubTab::Audio
            || !state.inspector_open
        {
            voice.clear_secret();
        }
        state.voice_panel = voice;
        if crate::custom_effects::ui::studio_workspace(root_ui, state) {
            return;
        }
        crate::spatial::Preview3d::begin(
            ctx,
            &mut self.preview_3d_mode,
            self.playback_meter.constrained(),
        );
        if state.studio.is_some() {
            state.playing = false;
            crate::spatial::workspace(root_ui, state, &mut self.fly_controls);
            return;
        }
        if state.tab == InspectorTab::Add
            && state.add_tab == state::AddSubTab::Packs
            && state.inspector_open
        {
            state.playing = false;
            let mut back = ctx.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::BrowserBack)
            }) && !ctx.egui_wants_keyboard_input();
            let palette = theme::palette();
            root_ui
                .painter()
                .rect_filled(root_ui.max_rect(), 0., palette.outer);
            let chosen = egui::Frame::new()
                .inner_margin(14)
                .show(root_ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        back |= ui
                            .add(
                                egui::Button::new("‹ Editor")
                                    .min_size(Vec2::new(68., 38.))
                                    .corner_radius(9),
                            )
                            .clicked();
                        ui.label(
                            RichText::new("Template resources")
                                .font(theme::font_bold(19.))
                                .color(palette.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("2D")
                                    .font(theme::font_mono_semibold(11.))
                                    .color(palette.accent),
                            );
                        });
                    });
                    ui.add_space(7.);
                    ui.separator();
                    ui.add_space(8.);
                    if back {
                        return false;
                    }
                    state.media_browser.template_packs(ui, None)
                })
                .inner;
            if back {
                state.add_tab = state::AddSubTab::Shape;
                return;
            }
            if chosen {
                state.add_tab = state::AddSubTab::Shape;
            }
            return;
        }
        // Selecting dozens of 2D poses needs the whole phone viewport,
        // not the normal canvas/timeline/properties stack. Keep the same
        // native editor state, and return to Image Studio when the picker
        // closes. Desktop retains its editable inspector layout.
        if crate::mobile::stacked(ctx.content_rect().size())
            && inspector::sprite_animation_ui::workspace_active(ctx,state)
        {
            state.playing=false;
            state.preview_images.poll(ctx,&state.layers,&mut state.image_previews,
                &mut state.preview_frames,state.dirty);
            if inspector::sprite_animation_ui::mobile_workspace(root_ui,state){return;}
        }
        crate::fonts::poll(ctx, state);
        crate::inspector::effect_browser::Trial::show(ctx, state);
        let editor_width = root_ui.available_width();
        let mobile_layout = crate::mobile::stacked(ctx.content_rect().size());
        // NativeActivity delivers the navigation button and system Back
        // gestures through winit as BrowserBack. Only act once per press.
        if (mobile_layout || cfg!(target_os = "android"))
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::BrowserBack,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            })
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && !egui::Popup::is_any_open(ctx)
        {
            ctx.memory_mut(|m| m.stop_text_input());
            self.exit.to_library |= crate::mobile::navigate_back(state);
            ctx.request_repaint();
        }
        let editor_rect = ctx.content_rect();
        let editor_widths = responsive_editor_widths(editor_width);
        let compact_layout = editor_widths.left_rail < 48.0;
        let inspector_panel_id = if compact_layout {
            "inspector_panel_compact"
        } else {
            "inspector_panel_wide"
        };
        if !state.editing_keys()
            || state.selected_layer != self.inspector_selection
            || state.is_multi()
        {
            state.key_selection = None;
        }
        update_inspector_selection(
            &state.selected_layer,
            &mut self.inspector_selection,
            &mut state.inspector_open,
            &mut state.tab,
            state.multi_select_mode || state.selected_ids.len() > 1,
        );
        self.inspector_open = state.inspector_open;
        if !self.output.busy() && !self.output.reviewing() {
            shortcuts::editor(ctx, state, &mut self.connections, &mut self.composition);
        }
        self.composition.tick(state, dt);
        state
            .preview_frames
            .set_limit(self.playback_meter.frame_cache_bytes());
        if state.dirty {
            state.preview_frames.invalidate();
        }
        use crate::playback::Quality;
        if let Some(mode) =
            ctx.data_mut(|d| d.remove_temp::<Quality>(egui::Id::unique("requested-mode")))
        {
            self.preview_mode = mode;
            self.low_quality_preview = mode == Quality::Quarter;
        }
        self.videos.low_quality = self.low_quality_preview || self.playback_meter.constrained();
        self.playback_meter.begin(
            ctx,
            dt,
            state.playing,
            self.preview_mode,
            [state.project.width, state.project.height],
            self.show_performance,
        );
        state.preview_images.poll(
            ctx,
            &state.layers,
            &mut state.image_previews,
            &mut state.preview_frames,
            state.dirty,
        );
        let status_message = if self.sound.loading() {
            "Preparing audio…".to_owned()
        } else if self.status.is_empty() {
            state.status.clone().unwrap_or_default()
        } else {
            self.status.clone()
        };
        if state.playing {
            let next = self.sound.advance(state, dt);
            state.advance_playback(next);
            if state.playing {
                state.timeline_offset_sec = self.sound.subframe();
            }
        }
        if state.dirty && !self.project_name.trim().is_empty() {
            state.project.title = self.project_name.trim().to_owned();
        }

        // Exocore puts the full-width project bar and timeline around the
        // central workbench. Classic retains the previous slim side rails.
        for phase in editor_panel_order(self.workspace_theme) {
            match phase {
                EditorPanel::Rails => {
                    if !mobile_layout && self.workspace_theme == theme::WorkspaceTheme::Exocore {
                        if state.inspector_open {
                            egui::Panel::left("exocore_properties")
                                .default_size((editor_width * 0.29).clamp(260., 360.))
                                .size_range(240.0..=390.0)
                                .resizable(true)
                                .frame(egui::Frame::NONE.fill(theme::palette().panel))
                                .show(root_ui, |ui| inspector::draw(ui, state));
                        }
                        continue;
                    }
                    if !mobile_layout {
                        egui::Panel::left("left_tool_rail")
                            .default_size(editor_widths.left_rail)
                            .size_range(editor_widths.left_rail..=editor_widths.left_rail)
                            .resizable(false)
                            .frame(
                                egui::Frame::NONE
                                    .fill(theme::palette().panel)
                                    .inner_margin(egui::Margin {
                                        left: if compact_layout { 4 } else { 7 },
                                        right: if compact_layout { 4 } else { 7 },
                                        top: 10,
                                        bottom: 12,
                                    }),
                            )
                            .show(root_ui, |ui| {
                                let short = ui.available_height() < 600.;
                                let mut tools = |ui: &mut egui::Ui| {
                                    ui.spacing_mut().item_spacing.y = 7.0;
                                    if widgets::icon_button(ui, widgets::Icon::Back, false, "Back to Projects")
                                        .clicked()
                                    {
                                        self.exit.to_library = true;
                                    }
                                    ui.add_space(11.0);
                                    if widgets::icon_button(ui, widgets::Icon::Mask, false, "Open Drawing Mode")
                                        .clicked()
                                    {
                                        inspector::open_drawing(state);
                                    }
                                    if widgets::icon_button(
                                        ui,
                                        widgets::Icon::Grid,
                                        state.show_grid,
                                        "Toggle Grid Overlay",
                                    )
                                    .clicked()
                                    {
                                        state.show_grid = !state.show_grid;
                                    }
                                    let menu =
                                        widgets::icon_button(ui, widgets::Icon::Layers, false, "Layer Menu");
                                    timeline::layer_menu(&menu, state);
                                    if widgets::icon_button(
                                        ui,
                                        crate::preview::camera_icon(state.camera_view && !state.null_preview),
                                        state.camera_view && !state.null_preview,
                                        "Active Camera View",
                                    )
                                    .clicked()
                                    {
                                        state.camera_view = state.null_preview || !state.camera_view;
                                        state.exit_null_preview();
                                    }
                                    let (null, _) =
                                        ui.allocate_exact_size(Vec2::new(34., 30.), egui::Sense::hover());
                                    let (quality, _) =
                                        ui.allocate_exact_size(Vec2::new(34., 30.), egui::Sense::hover());
                                    crate::preview::view_modes(ui, state, null, quality);
                                    let (zoom_in, zoom_out) = widgets::zoom_pill(ui, state.zoom_pct);
                                    if zoom_in && !state.canvas_locked {
                                        state.zoom_pct = state.zoom_pct.saturating_add(10).min(800);
                                    }
                                    if zoom_out && !state.canvas_locked {
                                        state.zoom_pct = state.zoom_pct.saturating_sub(10).max(40);
                                        if state.zoom_pct <= 100 {
                                            state.canvas_pan = [0., 0.];
                                        }
                                    }
                                    ui.add_space(11.0);
                                    let can_undo = !state.undo_stack.is_empty();
                                    if ui
                                        .add_enabled_ui(can_undo, |ui| {
                                            widgets::icon_button(
                                                ui,
                                                widgets::Icon::Undo,
                                                false,
                                                if can_undo { "Undo" } else { "Nothing to undo" },
                                            )
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        state.undo();
                                    }
                                    let can_redo = !state.redo_stack.is_empty();
                                    if ui
                                        .add_enabled_ui(can_redo, |ui| {
                                            widgets::icon_button(
                                                ui,
                                                widgets::Icon::Redo,
                                                false,
                                                if can_redo { "Redo" } else { "Nothing to redo" },
                                            )
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        state.redo();
                                    }
                                    if widgets::icon_button(
                                        ui,
                                        widgets::Icon::Keyframe,
                                        false,
                                        "Toggle keyframe (K)",
                                    )
                                    .clicked()
                                    {
                                        inspector::keyframe(state);
                                    }
                                    if widgets::icon_button(
                                        ui,
                                        widgets::Icon::Curve,
                                        state.transform_curve_open,
                                        "Curve editor",
                                    )
                                    .clicked()
                                    {
                                        inspector::open_curve(state);
                                    }
                                    if short {
                                        ui.add_space(4.);
                                    }
                                    let layout = if short {
                                        egui::Layout::top_down(egui::Align::Center)
                                    } else {
                                        egui::Layout::bottom_up(egui::Align::Center)
                                    };
                                    ui.with_layout(layout, |ui| {
                                        if widgets::icon_button(
                                            ui,
                                            if state.playing {
                                                widgets::Icon::Pause
                                            } else {
                                                widgets::Icon::PlayOutline
                                            },
                                            state.playing,
                                            "Play / Pause (Space)  •  Shortcuts (F1)",
                                        )
                                        .clicked()
                                        {
                                            state.toggle_playback();
                                        }
                                    });
                                };
                                if short {
                                    egui::ScrollArea::vertical()
                                        .scroll_bar_visibility(
                                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                        )
                                        .show(ui, tools);
                                } else {
                                    tools(ui);
                                }
                                let rail_rect = ui.clip_rect();
                                ui.painter().line_segment(
                                    [
                                        egui::Pos2::new(rail_rect.right() - 1.0, rail_rect.top()),
                                        egui::Pos2::new(rail_rect.right() - 1.0, rail_rect.bottom()),
                                    ],
                                    egui::Stroke::new(1.0, theme::palette().border),
                                );
                            });

                        egui::Panel::right("right_tab_rail")
                            .default_size(editor_widths.right_rail)
                            .size_range(editor_widths.right_rail..=editor_widths.right_rail)
                            .frame(egui::Frame::NONE.fill(theme::palette().panel_alt))
                            .resizable(false)
                            .show(root_ui, |ui| {
                                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                                    ui.add_space(10.0);
                                    ui.spacing_mut().item_spacing.y =
                                        if ui.available_height() < 360. { 1. } else { 7. };
                                    if widgets::icon_button(
                                        ui,
                                        widgets::Icon::Next(state.inspector_open),
                                        false,
                                        "Toggle inspector",
                                    )
                                    .clicked()
                                    {
                                        state.inspector_open = !state.inspector_open;
                                        self.inspector_open = state.inspector_open;
                                    }
                                    use state::LayerKind;
                                    use widgets::Icon;
                                    if state.tab == InspectorTab::Add && state.inspector_open {
                                        use state::AddSubTab;
                                        egui::ScrollArea::vertical()
                                            .id_salt("desktop-insert-tool-rail")
                                            .show(ui, |ui| {
                                                for (tab, icon, label) in [
                                                    (AddSubTab::Shape, Icon::EditShape, "Shape"),
                                                    (AddSubTab::Media, Icon::Media, "Media"),
                                                    (AddSubTab::Audio, Icon::Music, "Audio"),
                                                    (AddSubTab::Object, Icon::Null, "Object"),
                                                    (AddSubTab::Scene, Icon::Polygon, "3D"),
                                                    (AddSubTab::Template, Icon::Template, "Text FX"),
                                                    (AddSubTab::Packs, Icon::Layers, "Packs"),
                                                ] {
                                                    if widgets::tab_button(
                                                        ui,
                                                        icon,
                                                        label,
                                                        state.add_tab == tab
                                                            && inspector::insert_menu::active(ui.ctx(), state)
                                                                .is_none(),
                                                    )
                                                    .clicked()
                                                    {
                                                        inspector::insert_menu::select_tab(
                                                            ui.ctx(),
                                                            state,
                                                            tab,
                                                        );
                                                    }
                                                }
                                                ui.separator();
                                                ui.spacing_mut().item_spacing.y = 3.;
                                                for group in inspector::insert_menu::Group::ALL {
                                                    inspector::insert_menu::rail_header(ui, state, group, 43.);
                                                }
                                            });
                                        return;
                                    }
                                    let kind = state.selected().map(|l| l.kind);
                                    let visual =
                                        !matches!(kind, None | Some(LayerKind::Null | LayerKind::Camera));
                                    let short = ui.available_height() < 475.;
                                    let mut tabs = |ui: &mut egui::Ui| {
                                        for (tab, icon, label, show) in [
                                            (InspectorTab::Info, Icon::More, "Info", kind.is_some()),
                                            (
                                                InspectorTab::BorderShadow,
                                                Icon::BorderShadow,
                                                "Border",
                                                visual,
                                            ),
                                            (InspectorTab::ColorFill, Icon::ColorFill, "Fill", visual),
                                            (InspectorTab::Blending, Icon::Blend, "Blend", visual),
                                            (
                                                InspectorTab::Effects,
                                                Icon::Effects,
                                                "Effects",
                                                kind.is_some(),
                                            ),
                                            (
                                                InspectorTab::Camera,
                                                Icon::Camera,
                                                "Camera",
                                                kind == Some(LayerKind::Camera),
                                            ),
                                            (
                                                InspectorTab::EditShape,
                                                Icon::EditShape,
                                                "Edit",
                                                matches!(kind, Some(LayerKind::Shape | LayerKind::Text)),
                                            ),
                                            (
                                                InspectorTab::Transform,
                                                Icon::Transform,
                                                "Move",
                                                kind.is_some(),
                                            ),
                                            (InspectorTab::LayerActions, Icon::Layers, "Layer", true),
                                        ] {
                                            if !show || state.is_multi() {
                                                continue;
                                            }
                                            let active = state.inspector_open && state.tab == tab;
                                            let response = if short {
                                                widgets::icon_button(ui, icon, active, label)
                                            } else {
                                                widgets::tab_button(ui, icon, label, active)
                                            };
                                            if response.clicked() {
                                                state.tab = tab;
                                                state.transform_curve_open = false;
                                                state.inspector_open = true;
                                                self.inspector_open = true;
                                            }
                                        }
                                    };
                                    if theme::is_exocore() {
                                        egui::ScrollArea::vertical()
                                            .id_salt("exocore-inspector-tabs")
                                            .show(ui, tabs);
                                    } else {
                                        tabs(ui);
                                    }
                                    if ui.available_height() < 52. {
                                        return;
                                    }
                                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                                        ui.add_space(10.);
                                        let (rect, _) =
                                            ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                                        widgets::paint_icon(
                                            ui.painter(),
                                            widgets::Icon::Brand,
                                            rect.shrink(8.0),
                                            theme::palette().text_dim,
                                        );
                                    });
                                });
                            });
                    }

                    if self.inspector_open && state.inspector_open && !mobile_layout {
                        egui::Panel::right(inspector_panel_id)
                            .default_size(editor_widths.inspector_default)
                            .size_range(editor_widths.inspector_min..=editor_widths.inspector_max)
                            .resizable(true)
                            .frame(egui::Frame::NONE)
                            .show(root_ui, |ui| inspector::draw(ui, state));
                    }

                }
                EditorPanel::Header => {
                    egui::Panel::top("editor_header")
                        .default_size(42.0)
                        .size_range(42.0..=42.0)
                        .frame(
                            egui::Frame::NONE
                                .fill(if state.is_multi() {
                                    theme::palette().mint
                                } else if mobile_layout
                                    && state.inspector_open
                                    && !matches!(state.tab, InspectorTab::LayerActions | InspectorTab::Add)
                                {
                                    theme::palette().surface
                                } else {
                                    theme::palette().panel
                                })
                                .inner_margin(egui::Margin::symmetric(
                                    if mobile_layout {
                                        5
                                    } else if state.is_multi() {
                                        8
                                    } else {
                                        14
                                    },
                                    0,
                                )),
                        )
                        .show(root_ui, |ui| {
                            let palette = theme::palette();
                            ui.horizontal_centered(|ui| {
                                // On the smallest phones let the live MCP badge double as
                                // the connection control so the action still fits.
                                let badge_button = mobile_layout && editor_width < 310. && self.remote.active();
                                if mobile_layout {
                                    ui.spacing_mut().item_spacing.x = 2.;
                                    if crate::text_tool::editing(state) {
                                        crate::text_tool::header(ui, state);
                                        return;
                                    }
                                    state.text_ui = Default::default();
                                    if state.is_multi() {
                                        selection_header(ui, state);
                                        return;
                                    }
                                    if widgets::icon_button(ui, widgets::Icon::ArrowLeft, false, "Back")
                                        .clicked()
                                    {
                                        self.exit.to_library |= crate::mobile::navigate_back(state);
                                    }
                                    let focused = state.inspector_open;
                                    let selected = state.selected_layer.is_some();
                                    let tool = focused
                                        && !matches!(state.tab, InspectorTab::LayerActions | InspectorTab::Add);
                                    let title = if tool {
                                        inspector::panel_title(state)
                                    } else if let Some(layer) = state.selected() {
                                        layer.name.as_str()
                                    } else if let Some(id) = state.group_path.last() {
                                        state.layer_name(id).unwrap_or("Group")
                                    } else {
                                        &self.project_name
                                    };
                                    let browser = focused && state.tab == InspectorTab::Browser;
                                    if browser && state.effect_browser_category.is_some() {
                                        ui.painter().text(
                                            ui.max_rect().center(),
                                            egui::Align2::CENTER_CENTER,
                                            title,
                                            theme::font_regular(16.),
                                            palette.text,
                                        );
                                        return;
                                    }
                                    let media = state
                                        .selected()
                                        .is_some_and(|layer| layer.kind == state::LayerKind::Media);
                                    let show_delete = media || editor_width >= 300.;
                                    let vector = crate::vector::editing(state);
                                    let reserve = if vector {
                                        82.
                                    } else if tool && state.tab != InspectorTab::Transform {
                                        0.
                                    } else if focused && media && state.tab != InspectorTab::Add {
                                        112.
                                    } else if focused
                                        && selected
                                        && state.tab != InspectorTab::Add
                                        && !show_delete
                                    {
                                        40.
                                    } else {
                                        76.
                                    };
                                    let main_controls = !vector
                                        && !browser
                                        && (!tool || state.tab == InspectorTab::Transform)
                                        && (!focused || !selected || state.tab == InspectorTab::Add);
                                    let width = (ui.available_width()
                                        - reserve
                                        - if main_controls && !badge_button {
                                            52.
                                        } else {
                                            0.
                                        })
                                    .max(24.);
                                    if badge_button && main_controls {
                                        let slot = ui.available_rect_before_wrap();
                                        let badge = egui::Rect::from_min_size(
                                            egui::pos2(slot.left(), slot.center().y + 2.),
                                            Vec2::new(width.min(132.), 18.),
                                        );
                                        if ui
                                            .interact(
                                                badge,
                                                ui.scope_id().with("live-mcp"),
                                                egui::Sense::click(),
                                            )
                                            .clicked()
                                        {
                                            self.connections.open_panel();
                                        }
                                    }
                                    if !tool && !selected && state.group_path.is_empty() {
                                        composition::title(
                                            ui,
                                            width,
                                            &mut self.project_name,
                                            state,
                                            Some(&self.remote),
                                        );
                                    } else {
                                        let label = egui::Label::new(
                                            RichText::new(title)
                                                .font(theme::font_medium(14.))
                                                .color(palette.text),
                                        )
                                        .truncate();
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(width, 36.),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                if self.remote.active() {
                                                    let r = ui.max_rect();
                                                    let mut line = r;
                                                    line.max.y = r.center().y + 2.;
                                                    ui.scope_builder(
                                                        egui::UiBuilder::new().max_rect(line).layout(
                                                            egui::Layout::left_to_right(egui::Align::Center),
                                                        ),
                                                        |ui| ui.add(label),
                                                    );
                                                    let status = egui::Rect::from_min_size(
                                                        line.left_bottom(),
                                                        Vec2::new(r.width().min(132.), 16.),
                                                    );
                                                    self.remote.badge(ui, status, true);
                                                } else {
                                                    ui.add(label);
                                                }
                                            },
                                        );
                                    }
                                    if vector {
                                        let r = egui::Rect::from_center_size(
                                            ui.max_rect().right_center() - Vec2::X * 40.,
                                            Vec2::new(78., 32.),
                                        );
                                        crate::vector::header(ui, state, r);
                                        return;
                                    }
                                    if browser || (tool && state.tab != InspectorTab::Transform) {
                                        return;
                                    }
                                    if focused && selected && state.tab != InspectorTab::Add {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if media {
                                                    crate::media_actions::menu(ui, state);
                                                }
                                                crate::rig::parent_button(ui, state, 34.);
                                                if show_delete
                                                    && widgets::icon_button(
                                                        ui,
                                                        widgets::Icon::Delete,
                                                        false,
                                                        "Delete layer",
                                                    )
                                                    .clicked()
                                                {
                                                    state.delete_selected_layers();
                                                }
                                            },
                                        );
                                        return;
                                    }
                                } else {
                                    if selection_header(ui, state) {
                                        return;
                                    }
                                    let media = state
                                        .selected()
                                        .is_some_and(|layer| layer.kind == state::LayerKind::Media);
                                    let reserve = if media { 262. } else { 237. };
                                    let width = (ui.available_width() - reserve).clamp(45., 245.);
                                    composition::title(ui, width, &mut self.project_name, state, None);
                                    let label = state
                                        .selected()
                                        .map_or("No layer selected", |l| l.name.as_str());
                                    let text_width = ui
                                        .painter()
                                        .layout_no_wrap(
                                            label.to_owned(),
                                            theme::font_semibold(10.5),
                                            palette.accent,
                                        )
                                        .size()
                                        .x;
                                    let width = (ui.available_width()
                                        - if media {
                                            228.
                                        } else if state.selected_layer.is_some() {
                                            184.
                                        } else {
                                            150.
                                        })
                                    .min(text_width + 18.)
                                    .clamp(30.0, 175.0);
                                    if ui
                                        .add_sized(
                                            [width, 20.0],
                                            egui::Button::new(
                                                RichText::new(label)
                                                    .font(theme::font_semibold(10.5))
                                                    .color(palette.accent),
                                            )
                                            .truncate()
                                            .fill(palette.accent.gamma_multiply(0.10))
                                            .stroke(egui::Stroke::new(1., palette.accent.gamma_multiply(0.3)))
                                            .corner_radius(12.0),
                                        )
                                        .on_hover_text("Layer Info")
                                        .clicked()
                                    {
                                        state.tab = InspectorTab::Info;
                                        state.inspector_open = true;
                                    }
                                    if media {
                                        crate::media_actions::menu(ui, state);
                                    }
                                    if state.selected_layer.is_some() && ui.available_width() >= 114. {
                                        crate::rig::parent_button(ui, state, 34.);
                                    }
                                    if self.remote.active() {
                                        let mut area = ui.available_rect_before_wrap();
                                        area.max.x -= 140.;
                                        self.remote.badge(ui, area, area.width() < 187.);
                                    }
                                }
                                ui.scope(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        self.composition.buttons(ui, state);
                                        if badge_button {
                                            if self.connections.open {
                                                state.playing = false;
                                            }
                                            return;
                                        }
                                        let (_, rect) = ui.allocate_space(egui::vec2(44., 32.));
                                        if self.connections.trigger(ui, rect) {
                                            state.playing = false;
                                        }
                                    });
                                });
                            });
                            let clip_rect = ui.clip_rect();
                            let bottom = ui.max_rect().bottom();
                            ui.painter().line_segment(
                                [
                                    egui::Pos2::new(clip_rect.left(), bottom),
                                    egui::Pos2::new(clip_rect.right(), bottom),
                                ],
                                egui::Stroke::new(1.0, palette.border),
                            );
                        });

                }
                EditorPanel::CommandBar => {
                    if !mobile_layout && self.workspace_theme == theme::WorkspaceTheme::Exocore {
                        egui::Panel::top("exocore_commands")
                            .default_size(45.).size_range(45.0..=45.0).resizable(false)
                            .frame(egui::Frame::NONE.fill(theme::palette().panel_alt).inner_margin(egui::Margin::symmetric(9,0)))
                            .show(root_ui, |ui| workbench::command_bar(ui, state, &mut self.exit.to_library, &mut self.inspector_open));
                    }
                }
                EditorPanel::Timeline => {
                    if !mobile_layout {
                        let min_height = if editor_rect.height() < 480. && root_ui.available_width() >= 368. {
                            148.
                        } else {
                            190.
                        };
                        let tablet = editor_rect.width() <= 1100. && editor_rect.height() >= 610.;
                        let initial_height = if tablet {
                            (editor_rect.height() * 0.44).min(360.)
                        } else {
                            (editor_rect.height() * 0.34).min(268.)
                        };
                        egui::Panel::bottom("timeline_panel")
                            .default_size(initial_height.max(min_height))
                            .frame(egui::Frame::NONE)
                            .size_range(min_height..=(editor_rect.height() * 0.55).max(min_height))
                            .resizable(true)
                            .show(root_ui, |ui| timeline::draw(ui, state));
                    }
                }
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root_ui, |ui| {
                if mobile_layout {
                    if self.workspace_theme == theme::WorkspaceTheme::Exocore {
                        crate::mobile::exocore_workspace(ui, state, &mut self.videos)
                    } else {
                        crate::mobile::workspace(ui, state, &mut self.videos)
                    }
                } else {
                    viewport::draw_playback(ui, state, &mut self.videos)
                }
            });
        if state.playing {
            ctx.request_repaint();
        }
        if let Some(action) =
            self.composition
                .overlays(ctx, state, &status_message, self.available_storage)
        {
            match action {
                composition::Action::Save | composition::Action::Session => {
                    self.save_to_session(ctx)
                }
                composition::Action::Export(format, width, height) => {
                    self.export_composition(ctx, format, width, height)
                }
            }
        }
    }
}

#[cfg(any(test, target_os = "android"))]
fn apply_safe_area(raw: &mut egui::RawInput, pixels: [i32; 4], zoom: f32) {
    let scale = raw.viewport().native_pixels_per_point.unwrap_or(1.) * zoom;
    let [left, top, right, bottom] = pixels.map(|v| v.max(0) as f32 / scale.max(0.1));
    let mut safe = egui::SafeAreaInsets::default();
    safe.0.left = left;
    safe.0.top = top;
    safe.0.right = right;
    safe.0.bottom = bottom;
    raw.safe_area_insets = Some(safe);
}

// egui panels use the root viewport, while popups use content_rect. Give
// both the same origin without changing Android pointer coordinates.
#[cfg(any(test, target_os = "android"))]
fn android_content(root: &mut egui::Ui) -> egui::Ui {
    let safe = root.ctx().content_rect().intersect(root.max_rect());
    root.painter()
        .rect_filled(root.max_rect(), 0, Color32::from_rgb(18, 21, 32));
    let mut child = root.new_child(egui::UiBuilder::new().max_rect(safe));
    child.set_clip_rect(safe);
    child
}

impl eframe::App for MotionApp {
    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Let egui's topmost modal or popup consume the gesture first.
        if self.page != ProjectPage::Editor
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ctx)
        {
            for event in &mut raw.events {
                if let egui::Event::Key { key, .. } = event {
                    if *key == egui::Key::BrowserBack {
                        *key = egui::Key::Escape;
                    }
                }
            }
        }
        if let Ok(area) = crate::android::SAFE_AREA.lock() {
            apply_safe_area(raw, *area, ctx.zoom_factor());
        }
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        #[cfg(target_os = "android")]
        let root_ui = &mut android_content(root_ui);
        if let Some(mut startup) = self.startup.take() {
            if !startup.advance(self, root_ui) {
                self.startup = Some(startup);
            }
            return;
        }
        let now = Instant::now();
        #[cfg(target_os = "android")]
        if let Some((kind, result)) = crate::android::poll() {
            match (kind, result) {
                (_, Err(error)) => self.status = error,
                (crate::android::Import::Project, Ok(Some(file))) => {
                    self.import_zip(&ctx, file.path.clone())
                }
                (crate::android::Import::Fill(id), Ok(Some(file))) => {
                    if let Some(editor) = self
                        .editor
                        .as_mut()
                        .filter(|e| e.selected_layer.as_ref() == Some(&id))
                    {
                        inspector::import_fill_path(&ctx, editor, &file.path);
                    }
                }
                (_, Ok(None)) => {}
            }
        }
        if self.playback_meter.sample(&ctx, self.ram_limit_mib) {
            self.sound.trim_inactive();
        }
        let dt = now.duration_since(self.previous_frame).as_secs_f32();
        self.previous_frame = now;
        #[cfg(target_os = "android")]
        let pause = session::pending_pause();
        let flush = self.exit.to_library || ctx.input(|i| i.viewport().close_requested());
        #[cfg(target_os = "android")]
        let flush = flush || pause.is_some();
        if self.remote.saving() {
            if let Err(error) = self.remote.finish_save(flush) {
                if let Some(s) = &mut self.editor {
                    s.dirty = true;
                    s.status = Some(format!("Could not save changes. {error}"));
                }
                self.exit.error = Some(error);
            }
            if self.remote.saving() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
        if self.output.reviewing() {
            // The review covers the viewport. Don't keep rendering the editor
            // and its effects behind each decoded frame.
            self.sound.update(None);
            self.poll_output(&ctx);
            self.navigate_after_save(&ctx);
            return;
        }
        self.poll_view(&ctx);
        if self.page != ProjectPage::Editor && !self.projects_loaded {
            self.refresh_projects(&ctx);
        }
        self.apply_theme(&ctx);
        self.remote.tick(&ctx, self.feed.reduced);
        if self.page == ProjectPage::Editor && self.editor.is_some() {
            self.editor_ui(root_ui, &ctx, dt);
            if let Some(s) = self
                .editor
                .as_mut()
                .filter(|_| self.page == ProjectPage::Editor)
            {
                crate::media::overlay(&ctx, s);
            }
        } else {
            self.videos.clear();
            if let Some(s) = self.editor.as_mut() {
                s.preview_frames.invalidate();
            }
            crate::pixel_effects::clear_sources(&ctx);
            self.home_ui(root_ui, &ctx);
        }
        #[cfg(not(target_os = "android"))]
        crate::server::pet::desktop_overlay(&ctx,self.remote.reused_port.is_some(),self.feed.reduced);
        self.persist_preferences();
        // Inspector and canvas gestures can change the project after stage paint.
        if let Some(s) = self.editor.as_mut().filter(|s| s.dirty) {
            s.preview_frames.invalidate();
        }
        self.sound.update(
            self.editor
                .as_mut()
                .filter(|_| self.page == ProjectPage::Editor),
        );
        if let Some(state) = self.editor.as_mut().filter(|s| {
            self.session_sync_enabled
                && !self.remote.conflict
                && !self.remote.saving()
                && s.dirty
                && s.timeline_drag_start.is_none()
                && !ctx.input(|i| i.pointer.any_down())
        }) {
            match state.sync_project().and_then(|()| {
                if flush {
                    self.remote.save(&state.project)
                } else {
                    self.remote.begin_save(&ctx, state.project.clone())
                }
            }) {
                Ok(()) => {
                    state.dirty = false;
                    self.exit.error = None;
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
                Err(error) => {
                    state.status = Some(format!("Could not sync shared session: {error}"));
                    self.exit.error = state.status.clone();
                }
            }
        }
        self.poll_output(&ctx);
        self.navigate_after_save(&ctx);
        #[cfg(target_os = "android")]
        {
            self.checkpoint(pause.is_some());
            drop(pause);
        }
        self.connections.show(
            &ctx,
            self.page != ProjectPage::Editor && !self.create_dialog,
        );
        self.conflict_dialog(&ctx);
    }
}

fn load_image_previews(ctx: &egui::Context, editor: &mut EditorState, low_quality: bool) {
    let size = [editor.project.width, editor.project.height];
    let limit = if low_quality {
        crate::playback::Quality::Quarter
            .dimensions(size, 0)
            .into_iter()
            .max()
            .unwrap()
            .min(1024)
    } else {
        2048
    };
    load_project_images(ctx, editor, limit);
    inspector::load_fills(ctx, editor, limit);
}

pub(crate) fn load_project_images(ctx: &egui::Context, editor: &mut EditorState, limit: u32) {
    // On actual devices respect the reported GPU capability; the headless
    // raster exporter declares its independent CPU texture limit.
    let limit = limit.min(ctx.input(|i| i.max_texture_side as u32)).max(1);
    if let Err(e) = crate::fonts::install(ctx, &editor.project) {
        editor.status = Some(e);
    }
    let mut layers = Vec::new();
    state::collect_layers(&editor.layers, &mut layers);
    for layer in layers {
        if editor.image_previews.contains_key(&layer.id) {
            continue;
        }
        let Some(source) = layer.source.as_deref() else {
            continue;
        };
        let loaded = if source.starts_with("data:image/") {
            let Some((header, payload)) = source.split_once(',') else {
                editor.status = Some(format!(
                    "Cannot preview {}. Malformed data URL.",
                    layer.name
                ));
                continue;
            };
            if !header.ends_with(";base64") {
                editor.status = Some(format!(
                    "Cannot preview {}. Unsupported data URL.",
                    layer.name
                ));
                continue;
            }

            crate::media::raw(payload).and_then(|bytes| crate::media::decode_image(&bytes))
        } else {
            let path = PathBuf::from(source);
            if !is_image(&path) {
                continue;
            }
            use std::io::Read;
            std::fs::File::open(&path)
                .and_then(|file| {
                    let mut bytes = Vec::new();
                    file.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                    Ok(bytes)
                })
                .map_err(|error| error.to_string())
                .and_then(|bytes| crate::media::decode_image(&bytes))
        };
        match loaded {
            Ok(image) => {
                let dimensions = [image.width(), image.height()];
                let rgba = if dimensions[0].max(dimensions[1]) > limit {
                    image.thumbnail(limit, limit).into_rgba8()
                } else {
                    image.into_rgba8()
                };
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                let pixels = std::sync::Arc::new(color_image);
                let texture = ctx.load_texture(
                    layer.name.clone(),
                    egui::ImageData::Color(pixels.clone()),
                    egui::TextureOptions::LINEAR,
                );
                if layer.effects.iter().any(|e| {
                    exomotion_shared::effect_runtime::stage(crate::motion_effects::key(e))
                        == Some(exomotion_shared::effect_runtime::Stage::Raster)
                }) {
                    crate::pixel_effects::remember(ctx, texture.id(), pixels);
                }
                editor
                    .image_previews
                    .insert(layer.id.clone(), (texture, dimensions));
            }
            Err(error) => {
                editor.status = Some(format!("Cannot preview {}. {error}", layer.name));
            }
        }
    }
}

fn is_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
            )
        })
}

fn active_session_path() -> PathBuf {
    std::env::var_os("EXOMOTION_PROJECT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("exomotion-active-project.json"))
}

pub(crate) use startup::run as run_native;

#[cfg(test)]
mod responsive_layout_tests {
    use super::{
        CONTENT_SIDE_PADDING, MotionApp, content_layout_widths, content_side_padding,
        desktop_header_control_rects, draw_settings_drawer, is_mobile_layout, project_grid_layout,
        responsive_editor_widths, sidebar_collapsed_for_width, started_grid_layout,
        update_inspector_selection,
    };
    use crate::state::InspectorTab;
    use crate::theme::ThemeMode;
    use eframe::egui;

    #[test]
    fn theme_mode_follows_system_and_respects_manual_override() {
        assert_eq!(
            ThemeMode::System.resolve(Some(egui::Theme::Light)),
            egui::Theme::Light
        );
        assert_eq!(
            ThemeMode::System.resolve(Some(egui::Theme::Dark)),
            egui::Theme::Dark
        );
        assert_eq!(ThemeMode::System.resolve(None), egui::Theme::Light);
        assert_eq!(
            ThemeMode::Light.resolve(Some(egui::Theme::Dark)),
            egui::Theme::Light
        );
        assert_eq!(
            ThemeMode::Dark.resolve(Some(egui::Theme::Light)),
            egui::Theme::Dark
        );
    }

    #[test]
    fn editor_panels_follow_compact_and_wide_breakpoints() {
        let compact = responsive_editor_widths(900.0);
        assert_eq!(compact.left_rail, 48.0);
        assert_eq!(compact.right_rail, 56.0);
        assert_eq!(compact.inspector_default, 256.0);

        let wide = responsive_editor_widths(1440.0);
        assert_eq!(wide.left_rail, 48.0);
        assert_eq!(wide.right_rail, 56.0);
        assert_eq!(wide.inspector_default, 310.0);
    }

    #[test]
    fn mobile_breakpoint_uses_phone_layout_without_changing_tablet_layout() {
        assert!(is_mobile_layout(375.0));
        assert!(is_mobile_layout(600.0));
        assert!(!is_mobile_layout(601.0));
    }

    #[test]
    fn home_header_and_content_share_responsive_side_padding() {
        for (viewport_width, expected_padding) in [
            (390.0, CONTENT_SIDE_PADDING[2]),
            (767.0, CONTENT_SIDE_PADDING[2]),
            (768.0, CONTENT_SIDE_PADDING[1]),
            (1023.0, CONTENT_SIDE_PADDING[1]),
            (1024.0, CONTENT_SIDE_PADDING[0]),
            (1440.0, CONTENT_SIDE_PADDING[0]),
        ] {
            assert_eq!(content_side_padding(viewport_width), expected_padding);
            let available_width = (viewport_width - 76.0).max(0.0);
            let (container, centering, side_padding, inner) =
                content_layout_widths(available_width, viewport_width);
            let header_right = centering + container - side_padding;
            let content_right = centering + side_padding + inner;
            assert!((header_right - content_right).abs() < 0.01);
            assert!((side_padding - expected_padding).abs() < 0.01);

            let mobile = viewport_width <= 767.0;
            let (project_columns, project_gap, project_width) = project_grid_layout(inner, mobile);
            assert!(
                project_columns as f32 * project_width
                    + project_gap * project_columns.saturating_sub(1) as f32
                    <= inner + 0.01
            );
            let (started_columns, started_gap, started_width) = started_grid_layout(inner, mobile);
            assert!(
                started_columns as f32 * started_width
                    + started_gap * started_columns.saturating_sub(1) as f32
                    <= inner + 0.01
            );
        }
    }

    #[test]
    fn desktop_header_controls_share_content_edges_and_vertical_center() {
        for (viewport_width, header_left, header_width) in [
            (768.0, 76.0, 692.0),
            (900.0, 76.0, 824.0),
            (1280.0, 76.0, 1204.0),
            (1440.0, 244.0, 1196.0),
        ] {
            let header_rect = egui::Rect::from_min_size(
                egui::Pos2::new(header_left, 0.0),
                egui::Vec2::new(header_width, 64.0),
            );
            let (_, _, menu) =
                desktop_header_control_rects(header_rect, viewport_width, 460.0, 112.0);
            let (_, centering, padding, inner) =
                content_layout_widths(header_width, viewport_width);
            let content_right = header_left + centering + padding + inner;
            assert!((menu.right() - content_right).abs() < 0.01);
            assert!((menu.center().y - header_rect.center().y).abs() < 0.01);
            assert!((menu.height() - 38.0).abs() < 0.01);
        }
    }

    #[test]
    fn sidebar_auto_collapses_for_tablets_and_respects_manual_override() {
        assert!(sidebar_collapsed_for_width(768.0, None));
        assert!(sidebar_collapsed_for_width(1024.0, None));
        assert!(sidebar_collapsed_for_width(1199.0, None));
        assert!(!sidebar_collapsed_for_width(1200.0, None));
        assert!(!sidebar_collapsed_for_width(1440.0, None));

        assert!(!sidebar_collapsed_for_width(1024.0, Some(false)));
        assert!(sidebar_collapsed_for_width(1440.0, Some(true)));
    }

    #[test]
    fn project_and_started_grids_fit_responsive_breakpoints_without_overflow() {
        for width in [375.0, 768.0, 1024.0, 1200.0, 1440.0] {
            let mobile = width <= 767.0;
            let (columns, gap, card_width) = project_grid_layout(width, mobile);
            assert!(columns >= 1 && columns <= 3);
            assert!(card_width >= 0.0);
            assert!(card_width * columns as f32 + gap * (columns - 1) as f32 <= width + 0.01);

            let (started_columns, started_gap, started_width) = started_grid_layout(width, mobile);
            assert!(started_columns >= 1 && started_columns <= 2);
            assert!(
                started_width * started_columns as f32 + started_gap * (started_columns - 1) as f32
                    <= width + 0.01
            );
        }
    }

    #[test]
    fn minimum_native_width_keeps_a_usable_viewport() {
        let layout = responsive_editor_widths(640.0);
        let remaining_width =
            640.0 - layout.left_rail - layout.right_rail - layout.inspector_default;
        assert!(remaining_width >= 280.0);
        assert!(layout.inspector_default >= 208.0);
    }

    #[test]
    fn selecting_a_layer_opens_inspector_but_preserves_manual_close() {
        let mut previous = None;
        let mut selected = Some("layer-1".to_owned());
        let mut inspector_open = false;
        let mut tab = InspectorTab::Effects;

        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(inspector_open);
        assert_eq!(tab, InspectorTab::LayerActions);

        inspector_open = false;
        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(!inspector_open);

        selected = Some("layer-2".to_owned());
        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(inspector_open);

        selected = None;
        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            false,
        );
        assert!(!inspector_open);
    }

    #[test]
    fn multi_selection_keeps_inspector_closed_after_selection_changes() {
        let mut previous = Some("layer-1".to_owned());
        let selected = Some("layer-2".to_owned());
        let mut inspector_open = true;
        let mut tab = InspectorTab::LayerActions;

        update_inspector_selection(
            &selected,
            &mut previous,
            &mut inspector_open,
            &mut tab,
            true,
        );

        assert!(!inspector_open);
        assert_eq!(previous, selected);
    }

    #[test]
    fn settings_drawer_stays_pinned_to_the_menu_side_after_resizing() {
        let context = egui::Context::default();
        let mut app = MotionApp::default();
        app.settings_open = true;
        for (width, height) in [
            (1280.0, 900.0),
            (360.0, 640.0),
            (640.0, 480.0),
            (1024.0, 720.0),
        ] {
            let screen_rect =
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(width, height));
            let mut actual_rect = None;
            let mut expected_rect = None;
            let output = context.run_pass(
                egui::RawInput {
                    screen_rect: Some(screen_rect),
                    ..Default::default()
                },
                |ctx| {
                    expected_rect = Some(ctx.content_rect());
                    actual_rect = draw_settings_drawer(ctx, &mut app, false);
                },
            );
            output.drop_without_applying_deltas();

            let actual_rect = actual_rect.expect("open settings drawer should be rendered");
            let expected_rect = expected_rect.expect("egui content rect should be available");
            let expected_width =
                (expected_rect.width() * if width < 768. { 0.8 } else { 0.92 }).min(356.0);
            assert!(
                (if width < 768. {
                    actual_rect.left() - expected_rect.left()
                } else {
                    actual_rect.right() - expected_rect.right()
                })
                .abs()
                    < 0.5,
                "viewport {width}x{height}, drawer rect {actual_rect:?}",
            );
            assert!((actual_rect.width() - expected_width).abs() < 0.5);
            assert!((actual_rect.height() - expected_rect.height()).abs() < 0.5);
        }
    }

    #[test]
    fn settings_drawer_closes_on_escape_and_backdrop_click() {
        let context = egui::Context::default();
        let mut app = MotionApp::default();
        app.settings_open = true;
        let screen_rect =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(900.0, 700.0));

        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();
        assert!(!app.settings_open);

        app.settings_open = true;
        let context = egui::Context::default();
        let outside = egui::Pos2::new(10.0, 350.0);
        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![
                    egui::Event::PointerMoved(outside),
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, true);
            },
        );
        output.drop_without_applying_deltas();
        assert!(app.settings_open);

        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();

        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![
                    egui::Event::PointerMoved(outside),
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();

        let mut pointer_clicked = false;
        let output = context.run_pass(
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events: vec![egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                pointer_clicked = ctx.input(|input| input.pointer.primary_clicked());
                let _ = draw_settings_drawer(ctx, &mut app, false);
            },
        );
        output.drop_without_applying_deltas();
        assert!(pointer_clicked);
        assert!(!app.settings_open);
    }
}

#[cfg(test)]
mod editor_checks {

    use super::*;
    use crate::state::{AddSubTab, BorderShadowTab, FillMode, LayerKind, TransformSubTab};
    use exomotion_shared::project::FrameRate;

    fn phone_gesture(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        start: egui::Pos2,
        end: egui::Pos2,
    ) {
        phone_gesture_after_hold(ctx, app, size, start, end, 0.);
    }

    fn phone_gesture_after_hold(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        start: egui::Pos2,
        end: egui::Pos2,
        hold: f64,
    ) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(
            ctx,
            app,
            size,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        if hold > 0. {
            let time = ctx.input(|i| i.time) + hold;
            ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| app.editor_ui(ui, ctx, 0.016),
            )
            .drop_without_applying_deltas();
        }
        if start != end {
            for i in 1..=4 {
                render_size(
                    ctx,
                    app,
                    size,
                    vec![egui::Event::PointerMoved(start.lerp(end, i as f32 / 4.))],
                );
            }
        }
        render_size(ctx, app, size, vec![button(end, false)]);
        render_size(ctx, app, size, vec![]);
    }

    fn phone_label(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        target: &str,
    ) -> egui::Pos2 {
        let labels = render_size(ctx, app, size, vec![]);
        labels
            .iter()
            .find(|(s, _)| s == target)
            .unwrap_or_else(|| panic!("Missing {target} in {labels:?}"))
            .1
            .center()
    }

    #[test]
    fn phone_canvas_pinch_zooms_unlocked_and_never_resizes_art() {
        use egui::{Event, TouchPhase};
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 800.);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.select_layer(None);
        let id = s.layers[0].id.clone();
        let original = s.layers[0].scale;
        let range = (s.layers[0].start_sec, s.layers[0].end_sec);
        let history = s.undo_stack.len();
        let center = || {
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("transform-stage")))
                .unwrap()
                .center()
        };
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        phone_gesture(&ctx, &mut app, size, center(), center());
        assert_eq!(
            app.editor.as_ref().unwrap().selected_layer.as_ref(),
            Some(&id)
        );
        let at = center();
        let touch = |id, phase, x: f32| Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(id),
            phase,
            pos: at + Vec2::X * x,
            force: None,
        };
        let press = |pressed| Event::PointerButton {
            button: egui::PointerButton::Primary,
            pos: at - Vec2::X * 20.,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(
            &ctx,
            &mut app,
            size,
            vec![
                Event::PointerMoved(at - Vec2::X * 20.),
                press(true),
                touch(1, TouchPhase::Start, -20.),
            ],
        );
        render_size(&ctx, &mut app, size, vec![touch(2, TouchPhase::Start, 20.)]);
        for distance in [25., 30., 40.] {
            render_size(
                &ctx,
                &mut app,
                size,
                vec![
                    Event::PointerMoved(at - Vec2::X * distance),
                    touch(1, TouchPhase::Move, -distance),
                    touch(2, TouchPhase::Move, distance),
                ],
            );
        }
        render_size(
            &ctx,
            &mut app,
            size,
            vec![touch(2, TouchPhase::Cancel, 40.)],
        );
        render_size(
            &ctx,
            &mut app,
            size,
            vec![touch(1, TouchPhase::End, -40.), press(false)],
        );
        {
            let s = app.editor.as_ref().unwrap();
            assert!(s.pinch.is_none());
            assert_eq!(s.selected_layer.as_ref(), Some(&id));
            assert_eq!(s.selected().unwrap().scale, original);
            assert_eq!(
                (
                    s.selected().unwrap().start_sec,
                    s.selected().unwrap().end_sec
                ),
                range
            );
            assert_eq!(s.zoom_pct, 200);
            assert_eq!(s.undo_stack.len(), history);
            assert!(!s.stage_tools);
        }
        let lock = phone_label(&ctx, &mut app, size, "Free");
        phone_gesture(&ctx, &mut app, size, lock, lock);
        assert!(app.editor.as_ref().unwrap().canvas_locked);
        let at = center();
        let touch = |id, phase, x: f32| Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(id),
            phase,
            pos: at + Vec2::X * x,
            force: None,
        };
        render_size(
            &ctx,
            &mut app,
            size,
            vec![
                touch(1, TouchPhase::Start, -20.),
                touch(2, TouchPhase::Start, 20.),
            ],
        );
        for dist in [25., 35., 45.] {
            render_size(
                &ctx,
                &mut app,
                size,
                vec![
                    touch(1, TouchPhase::Move, -dist),
                    touch(2, TouchPhase::Move, dist),
                ],
            );
        }
        render_size(
            &ctx,
            &mut app,
            size,
            vec![
                touch(1, TouchPhase::End, -45.),
                touch(2, TouchPhase::End, 45.),
            ],
        );
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.zoom_pct, 200);
        assert_eq!(state.selected().unwrap().scale, original);
        assert_eq!(state.undo_stack.len(), history);
        let lock = phone_label(&ctx, &mut app, size, "Lock");
        phone_gesture(&ctx, &mut app, size, lock, lock);
        assert!(!app.editor.as_ref().unwrap().canvas_locked);
        let reset = phone_label(&ctx, &mut app, size, "200%");
        phone_gesture(&ctx, &mut app, size, reset, reset);
        assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 100);
    }

    #[test]
    fn phone_preview_quality_and_null_view_preserve_composition() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 800.);
        let state = app.editor.as_mut().unwrap();
        assert!(state.new_null_parent());
        state.show_grid = true;
        state.camera_view = true;
        let selected = state.selected_layer.clone();
        let history = state.undo_stack.len();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let tap = |app: &mut MotionApp, text: &str| {
            let pos = phone_label(&ctx, app, size, text);
            phone_gesture(&ctx, app, size, pos, pos);
            render_size(&ctx, app, size, vec![]);
        };
        let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
        let tools = egui::pos2(size.x * 6.5 / 7., ruler.y - 45.);
        phone_gesture(&ctx, &mut app, size, tools, tools);
        assert!(app.editor.as_ref().unwrap().stage_tools);
        app.editor.as_mut().unwrap().seek(4.);
        tap(&mut app, "Null ▶");
        let s = app.editor.as_ref().unwrap();
        assert!(s.null_preview && !s.playing);
        assert_eq!(s.playhead_sec, 4.);
        assert!(!s.null_solo);
        tap(&mut app, "Solo");
        assert!(app.editor.as_ref().unwrap().null_solo);
        tap(&mut app, "Solo");
        assert!(!app.editor.as_ref().unwrap().null_solo);
        tap(&mut app, "Replay");
        let s = app.editor.as_ref().unwrap();
        assert!(s.playing && s.playhead_sec > 0. && s.playhead_sec < 0.2);
        tap(&mut app, "Before");
        assert!(!app.editor.as_ref().unwrap().playing);
        tap(&mut app, "Replay");
        assert!(app.editor.as_ref().unwrap().playing);
        tap(&mut app, "Null ▶");
        assert!(!app.editor.as_ref().unwrap().null_preview);
        assert!(!app.editor.as_ref().unwrap().playing);
        for (label, next, expected) in [
            ("Auto", "¼  ·  480 × 270", [480, 270]),
            ("¼", "½  ·  960 × 540", [960, 540]),
            ("½", "Full  ·  1920 × 1080", [1920, 1080]),
        ] {
            tap(&mut app, label);
            tap(&mut app, next);
            assert_eq!(crate::playback::resolution(&ctx), Some(expected));
        }
        tap(&mut app, "Full");
        tap(&mut app, "Auto · Adaptive");
        assert_eq!(app.preview_mode, crate::playback::Quality::Auto);
        let state = app.editor.as_ref().unwrap();
        assert!(state.show_grid && state.camera_view);
        assert_eq!(state.selected_layer, selected);
        assert_eq!(state.undo_stack.len(), history);
        assert_eq!([state.project.width, state.project.height], [1920, 1080]);
    }
    #[test]
    fn phone_panel_back_keeps_art_selected() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 800.);
        // Allow the initial layer selection to open Layer Actions first.
        render_size(&ctx, &mut app, size, vec![]);
        let id = app.editor.as_ref().unwrap().selected_layer.clone();
        for tab in [
            InspectorTab::BorderShadow,
            InspectorTab::ColorFill,
            InspectorTab::Blending,
            InspectorTab::Effects,
            InspectorTab::Transform,
        ] {
            let s = app.editor.as_mut().unwrap();
            s.tab = tab;
            s.inspector_open = true;
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            assert_eq!(app.editor.as_ref().unwrap().tab, tab, "panel setup");
            let point = egui::pos2(
                25.,
                if tab == InspectorTab::Transform {
                    560.
                } else {
                    605.
                },
            );
            phone_gesture(&ctx, &mut app, size, point, point);
            let s = app.editor.as_ref().unwrap();
            assert_eq!(s.tab, InspectorTab::LayerActions, "{tab:?}");
            assert_eq!(s.selected_layer, id);
        }
    }

    #[test]
    fn phone_rotation_stays_in_transform_without_adding_an_effect() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 800.);
        for _ in 0..2 {
            let state = app.editor.as_mut().unwrap();
            state.tab = InspectorTab::Transform;
            state.inspector_open = true;
            state.transform_subtab = crate::state::TransformSubTab::Rotation;
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = phone_label(&ctx, &mut app, size, "3D Rotation");
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let s = app.editor.as_ref().unwrap();
            assert_eq!(s.tab, InspectorTab::Transform);
            assert!(s.orbit_open);
            let angle = phone_label(&ctx, &mut app, size, "Angle");
            phone_gesture(&ctx, &mut app, size, angle, angle);
            let s = app.editor.as_ref().unwrap();
            assert_eq!(s.selected().unwrap().orbit, [-23., 35., 0.]);
            assert!(s.selected().unwrap().effects.is_empty());
            crate::mobile::back(app.editor.as_mut().unwrap());
            assert!(!app.editor.as_ref().unwrap().orbit_open);
        }
    }

    #[test]
    fn android_safe_area_keeps_navigation_and_editor_controls_accessible() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for (size, px) in [
            (egui::vec2(360., 806.), [0, 84, 0, 96]),
            (egui::vec2(360., 806.), [0, 84, 0, 36]),
            (egui::vec2(806., 360.), [76, 24, 96, 16]),
        ] {
            let safe = egui::Rect::from_min_max(
                egui::pos2(px[0] as f32 / 2., px[1] as f32 / 2.),
                egui::pos2(size.x - px[2] as f32 / 2., size.y - px[3] as f32 / 2.),
            );
            for editing in [false, true] {
                let mut app = if editing {
                    editor()
                } else {
                    MotionApp::default()
                };
                for pass in 0..3 {
                    let mut raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    raw.viewports
                        .entry(egui::ViewportId::ROOT)
                        .or_default()
                        .native_pixels_per_point = Some(2.);
                    apply_safe_area(&mut raw, px, 1.);
                    let out = ctx.run_ui(raw, |ui| {
                        assert_eq!(ctx.content_rect(), safe);
                        let ui = &mut android_content(ui);
                        assert_eq!(ui.max_rect(), safe);
                        if editing {
                            app.editor_ui(ui, &ctx, 0.016)
                        } else {
                            app.home_ui(ui, &ctx)
                        }
                    });
                    if pass == 2 && size.x < 600. {
                        let mut found = 0;
                        for shape in &out.shapes {
                            if let egui::Shape::Text(t) = &shape.shape {
                                let label = t.galley.text();
                                if (editing && label == "Effects")
                                    || (!editing && matches!(label, "ExoMotion" | "Home" | "MCP"))
                                {
                                    let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                                    assert!(
                                        safe.expand(1.).contains_rect(rect),
                                        "{label} {rect:?} outside {safe:?}"
                                    );
                                    found += 1;
                                }
                            }
                        }
                        assert!(found >= if editing { 1 } else { 3 }, "Missing labels");
                    }
                    out.drop_without_applying_deltas();
                }
            }
        }
    }

    #[test]
    fn mcp_header_buttons_accept_taps_in_home_and_editor() {
        for size in [
            egui::vec2(258., 574.),
            egui::vec2(360., 806.),
            egui::vec2(768., 1024.),
            egui::vec2(1280., 800.),
        ] {
            for editing in [false, true] {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = if editing {
                    editor()
                } else {
                    MotionApp::default()
                };
                if let Some(state) = &mut app.editor {
                    state.select_layer(None);
                    state.inspector_open = false;
                }
                let mut pos = egui::Pos2::ZERO;
                for pass in 0..5 {
                    let mut raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    if size.x < 600. {
                        raw.viewports
                            .entry(egui::ViewportId::ROOT)
                            .or_default()
                            .native_pixels_per_point = Some(2.);
                        apply_safe_area(&mut raw, [0, 84, 0, 96], 1.);
                    }
                    if pass >= 3 {
                        raw.events = vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: pass == 3,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ];
                    }
                    let out = ctx.run_ui(raw, |ui| {
                        let ui = &mut android_content(ui);
                        if editing {
                            app.editor_ui(ui, &ctx, 0.016)
                        } else {
                            app.home_ui(ui, &ctx)
                        }
                    });
                    if pass == 2 {
                        pos = out
                            .shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Text(t) if t.galley.text() == "MCP" => {
                                    Some(egui::Rect::from_min_size(t.pos, t.galley.size()).center())
                                }
                                _ => None,
                            })
                            .unwrap_or_default();
                    }
                    out.drop_without_applying_deltas();
                }
                assert!(
                    app.connections.open,
                    "{size:?} editing {editing} tap {pos:?}"
                );
            }
        }
    }

    #[test]
    fn native_home_and_editor_follow_resizes_and_display_scale() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let mut home = MotionApp::default();
        for (w, h, dpr) in [
            (1280., 800., 1.25),
            (412., 924., 2.625),
            (258., 574., 2.),
            (360., 716., 3.),
            (412., 924., 2.625),
        ] {
            let size = Vec2::new(w, h);
            let input = || {
                let mut raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                raw.viewports
                    .entry(egui::ViewportId::ROOT)
                    .or_default()
                    .native_pixels_per_point = Some(dpr);
                raw
            };
            for editor_open in [false, true] {
                for _ in 0..2 {
                    let out = ctx.run_ui(input(), |ui| {
                        if editor_open {
                            app.editor_ui(ui, &ctx, 0.016)
                        } else {
                            home.home_ui(ui, &ctx)
                        }
                    });
                    out.drop_without_applying_deltas();
                }
                let out = ctx.run_ui(input(), |ui| {
                    if editor_open {
                        app.editor_ui(ui, &ctx, 0.016)
                    } else {
                        home.home_ui(ui, &ctx)
                    }
                });
                if w < 600. {
                    let labels: Vec<_> = out
                        .shapes
                        .iter()
                        .filter_map(|s| {
                            if let egui::Shape::Text(t) = &s.shape {
                                Some((
                                    t.galley.text(),
                                    egui::Rect::from_min_size(t.pos, t.galley.size()),
                                ))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let bounds = |label: &str| {
                        labels
                            .iter()
                            .find(|(n, _)| *n == label)
                            .unwrap_or_else(|| panic!("missing {label} at {size:?}"))
                            .1
                    };
                    if editor_open {
                        assert!((bounds("00:00:00").center().x - w / 2.).abs() < 2.);
                        assert!(bounds("Effects").right() <= w);
                    } else {
                        let mut right = 0.;
                        for label in ["Home", "Tutorials", "+", "Projects", "Templates"] {
                            let r = labels
                                .iter()
                                .find(|(s, b)| *s == label && b.center().y > h - 68.)
                                .unwrap_or_else(|| panic!("missing nav {label} at {size:?}"))
                                .1;
                            assert!(
                                r.left() >= right && r.right() <= w && r.bottom() <= h,
                                "{label} {r:?} at {size:?}"
                            );
                            right = r.right();
                        }
                        let guide_titles = ["“Where do I start?”", "Getting started  ·  8 steps"];
                        let both_visible = |output: &egui::FullOutput| {
                            guide_titles.iter().all(|title| output.shapes.iter().any(|s|
                                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == *title)))
                        };
                        let mut scrolled = None;
                        // The official links may occupy the first screen on very
                        // small phones. Verify that the onboarding guide is
                        // reachable by scrolling, not necessarily above the fold.
                        if !both_visible(&out) {
                            for step in 0..20 {
                                let mut raw = input();
                                if step == 0 || step == 10 {
                                    raw.events.push(egui::Event::PointerMoved(egui::pos2(
                                        w / 2.,
                                        h / 2.,
                                    )));
                                    raw.events.push(egui::Event::MouseWheel {
                                        unit: egui::MouseWheelUnit::Point,
                                        delta: Vec2::new(0., -160.),
                                        phase: egui::TouchPhase::Move,
                                        source: egui::MouseWheelSource::Unknown,
                                        modifiers: Default::default(),
                                    });
                                }
                                let next = ctx.run_ui(raw, |ui| home.home_ui(ui, &ctx));
                                if both_visible(&next) {
                                    scrolled = Some(next);
                                    break;
                                }
                                next.drop_without_applying_deltas();
                            }
                        }
                        let guide = scrolled.as_ref().unwrap_or(&out);
                        assert!(
                            both_visible(guide),
                            "onboarding guide not reachable at {size:?}"
                        );
                        let visible: Vec<_> = guide
                            .shapes
                            .iter()
                            .filter_map(|s| {
                                if let egui::Shape::Text(t) = &s.shape {
                                    Some((
                                        t.galley.text(),
                                        egui::Rect::from_min_size(t.pos, t.galley.size()),
                                    ))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        for title in guide_titles {
                            let r = visible.iter().find(|(n, _)| *n == title).unwrap().1;
                            assert!(
                                visible
                                    .iter()
                                    .filter(|(n, _)| *n == "View all ›")
                                    .all(|(_, b)| !r.intersects(*b)),
                                "{title} at {size:?}"
                            );
                        }
                        if let Some(next) = scrolled {
                            next.drop_without_applying_deltas();
                        }
                    }
                }
                out.drop_without_applying_deltas();
            }
        }
    }

    fn hold_phone_layer(ctx: &egui::Context, app: &mut MotionApp, size: Vec2, start: egui::Pos2) {
        render_size(
            ctx,
            app,
            size,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(ctx.input(|i| i.time) + 0.43),
                ..Default::default()
            },
            |ui| app.editor_ui(ui, ctx, 0.016),
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn layer_gestures_remain_distinct_across_native_layouts() {
        for (w, h) in [(360., 800.), (768., 1024.), (1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w, h);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            st.select_layer(None);
            let first = st.layers[0].id.clone();
            let history = st.undo_stack.len();
            for _ in 0..4 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let row = |app: &mut MotionApp, label: &str| {
                render_size(&ctx, app, size, vec![])
                    .into_iter()
                    .filter(|(text, _)| text == label)
                    .map(|(_, rect)| rect.center().y)
                    .max_by(f32::total_cmp)
                    .unwrap()
            };
            let release = |pos| {
                vec![
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerGone,
                ]
            };
            let first_y = row(&mut app, "Rectangle 1");
            let second_y = row(&mut app, "Circle 1");
            let gap = egui::pos2(w * 0.36, first_y);
            let drop = egui::pos2(gap.x, second_y);
            hold_phone_layer(&ctx, &mut app, size, gap);
            render_size(&ctx, &mut app, size, vec![egui::Event::PointerMoved(drop)]);
            assert!(
                (row(&mut app, "Rectangle 1") - second_y).abs() < 2.,
                "{size:?}"
            );
            render_size(&ctx, &mut app, size, release(drop));
            let st = app.editor.as_ref().unwrap();
            assert_eq!(st.layers[1].id, first);
            assert!(!st.inspector_open && st.selected_layer.is_none());
            let scrub = egui::pos2(w * 0.56, second_y + 26.);
            phone_gesture(&ctx, &mut app, size, scrub, scrub - egui::Vec2::X * 52.);
            let time = app.editor.as_ref().unwrap().playhead_sec;
            assert!(time > 0., "{size:?}");
            let thumb = egui::pos2(if w > 1000. { 96. } else { 44. }, first_y);
            hold_phone_layer(&ctx, &mut app, size, thumb);
            let end = egui::pos2(thumb.x, second_y);
            render_size(&ctx, &mut app, size, vec![egui::Event::PointerMoved(end)]);
            render_size(&ctx, &mut app, size, release(end));
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_ref().unwrap();
            assert!(st.is_multi() && !st.inspector_open, "{size:?}, {thumb:?}");
            assert_eq!(st.selected_ids.len(), 2, "{size:?}");
            assert!(st.layers.iter().all(|l| l.visible && l.start_sec == 0.));
            assert_eq!(st.playhead_sec, time);
            assert_eq!(st.undo_stack.len(), history + 1);
        }
    }

    #[test]
    fn phone_layer_hold_expands_focused_tracks_and_reorders_both_ways() {
        for (w, h, from, x) in [(258., 574., 0, 90.), (360., 716., 1, 90.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let size = Vec2::new(w, h);
            let st = app.editor.as_mut().unwrap();
            let id = st.layers[from].id.clone();
            let name = st.layers[from].name.clone();
            let other = st.layers[1 - from].name.clone();
            st.select_layer(Some(id.clone()));
            let history = st.undo_stack.len();
            for _ in 0..4 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let track = |app: &mut MotionApp, label: &str| {
                render_size(&ctx, app, size, vec![])
                    .into_iter()
                    .find(|(text, b)| text == label && b.center().y > size.y * 0.4)
                    .unwrap_or_else(|| panic!("Missing track {label} at {size:?}"))
                    .1
                    .center()
            };
            let y = track(&mut app, &name).y;
            let start = egui::pos2(x, y);
            hold_phone_layer(&ctx, &mut app, size, start);
            assert_eq!(
                app.editor.as_ref().unwrap().timeline_reorder_drag.as_ref(),
                Some(&id)
            );
            let expanded = track(&mut app, &name);
            assert!((expanded.y - y).abs() < 2.);
            let end = egui::pos2(x, track(&mut app, &other).y);
            render_size(&ctx, &mut app, size, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(
                app.editor.as_ref().unwrap().timeline_reorder_target,
                Some(1 - from)
            );
            render_size(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerGone,
                ],
            );
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let restored = track(&mut app, &name);
            assert!((restored.y - y).abs() < 2.);
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.layers[1 - from].id, id);
            assert!(st.layers[1 - from].visible && st.inspector_open);
            assert_eq!(st.undo_stack.len(), history + 1);
            st.sync_project().unwrap();
            let reopened = EditorState::new(st.project.clone(), None);
            assert_eq!(reopened.layers[1 - from].id, id);
            st.undo();
            assert_eq!(st.layers[from].id, id);
        }
    }

    #[test]
    fn project_title_focus_keeps_layer_badge_clear_on_tablet_and_desktop() {
        for size in [
            Vec2::new(1024., 768.),
            Vec2::new(1280., 800.),
            Vec2::new(1920., 920.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            app.project_name = "New Project 1".into();
            app.editor.as_mut().unwrap().layers[0].name = "Pointer 1".into();
            let header = |app: &mut MotionApp, label: &str| {
                let text = render_size(&ctx, app, size, vec![]);
                text.iter()
                    .find(|(s, r)| s == label && r.center().y < 60.)
                    .unwrap_or_else(|| panic!("Missing {label} at {size:?}"))
                    .1
            };
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let before = header(&mut app, "Pointer 1");
            let title = header(&mut app, "New Project 1");
            phone_gesture(&ctx, &mut app, size, title.center(), title.center());
            assert!(ctx.egui_wants_keyboard_input());
            let focused = header(&mut app, "Pointer 1");
            assert!(
                (before.left() - focused.left()).abs() < 1.,
                "{size:?}: {before:?} vs {focused:?}"
            );
            let clear = egui::pos2(title.left() + 245. - 16., title.center().y);
            phone_gesture(&ctx, &mut app, size, clear, clear);
            assert!(app.project_name.is_empty());
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Text("Long project name ".repeat(6))],
            );
            assert!(app.project_name.starts_with("Long project name"));
            assert!((before.left() - header(&mut app, "Pointer 1").left()).abs() < 1.);
        }
    }

    #[test]
    fn transport_visits_distinct_markers_in_both_directions() {
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.markers = vec![2., 0., 1., 2.];
        state.seek(0.);
        for (forward, time) in [
            (true, 1.),
            (true, 2.),
            (true, state.duration_sec),
            (false, 2.),
            (false, 1.),
            (false, 0.),
        ] {
            state.jump_marker(forward);
            assert_eq!(state.frame(state.playhead_sec), state.frame(time));
        }
    }

    #[test]
    fn timing_timestamp_marks_displayed_frame_without_menu_or_seek() {
        for size in [
            Vec2::new(360., 716.),
            Vec2::new(768., 1024.),
            Vec2::new(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let s = app.editor.as_mut().unwrap();
            let frame = 13 * 60 + 26;
            s.seek_frame(frame);
            let selection = s.selected_layer.clone();
            let history = s.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let badge = render_size(&ctx, &mut app, size, vec![])
                .into_iter()
                .filter(|(text, _)| text == "00:13:26")
                .max_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y))
                .unwrap()
                .1
                .center();
            for (tap, pos) in [badge + Vec2::X * 18., badge, badge]
                .into_iter()
                .enumerate()
            {
                phone_gesture(&ctx, &mut app, size, pos, pos);
                let s = app.editor.as_ref().unwrap();
                assert!(!egui::Popup::is_any_open(&ctx));
                assert_eq!(s.timecode(), "00:13:26");
                if tap == 1 {
                    assert!(s.markers.is_empty());
                } else {
                    assert_eq!(s.markers, vec![frame as f32 / 60.]);
                }
                assert_eq!(s.selected_layer, selection);
                assert_eq!(s.undo_stack.len(), history + tap + 1);
            }
            phone_gesture(&ctx, &mut app, size, badge, badge + Vec2::X * 48.);
            let s = app.editor.as_mut().unwrap();
            assert!(s.frame(s.playhead_sec) < frame);
            assert_eq!(s.markers.len(), 1);
            s.undo();
            assert!(s.markers.is_empty());
            s.redo();
            s.sync_project().unwrap();
            let reopened = EditorState::new(s.project.clone(), None);
            assert_eq!(reopened.markers, s.markers);
        }
    }

    #[test]
    fn timing_phone_caps_and_center_survive_forward_and_backward_scrub() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.layers[0].end_sec = 1.5;
        s.tab = InspectorTab::LayerActions;
        let id = s.layers[0].id.clone();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        for (cap, delta) in [("›", 50.), ("‹", 50.)] {
            let from = phone_label(&ctx, &mut app, size, cap);
            phone_gesture(&ctx, &mut app, size, from, from + Vec2::X * delta);
        }
        let s = app.editor.as_ref().unwrap();
        assert_eq!((s.layers[0].start_sec, s.layers[0].end_sec), (0.5, 2.));
        for (from, to, code) in [(300., 50., "00:02:30"), (50., 200., "00:01:00")] {
            let time = app.editor.as_ref().unwrap().timecode();
            let y = phone_label(&ctx, &mut app, size, &time).y;
            phone_gesture(&ctx, &mut app, size, egui::pos2(from, y), egui::pos2(to, y));
            assert!((phone_label(&ctx, &mut app, size, code).x - 180.).abs() < 1.);
            assert_eq!(
                app.editor.as_ref().unwrap().selected_layer.as_ref(),
                Some(&id)
            );
        }
    }

    #[test]
    fn phone_layer_full_length_clip_moves_with_keys_and_undo_restores_duration() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        let st = app.editor.as_mut().unwrap();
        st.add_layer(LayerKind::Shape, "Circle", "Circle", Color32::WHITE);
        let name = st.layers[0].name.clone();
        let duration = st.duration_sec;
        assert_eq!(st.layers[0].end_sec, duration);
        crate::inspector::keyframe(st);
        st.tab = InspectorTab::LayerActions;
        let history = st.undo_stack.len();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let y = render_size(&ctx, &mut app, size, vec![])
            .into_iter()
            .find(|(s, b)| s == &name && b.center().y > 300.)
            .unwrap()
            .1
            .center()
            .y;
        let start = egui::pos2(220., y);
        phone_gesture(&ctx, &mut app, size, start, start + Vec2::X * 100.);
        let st = app.editor.as_ref().unwrap();
        assert_eq!(st.layers[0].start_sec, 0.);
        assert_eq!(st.layers[0].transform_keyframes[0].time_sec, 0.);
        assert_eq!(st.duration_sec, duration);
        assert_eq!(st.undo_stack.len(), history);
        phone_gesture_after_hold(&ctx, &mut app, size, start, start + Vec2::X * 100., 0.51);
        let st = app.editor.as_mut().unwrap();
        assert_eq!(st.undo_stack.len(), history + 1);
        assert_eq!(st.layers[0].start_sec, 1.);
        assert_eq!(st.layers[0].end_sec, duration + 1.);
        assert_eq!(st.layers[0].transform_keyframes[0].time_sec, 1.);
        assert_eq!(st.duration_sec, duration + 1.);
        st.sync_project().unwrap();
        let reopened = EditorState::new(st.project.clone(), None);
        assert_eq!(reopened.duration_sec, duration + 1.);
        assert_eq!(reopened.layers[0].start_sec, 1.);
        st.undo();
        assert_eq!(st.layers[0].start_sec, 0.);
        assert_eq!(st.duration_sec, duration);
        st.redo();
        assert_eq!(st.duration_sec, duration + 1.);
    }

    #[test]
    fn phone_system_back_dismisses_layer_actions_before_leaving() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 716.);
        let state = app.editor.as_mut().unwrap();
        state.tab = InspectorTab::LayerActions;
        state.inspector_open = true;
        let back = |pressed| egui::Event::Key {
            key: egui::Key::BrowserBack,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(&ctx, &mut app, size, vec![]);
        render_size(&ctx, &mut app, size, vec![back(true), back(false)]);
        let state = app.editor.as_ref().unwrap();
        assert!(!state.inspector_open && state.selected_layer.is_none());
        assert!(!app.exit.to_library);
        render_size(&ctx, &mut app, size, vec![back(true), back(false)]);
        assert!(app.exit.to_library);
    }

    #[test]
    fn memory_menu_accepts_taps_in_phone_and_desktop_drawers() {
        for size in [Vec2::new(360., 800.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = MotionApp::default();
            app.settings_open = true;
            app.playback_meter.configure(
                exomotion_health::Device {
                    threads: 8,
                    texture_side: 8192,
                    graphics: exomotion_health::Graphics::Integrated,
                    ..Default::default()
                },
                "Integrated graphics".into(),
            );
            app.playback_meter.sample(&ctx, None);
            let mut frame = 0;
            let mut render =
                |app: &mut MotionApp, event: Option<(egui::Pos2, bool)>, find: &str| {
                    frame += 1;
                    let events = event
                        .map(|(pos, pressed)| {
                            vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    pressed,
                                    button: egui::PointerButton::Primary,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ]
                        })
                        .unwrap_or_default();
                    let out = ctx.run_pass(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            time: Some(frame as f64 * 0.12),
                            events,
                            ..Default::default()
                        },
                        |ctx| {
                            draw_settings_drawer(ctx, app, false);
                        },
                    );
                    let point = out.shapes.iter().find_map(|item| {
                        if let egui::Shape::Text(t) = &item.shape {
                            let pos = t.pos + 0.5 * t.galley.size();
                            if t.galley.text().starts_with(find) && item.clip_rect.contains(pos) {
                                return Some(pos);
                            }
                        }
                        None
                    });
                    out.drop_without_applying_deltas();
                    point
                };
            for label in ["Auto", "128 MiB", "128 MiB", "Auto"] {
                for _ in 0..2 {
                    render(&mut app, None, "");
                }
                let pos = render(&mut app, None, label)
                    .unwrap_or_else(|| panic!("Missing {label} in {size:?}"));
                for down in [true, false] {
                    render(&mut app, Some((pos, down)), "");
                }
                assert!(app.settings_open);
                if label == "128 MiB" {
                    assert_eq!(app.ram_limit_mib, Some(128));
                }
            }
            assert_eq!(app.ram_limit_mib, None);
        }
    }

    #[test]
    fn phone_settings_reopens_after_backdrop_taps_and_accepts_close() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = MotionApp::default();
        let size = Vec2::new(360., 716.);
        let render = |app: &mut MotionApp, events| {
            ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    draw_settings_drawer(ctx, app, false);
                },
            )
            .drop_without_applying_deltas();
        };
        let outside = egui::pos2(334., 310.);
        let close = egui::pos2(252., 38.);
        for pos in [outside, close, outside, close] {
            app.settings_open = true;
            for _ in 0..3 {
                render(&mut app, vec![]);
            }
            assert!(app.settings_open);
            for pressed in [true, false] {
                render(
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert!(!app.settings_open, "missed at {pos:?}");
            render(&mut app, vec![]);
        }
    }

    #[test]
    fn phone_layer_actions_open_only_from_transport() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(258., 574.);
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let top = egui::pos2(236., 21.);
        phone_gesture(&ctx, &mut app, size, top, top);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(!labels.iter().any(|(s, _)| s == "Select All Layers"));
        assert!(labels.iter().any(|(s, _)| s == "+ New Null parent"));
        let away = egui::pos2(20., 90.);
        phone_gesture(&ctx, &mut app, size, away, away);
        let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
        let menu = egui::pos2(203., ruler.y - 41.);
        phone_gesture(&ctx, &mut app, size, menu, menu);
        let duplicate = phone_label(&ctx, &mut app, size, "Duplicate 1 Layer");
        assert!(duplicate.y > menu.y);
        let last = phone_label(&ctx, &mut app, size, "Deselect Layer");
        assert!(last.y < size.y - 6.);
        phone_gesture(&ctx, &mut app, size, duplicate, duplicate);
        assert_eq!(app.editor.as_ref().unwrap().layers.len(), 3);
    }

    #[test]
    fn phone_text_entry_and_font_changes_survive_reopen() {
        for (w, h) in [(258., 574.), (360., 716.), (360., 430.)] {
            let size = Vec2::new(w, h);
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            app.editor.as_mut().unwrap().tab = InspectorTab::Add;
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let tap_label = |app: &mut MotionApp, label: &str| {
                let pos = phone_label(&ctx, app, size, label);
                phone_gesture(&ctx, app, size, pos, pos);
            };
            tap_label(&mut app, "Type");
            tap_label(&mut app, "Text");
            assert!(crate::text_tool::editing(app.editor.as_ref().unwrap()));
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Text("hello".into())],
            );
            let layer = &app.editor.as_ref().unwrap().layers[0];
            assert_eq!(layer.text, "hello");
            assert_eq!(layer.name, "hello");
            let initial = layer.scale;
            let height = h - 42.;
            let pos = egui::pos2(
                w * (0.5 + initial[0] * 0.5),
                42. + (height - (height * 0.14).clamp(56., 72.)) * 0.5,
            );
            phone_gesture(&ctx, &mut app, size, pos, pos + Vec2::X * 25.);
            let layer = &app.editor.as_ref().unwrap().layers[0];
            assert!(layer.scale[0] > initial[0], "{w}");
            assert_eq!(layer.scale[1], initial[1]);
            tap_label(&mut app, "Inter Regular");
            if h < 450. {
                tap_label(&mut app, "Search fonts");
                render_size(
                    &ctx,
                    &mut app,
                    size,
                    vec![egui::Event::Text("inter bold".into())],
                );
            }
            tap_label(&mut app, "Inter Bold Italic");
            let layer = &app.editor.as_ref().unwrap().layers[0];
            assert_eq!(layer.text_style.face, crate::text_tool::Face::Bold);
            assert!(layer.text_style.italic);
            tap_label(&mut app, "18pt");
            let slider = egui::pos2(w * 0.7, 64.);
            phone_gesture(&ctx, &mut app, size, slider, slider);
            assert!(app.editor.as_ref().unwrap().layers[0].scale[1] > initial[1]);
            let color = egui::pos2(w - if w == 258. { 51. } else { 62. }, 21.);
            phone_gesture(&ctx, &mut app, size, color, color);
            let red = egui::pos2(if w == 258. { 35. } else { 104. }, 88.);
            phone_gesture(&ctx, &mut app, size, red, red);
            assert_eq!(
                app.editor.as_ref().unwrap().layers[0].color,
                [255, 68, 68, 255]
            );
            let done = egui::pos2(w - 22., 21.);
            phone_gesture(&ctx, &mut app, size, done, done);
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.tab, InspectorTab::LayerActions);
            st.sync_project().unwrap();
            let reopened = EditorState::new(st.project.clone(), None);
            assert_eq!(reopened.layers[0].text, "hello");
            assert_eq!(reopened.layers[0].text_style, st.layers[0].text_style);
            let svg = crate::viewport::export_svg(&reopened).unwrap();
            assert!(svg.contains(r#"font-weight="700" font-style="italic""#));
        }
    }

    #[test]
    fn vector_pad_canvas_drag_and_contours_on_phone_and_tablet() {
        for (w, h) in [(258., 574.), (360., 716.), (1024., 768.)] {
            let size = Vec2::new(w, h);
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Add;
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let group = phone_label(&ctx, &mut app, size, "Draw");
            phone_gesture(&ctx, &mut app, size, group, group);
            let pos = phone_label(&ctx, &mut app, size, "Vector Drawing");
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let st = app.editor.as_ref().unwrap();
            assert!(crate::vector::editing(st), "{size:?}");
            let pad = phone_label(
                &ctx,
                &mut app,
                size,
                if w == 360. {
                    "Swipe here to position next\npoint, then tap here to place it"
                } else {
                    "Swipe to position\nTap to place a point"
                },
            );
            phone_gesture(&ctx, &mut app, size, pad, pad);
            phone_gesture(&ctx, &mut app, size, pad, pad + Vec2::new(46., -24.));
            phone_gesture(&ctx, &mut app, size, pad, pad);
            let st = app.editor.as_ref().unwrap();
            assert_eq!(
                st.layers[0].vector.as_ref().unwrap().contours[0]
                    .points
                    .len(),
                2
            );
            let start = egui::pos2(
                if w > 600. { 380. } else { w / 2. },
                if w > 600. {
                    236.
                } else if w == 360. {
                    216.
                } else {
                    179.
                },
            );
            let bottom = start + Vec2::new(-34., 37.);
            phone_gesture(&ctx, &mut app, size, bottom, bottom);
            let st = app.editor.as_ref().unwrap();
            let before = st.layers[0].vector.as_ref().unwrap().contours.clone();
            assert_eq!(before[0].points.len(), 3);
            let n = st.undo_stack.len();
            phone_gesture(&ctx, &mut app, size, bottom, bottom + Vec2::new(18., -26.));
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.undo_stack.len(), n + 1);
            assert_ne!(st.layers[0].vector.as_ref().unwrap().contours, before);
            st.undo();
            assert_eq!(st.layers[0].vector.as_ref().unwrap().contours, before);
            let add = egui::pos2(if w > 600. { 948. } else { w - 26. }, 21.);
            phone_gesture(&ctx, &mut app, size, add, add);
            let st = app.editor.as_ref().unwrap();
            assert_eq!(
                st.layers[0].vector.as_ref().unwrap().contours.len(),
                2,
                "{size:?}"
            );
        }
    }

    #[test]
    fn narrow_phone_can_tap_last_lighten_option_and_box_blur_key() {
        let size = Vec2::new(258., 574.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render_size(&ctx, &mut app, size, vec![]);
        let st = app.editor.as_mut().unwrap();
        st.tab = InspectorTab::Blending;
        st.blending_open_group = Some("Lighten".into());
        let pos = phone_label(&ctx, &mut app, size, "Linear Dodge");
        assert!(pos.y < size.y - 8.);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        let st = app.editor.as_mut().unwrap();
        assert_eq!(st.layers[0].blend_mode, state::BlendMode::LinearDodge);
        assert!(inspector::add_catalog_effect(st, "boxblur"));
        st.tab = InspectorTab::Effects;
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert_eq!(
            labels.iter().filter(|(text, _)| text == "Strength").count(),
            1
        );
        assert!(
            !labels
                .iter()
                .any(|(text, _)| matches!(text.as_str(), "Iterations" | "Scale" | "Style"))
        );
        // The parameter key now occupies the first of three rail cells.
        let pos = egui::pos2(21., 444.);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        let st = app.editor.as_ref().unwrap();
        assert_eq!(st.layers[0].effects[0].keyframes["strength"][0].frame, 0);
    }

    #[test]
    fn phone_shape_pages_swipe_then_insert_at_the_playhead() {
        let size = Vec2::new(360., 716.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.seek(1.);
        state.tab = InspectorTab::Add;
        state.add_tab = AddSubTab::Shape;
        for _ in 0..2 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        phone_gesture(
            &ctx,
            &mut app,
            size,
            egui::pos2(236., 557.),
            egui::pos2(80., 557.),
        );
        let pos = egui::pos2(92., 664.);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        let st = app.editor.as_mut().unwrap();
        assert_eq!(st.layers[0].shape, "Heart");
        assert_eq!(st.layers[0].start_sec, 1.);
        assert_eq!(st.tab, InspectorTab::LayerActions);
        st.undo();
        assert_eq!(st.layers.len(), 2);
    }

    #[test]
    fn phone_color_key_and_opacity_reopen_independently() {
        let size = Vec2::new(258., 574.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render_size(&ctx, &mut app, size, vec![]);
        for tab in [InspectorTab::ColorFill, InspectorTab::Blending] {
            let state = app.editor.as_mut().unwrap();
            state.tab = tab;
            state.seek(0.);
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = egui::pos2(20., 476.);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let state = app.editor.as_mut().unwrap();
            state.seek(1.);
            if tab == InspectorTab::ColorFill {
                state.layers[0].color = [176, 91, 44, 255];
            } else {
                state.layers[0].opacity = 0.4;
            }
            phone_gesture(&ctx, &mut app, size, pos, pos);
        }
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].color_keyframes.len(), 2);
        assert_eq!(state.layers[0].opacity_keyframes.len(), 2);
        state.sync_project().unwrap();
        let mut reopened = EditorState::new(state.project.clone(), None);
        reopened.seek(0.5);
        assert_eq!(reopened.layers[0].color, [126, 100, 100, 255]);
        assert!((reopened.layers[0].opacity - 0.7).abs() < 0.001);
    }

    #[test]
    fn phone_multi_key_drag_duplicate_delete_and_reopen() {
        use crate::animation::Curve;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(258., 580.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        for t in [0., 1., 2.] {
            state.seek(t);
            state.layers[0].rotation = t * 20.;
            inspector::keyframe(state);
        }
        state.layers[0].transform_keyframes[0].curve = Some(Curve::Hold);
        let history = state.undo_stack.len();
        state.seek(0.);
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let more = egui::pos2(28., 548.);
        phone_gesture(&ctx, &mut app, size, more, more);
        tap(&mut app, "Edit Keyframes");
        tap(&mut app, "0f");
        tap(&mut app, "60f");
        let shift = phone_label(&ctx, &mut app, size, "Drag to shift");
        phone_gesture(&ctx, &mut app, size, shift, shift + Vec2::X * 30.);
        let frames = |app: &MotionApp| {
            app.editor.as_ref().unwrap().layers[0]
                .transform_keyframes
                .iter()
                .map(|k| (k.time_sec * 60.).round() as i64)
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(&app), [5, 65, 120]);
        assert_eq!(app.editor.as_ref().unwrap().undo_stack.len(), history + 1);
        let row = phone_label(&ctx, &mut app, size, "Rectangle 1");
        let at = egui::pos2(133., row.y);
        phone_gesture(&ctx, &mut app, size, at, at + Vec2::X * (size.x / 3.6 / 2.));
        assert_eq!(frames(&app), [35, 95, 120]);
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].start_sec, 0.);
        assert_eq!(state.undo_stack.len(), history + 2);
        state.seek(3.);
        tap(&mut app, "Duplicate here");
        assert_eq!(frames(&app), [35, 95, 120, 180, 240]);
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.undo_stack.len(), history + 3);
        let keys = &state.layers[0].transform_keyframes;
        assert_eq!(keys[3].curve, Some(Curve::Hold));
        assert_eq!(keys[4].rotation, 20.);
        state.sync_project().unwrap();
        let mut reopened = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&state.project).unwrap()).unwrap(),
            None,
        );
        reopened.seek(3.75);
        assert_eq!(reopened.layers[0].rotation, 0.);
        reopened.seek(4.);
        assert_eq!(reopened.layers[0].rotation, 20.);
        tap(&mut app, "Delete");
        assert_eq!(frames(&app), [35, 95, 120]);
        app.editor.as_mut().unwrap().undo();
        assert_eq!(frames(&app), [35, 95, 120, 180, 240]);
        app.editor.as_mut().unwrap().undo();
        assert_eq!(frames(&app), [35, 95, 120]);
        app.editor.as_mut().unwrap().redo();
        assert_eq!(frames(&app), [35, 95, 120, 180, 240]);
    }

    #[test]
    fn key_moves_reject_collisions_and_clip_overflow_without_partial_edits() {
        use crate::{animation::Channel, key_editor::Edit};
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        for (channel, time) in [
            (Channel::X, 0.),
            (Channel::Y, 1.),
            (Channel::X, 1.),
            (Channel::X, 3.),
        ] {
            s.transform_channel = channel;
            s.seek(time);
            inspector::keyframe(s);
        }
        s.key_selection = Some(Default::default());
        s.pick_key(0.);
        s.pick_key(1.);
        let before = s.layers[0].transform_keyframes.clone();
        let history = s.undo_stack.len();
        s.dirty = false;
        for action in [
            Edit::Shift(-1),
            Edit::Shift(120),
            Edit::Shift(661),
            Edit::Duplicate,
        ] {
            s.edit_keys(action);
            assert_eq!(s.layers[0].transform_keyframes, before);
            assert_eq!(s.undo_stack.len(), history);
            assert!(!s.dirty);
        }
        s.edit_keys(Edit::Shift(60));
        assert_eq!(s.undo_stack.len(), history + 1);
        let keys = &s.layers[0].transform_keyframes;
        assert_eq!(
            keys.iter().map(|k| k.time_sec).collect::<Vec<_>>(),
            [1., 1., 2., 3.]
        );
        assert!(keys.contains(&before[1]));
        s.undo();
        assert_eq!(s.layers[0].transform_keyframes, before);
    }

    #[test]
    fn legacy_subframe_keys_snap_only_when_moved_and_respect_trimmed_bounds() {
        use crate::key_editor::Edit;
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        for t in [1., 2.] {
            state.seek(t);
            inspector::keyframe(state);
        }
        let layer = &mut state.layers[0];
        layer.start_sec = 0.004;
        layer.end_sec = 2.996;
        layer.transform_keyframes[0].time_sec = 1.002;
        layer.transform_keyframes[1].time_sec = 2.005;
        let before = layer.transform_keyframes.clone();
        state.key_selection = Some(Default::default());
        state.pick_key(1.002);
        for delta in [-60, 60, 120] {
            state.edit_keys(Edit::Shift(delta));
            assert_eq!(state.layers[0].transform_keyframes, before);
        }
        state.edit_keys(Edit::Shift(1));
        let moved = &state.layers[0].transform_keyframes;
        assert_eq!(moved[0].time_sec, 61. / 60.);
        assert_eq!(moved[1], before[1]);
        state.undo();
        assert_eq!(state.layers[0].transform_keyframes, before);
    }

    #[test]
    fn phone_parameter_jumps_follow_clip_start_without_changing_history() {
        use exomotion_shared::project::{Interpolation, Keyframe};
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(320., 640.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        assert!(inspector::add_catalog_effect(state, "scaleassist"));
        state.tab = InspectorTab::Effects;
        let start = 2.125;
        state.layers[0].start_sec = start;
        let keys = [0, 30, 60]
            .into_iter()
            .map(|frame| Keyframe {
                curve: None,
                frame,
                value: (1. + frame as f32 / 100.).into(),
                interpolation: Interpolation::Linear,
            })
            .collect();
        state.layers[0].effects[0]
            .keyframes
            .insert("scale".into(), keys);
        state.seek(0.);
        state.dirty = false;
        let history = state.undo_stack.len();
        for (label, at) in [
            ("0f ›", 0.),
            ("30f ›", 0.5),
            ("60f ›", 1.),
            ("‹ 30f", 0.5),
            ("‹ 0f", 0.),
        ] {
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = phone_label(&ctx, &mut app, size, label);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.playhead_sec, start + at);
            assert_eq!(state.undo_stack.len(), history);
            assert!(!state.dirty);
        }
    }

    #[test]
    fn phone_curve_clipboard_transfers_only_outgoing_timing() {
        use crate::animation::{Channel, Curve};
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        for channel in [Channel::All, Channel::Rotation] {
            state.transform_channel = channel;
            for time in [0., 1., 2.] {
                state.seek(time);
                state.layers[0].rotation = 40. * time;
                inspector::keyframe(state);
            }
        }
        let curve = Curve::Cubic([0.3, 0., 0.4, 1.]);
        state.layers[0].transform_keyframes[0].curve = Some(curve);
        state.transform_channel = Channel::All;
        state.transform_curve_open = true;
        state.seek(0.3);
        let history = state.undo_stack.len();
        let mut expected = state.layers[0].transform_keyframes.clone();
        let action = |app: &mut MotionApp, label: &str| {
            for _ in 0..3 {
                render_size(&ctx, app, size, vec![]);
            }
            let menu = egui::pos2(26., 709.);
            phone_gesture(&ctx, app, size, menu, menu);
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        action(&mut app, "Copy Curve");
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.curve_clipboard, Some(curve));
        assert_eq!(state.undo_stack.len(), history);
        state.seek(1.25);
        action(&mut app, "Paste Curve");
        expected[2].curve = Some(curve);
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].transform_keyframes, expected);
        state.transform_channel = Channel::Rotation;
        action(&mut app, "Paste to all segments");
        let state = app.editor.as_mut().unwrap();
        let mut pasted = expected.clone();
        pasted[1].curve = Some(curve);
        pasted[3].curve = Some(curve);
        assert_eq!(state.layers[0].transform_keyframes, pasted);
        assert_eq!(state.undo_stack.len(), history + 2);
        state.sync_project().unwrap();
        let reopened = EditorState::new(state.project.clone(), None);
        assert_eq!(reopened.layers[0].transform_keyframes, pasted);
        state.undo();
        assert_eq!(state.layers[0].transform_keyframes, expected);
    }

    #[test]
    fn phone_try_on_layer_previews_then_cancels_or_applies() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 716.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        state.tab = InspectorTab::Browser;
        state.effect_detail = Some("brightnesscontrast".into());
        let history = state.undo_stack.len();
        let tap = |app: &mut MotionApp, label| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        for action in ["Cancel", "Apply"] {
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            tap(&mut app, "Try on layer");
            let until = Instant::now() + std::time::Duration::from_secs(20);
            while !app
                .editor
                .as_ref()
                .unwrap()
                .effect_trial
                .as_ref()
                .is_some_and(|t| t.ready())
            {
                assert!(Instant::now() < until, "no frame comparison");
                render_size(&ctx, &mut app, size, vec![]);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            tap(&mut app, "Before");
            tap(&mut app, "After");
            assert!(
                app.editor
                    .as_ref()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .effects
                    .is_empty()
            );
            tap(&mut app, action);
            let state = app.editor.as_ref().unwrap();
            assert!(state.effect_trial.is_none());
            assert_eq!(
                state.undo_stack.len(),
                history + usize::from(action == "Apply")
            );
            assert_eq!(
                state.selected().unwrap().effects.len(),
                usize::from(action == "Apply")
            );
        }
    }

    #[test]
    fn fx_sheet_selects_presets_without_modifying_the_layer_on_open() {
        for size in [
            Vec2::new(258., 574.),
            Vec2::new(360., 716.),
            Vec2::new(768., 1024.),
            Vec2::new(1024., 768.),
            Vec2::new(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Browser;
            st.effect_browser_category = Some("color".into());
            let history = st.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let tap = |app: &mut MotionApp, point| phone_gesture(&ctx, app, size, point, point);
            let pick = |app: &mut MotionApp, label| {
                let p = phone_label(&ctx, app, size, label);
                tap(app, p);
            };
            pick(&mut app, "Brightness / Contrast");
            let st = app.editor.as_ref().unwrap();
            assert_eq!(
                st.effect_detail.as_deref(),
                Some("brightnesscontrast"),
                "{size:?}"
            );
            assert!(st.selected().unwrap().effects.is_empty());
            pick(&mut app, "Guide");
            assert!(app.editor.as_ref().unwrap().effect_guide);
            pick(&mut app, "Presets");
            let pos = phone_label(&ctx, &mut app, size, "Brighten");
            let right = if crate::mobile::stacked(size) {
                size.x
            } else {
                size.x - 56.
            };
            tap(&mut app, egui::pos2(right - 24., pos.y));
            let st = app.editor.as_ref().unwrap();
            assert!(
                st.project
                    .metadata
                    .contains_key("exoalign.editor.favoritePresets"),
                "{size:?}"
            );
            assert_eq!(st.undo_stack.len(), history);
            pick(&mut app, "Brighten");
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.tab, InspectorTab::Effects);
            assert_eq!(
                st.selected().unwrap().effects[0].parameters["brightness"],
                0.25
            );
            assert_eq!(st.undo_stack.len(), history + 1);
            st.undo();
            assert!(st.selected().unwrap().effects.is_empty());
        }
    }

    #[test]
    fn fx_stage_swipe_rotates_pyramid_without_dragging_the_layer() {
        for size in [Vec2::new(360., 716.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Effects;
            assert!(inspector::add_catalog_effect(st, "pyramid"));
            let pos = st.selected().unwrap().position;
            let history = st.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let center = phone_label(&ctx, &mut app, size, "Swipe to Adjust");
            phone_gesture(&ctx, &mut app, size, center, center + Vec2::new(40., 20.));
            let st = app.editor.as_mut().unwrap();
            let layer = st.selected().unwrap();
            assert_eq!(layer.position, pos);
            let fx = &layer.effects[0];
            assert!(fx.parameters["orientY"].as_f64().unwrap() > 1.);
            assert!(fx.parameters["orientX"].as_f64().unwrap() < -1.);
            assert_eq!(st.undo_stack.len(), history + 1);
            st.undo();
            assert_eq!(
                st.selected().unwrap().effects[0].parameters["orientY"].as_f64(),
                Some(0.)
            );
        }
    }

    #[test]
    fn fx_stage_rulers_scroll_and_open_pyramid_sections() {
        for section in ["Light Source", "Texture Mapping", "Ray Marching"] {
            let size = Vec2::new(360., 716.);
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Effects;
            assert!(inspector::add_catalog_effect(st, "pyramid"));
            let history = st.undo_stack.len();
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let from = egui::pos2(185., 590.);
            phone_gesture(&ctx, &mut app, size, from, from - Vec2::Y * 460.);
            for _ in 0..5 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let pos = phone_label(&ctx, &mut app, size, section);
            phone_gesture(&ctx, &mut app, size, pos, pos);
            for _ in 0..16 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let required = match section {
                "Light Source" => "Specularity",
                "Texture Mapping" => "Mirror",
                _ => "Precision",
            };
            let _ = phone_label(&ctx, &mut app, size, required);
            let st = app.editor.as_ref().unwrap();
            assert_eq!(st.undo_stack.len(), history);
            assert_eq!(
                st.selected().unwrap().effects[0].parameters["orientX"].as_f64(),
                Some(0.)
            );
        }
    }

    fn editor() -> MotionApp {
        let mut project = Project::new(
            "check",
            "Laptop check",
            1920,
            1080,
            FrameRate {
                numerator: 60,
                denominator: 1,
            },
        );
        project.duration_frames = 960;
        let mut state = EditorState::new(project, None);
        state.add_layer(
            LayerKind::Shape,
            "Circle",
            "Circle",
            Color32::from_rgb(140, 110, 199),
        );
        state.add_layer(
            LayerKind::Shape,
            "Rectangle",
            "Rectangle",
            Color32::from_rgb(76, 109, 156),
        );
        state.layers[0].end_sec = 12.0;
        state.layers[1].position = [0.7, 0.6];
        MotionApp {
            editor: Some(state),
            page: ProjectPage::Editor,
            project_name: "Laptop check".into(),
            // Existing gesture/location regressions describe the previous workspace.
            workspace_theme: theme::WorkspaceTheme::Classic,
            ..Default::default()
        }
    }
    fn render(
        ctx: &egui::Context,
        app: &mut MotionApp,
        width: f32,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Rect)> {
        render_size(ctx, app, Vec2::new(width, 800.0), events)
    }
    fn render_size(
        ctx: &egui::Context,
        app: &mut MotionApp,
        size: Vec2,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Rect)> {
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.editor_ui(ui, ctx, 0.016),
        );
        let mut labels = Vec::new();
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let bounds = egui::Rect::from_min_size(t.pos, t.galley.size());
                if bounds.intersects(shape.clip_rect) {
                    labels.push((t.galley.text().to_owned(), bounds));
                }
            }
        }
        let meshes = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
        output.drop_without_applying_deltas();
        assert!(meshes.iter().all(|m| match &m.primitive {
            egui::epaint::Primitive::Mesh(mesh) =>
                mesh.is_valid() && mesh.vertices.iter().all(|v| v.pos.is_finite()),
            _ => true,
        }));
        labels
    }
    #[test]
    #[ignore = "requires an animated Null project XML and EXOMOTION_CACHE_CAPTURE"]
    fn compare_null_on_real_project() {
        let xml = std::fs::read(std::env::var_os("EXOMOTION_NULL_XML").unwrap()).unwrap();
        let dir = std::path::PathBuf::from(std::env::var_os("EXOMOTION_CACHE_CAPTURE").unwrap());
        for (w, h) in [(1200, 680), (360, 800)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w as f32, h as f32);
            let mut app = editor();
            let project = crate::archive::local_xml(&xml).unwrap();
            app.project_name = project.title.clone();
            let mut s = EditorState::new(project, None);
            let id = s
                .layers
                .iter()
                .find(|l| l.kind == LayerKind::Null)
                .unwrap()
                .id
                .clone();
            s.select_layer(Some(id.clone()));
            s.seek(1.);
            s.stage_tools = true;
            s.inspector_open = true;
            app.editor = Some(s);
            let mut textures = exomotion_raster::Textures::default();
            let mut step = |app: &mut MotionApp,
                            compare: egui::Pos2,
                            down: Option<bool>,
                            name: Option<&str>| {
                let events = down
                    .map(|pressed| {
                        vec![
                            egui::Event::PointerMoved(compare),
                            egui::Event::PointerButton {
                                pos: compare,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]
                    })
                    .unwrap_or_default();
                let out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.),
                );
                for (&id, deltas) in &out.textures_delta.set {
                    for delta in deltas {
                        if delta.pos.is_none() {
                            let egui::ImageData::Color(img) = &delta.image;
                            textures.insert(id, img.clone());
                        }
                    }
                }
                let label = |text: &str| {
                    out.shapes.iter().find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == text => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                };
                let button = label("Before")
                    .or_else(|| label("Null ▶"))
                    .unwrap_or_default();
                let Some(name) = name else {
                    out.drop_without_applying_deltas();
                    return (button, None);
                };
                let meshes = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
                out.drop_without_applying_deltas();
                textures.insert(egui::TextureId::default(), ctx.fonts(|f| f.image()).into());
                let mut image = image::RgbaImage::new(w, h);
                exomotion_raster::compose(&mut image, [0, 0, 0, 255], &meshes, &textures).unwrap();
                if !name.is_empty() {
                    image.save(dir.join(format!("{name}-{w}.png"))).unwrap();
                }
                let stage = ctx
                    .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("transform-stage")))
                    .unwrap();
                (
                    button,
                    Some(
                        image::imageops::crop_imm(
                            &image,
                            stage.left().ceil() as u32,
                            stage.top().ceil() as u32,
                            stage.width().floor() as u32 - 1,
                            stage.height().floor() as u32 - 1,
                        )
                        .to_image(),
                    ),
                )
            };
            let origin = egui::Pos2::ZERO;
            step(&mut app, origin, None, None);
            let play = step(&mut app, origin, None, None).0;
            step(&mut app, play, Some(true), None);
            step(&mut app, play, Some(false), None);
            // Exercise isolated artwork separately from the default composition view.
            app.editor.as_mut().unwrap().null_solo = true;
            let compare = step(&mut app, origin, None, None).0;
            let s = app.editor.as_ref().unwrap();
            assert!(!s.playing && s.null_preview && s.playhead_sec == 1.);
            let frame = crate::rig::Frame::preview(s);
            assert!(
                s.layers
                    .iter()
                    .any(|l| frame.includes(l) && l.kind == LayerKind::Text)
            );
            assert!(
                s.layers
                    .iter()
                    .filter(|l| l.binding.is_none())
                    .all(|l| !frame.includes(l))
            );
            let mut capture = |app: &mut MotionApp, name: &str, down: Option<bool>| {
                step(app, compare, down, Some(name)).1.unwrap()
            };
            app.editor.as_mut().unwrap().seek_frame(4);
            let normal = capture(&mut app, "motion", None);
            let before = capture(&mut app, "before", Some(true));
            let restored = capture(&mut app, "released", Some(false));
            assert!(normal == restored, "comparison changed the cached frame");
            assert!(normal != before, "linked typography never moved");
            let s = app.editor.as_mut().unwrap();
            assert_eq!(s.frame(s.playhead_sec), 4);
            assert_eq!(s.selected_layer.as_ref(), Some(&id));
            s.seek_frame(32);
            let later = capture(&mut app, "later", None);
            assert!(normal != later);
            let second = app
                .editor
                .as_ref()
                .unwrap()
                .layers
                .iter()
                .find(|l| l.kind == LayerKind::Null && l.id != id && l.binding.is_none())
                .map(|l| l.id.clone());
            if let Some(other) = second {
                let s = app.editor.as_mut().unwrap();
                s.select_layer(Some(other));
                if s.null_range().is_some_and(|r| r.contains(&32)) {
                    // Let the docked timeline reveal the new selection.
                    capture(&mut app, "", None);
                    let alternate = capture(&mut app, "second", None);
                    assert!(later != alternate, "second Null reused the first preview");
                    let s = app.editor.as_ref().unwrap();
                    assert_eq!(s.frame(s.playhead_sec), 32);
                }
                let s = app.editor.as_mut().unwrap();
                s.select_layer(Some(id.clone()));
                s.seek_frame(32);
                capture(&mut app, "", None);
                assert!(later == capture(&mut app, "first-again", None));
            }
            if w == 1200 && std::env::var_os("EXOMOTION_NULL_FRAMES").is_some() {
                // Capture the actual editor canvas, not the full export renderer.
                let range = app.editor.as_ref().unwrap().null_range().unwrap();
                let frames = dir.join("solo-frames");
                std::fs::create_dir_all(&frames).unwrap();
                let s = app.editor.as_mut().unwrap();
                s.seek_frame(range.start);
                s.toggle_playback();
                for (n, index) in range.take(300).enumerate() {
                    let s = app.editor.as_mut().unwrap();
                    s.advance_playback(index as f32 / s.fps());
                    let frame = capture(&mut app, "", None);
                    frame.save(frames.join(format!("{n:04}.png"))).unwrap();
                }
                app.editor.as_mut().unwrap().seek_frame(32);
            }
            let s = app.editor.as_mut().unwrap();
            s.exit_null_preview();
            let full = capture(&mut app, "full", None);
            assert_ne!(full.get_pixel(8, 8), later.get_pixel(8, 8));
        }
    }

    #[test]
    #[ignore = "requires the personal WebP pack"]
    fn private_browser_and_preview_rails_render_in_both_layouts() {
        check_browser_rails(true);
    }

    #[test]
    fn bundled_browser_and_preview_rails_render_in_both_layouts() {
        check_browser_rails(false);
    }

    fn check_browser_rails(private: bool) {
        for (w, h) in [(360, 800), (1280, 800)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            if private {
                crate::gallery::local::test_pack().install(&ctx);
            }
            let mut app = editor();
            let size = Vec2::new(w as f32, h as f32);
            let mut textures = exomotion_raster::Textures::default();
            let mut render = |app: &mut MotionApp, time: f64, name: &str| {
                let out = ctx.run_ui(
                    egui::RawInput {
                        time: Some(time),
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                for (&id, deltas) in &out.textures_delta.set {
                    for delta in deltas {
                        if delta.pos.is_none() {
                            let egui::ImageData::Color(img) = &delta.image;
                            textures.insert(id, img.clone());
                        }
                    }
                }
                let brushes = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Rect(r) => r
                            .brush
                            .as_ref()
                            .filter(|b| b.uv.width() < 0.3)
                            .map(|b| (b.fill_texture_id, b.uv)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if let Some(dir) =
                    std::env::var_os("EXOMOTION_CACHE_CAPTURE").filter(|_| !name.is_empty())
                {
                    let meshes = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
                    textures.insert(egui::TextureId::default(), ctx.fonts(|f| f.image()).into());
                    let mut image = image::RgbaImage::new(w, h);
                    exomotion_raster::compose(&mut image, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    image
                        .save(std::path::PathBuf::from(dir).join(format!("{name}-{w}.png")))
                        .unwrap();
                }
                out.drop_without_applying_deltas();
                brushes
            };
            app.editor.as_mut().unwrap().stage_tools = true;
            render(&mut app, 0., "");
            render(&mut app, 0.05, "rail");
            app.editor.as_mut().unwrap().tab = InspectorTab::Browser;
            let deadline = Instant::now() + std::time::Duration::from_secs(8);
            while render(&mut app, 0.1, "").len() < 4 {
                assert!(
                    Instant::now() < deadline,
                    "visible WebP sheets did not load"
                );
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            let a = render(&mut app, 0.15, "effects");
            let b = render(&mut app, 0.65, "effects-later");
            assert!(
                a.iter()
                    .any(|(id, uv)| b.iter().any(|(id2, uv2)| id == id2 && uv != uv2))
            );
            if private {
                // Inspect the same Color & Light grid as on the phone. A
                // search for a native-only effect must not draw a stock icon.
                app.editor.as_mut().unwrap().effect_browser_category = Some("color".into());
                let deadline = Instant::now() + std::time::Duration::from_secs(8);
                while render(&mut app, 0.75, "").len() < 2 {
                    assert!(
                        Instant::now() < deadline,
                        "private Color & Light grid stalled at width {w}"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }
                let tiles = render(&mut app, 0.85, "color");
                let later = render(&mut app, 1.35, "color-later");
                assert!(
                    tiles.iter().any(|(id, uv)| later
                        .iter()
                        .any(|(other, rect)| id == other && uv != rect))
                );
                let s = app.editor.as_mut().unwrap();
                s.effect_browser_category = None;
                s.effect_search = "sepia".into();
                assert!(render(&mut app, 1.65, "extra").is_empty());
            }
            if !private {
                app.editor.as_mut().unwrap().effect_detail = Some("chromakey".into());
                let start = render(&mut app, 1., "effect-detail");
                let end = render(&mut app, 1.75, "effect-detail-later");
                // The hero and Standard Settings thumbnail use one texture.
                // The hidden grid must contribute no animated tiles.
                assert_eq!(start.len(), 2, "unexpected preview count at width {w}");
                assert_eq!(end.len(), 2);
                for i in 0..2 {
                    assert_eq!(start[i].0, start[0].0);
                    assert_eq!(end[i].0, start[0].0);
                    assert_ne!(start[i].1, end[i].1);
                }
                assert!(
                    app.editor
                        .as_ref()
                        .unwrap()
                        .selected()
                        .unwrap()
                        .effects
                        .is_empty()
                );
            }
        }
    }

    #[test]
    fn frame_cache_visible_on_phone_and_desktop_rulers() {
        for (w, h) in [(360, 800), (1280, 800)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w as f32, h as f32);
            let mut app = editor();
            app.playback_meter.sample(&ctx, Some(2048));
            let state = app.editor.as_mut().unwrap();
            state.select_layer(None);
            state.inspector_open = false;
            state.dirty = false;
            state.markers.push(0.25);
            let mut textures = exomotion_raster::Textures::default();
            let mut paint = |index| {
                app.editor.as_mut().unwrap().seek_frame(index);
                let out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                for (&id, deltas) in &out.textures_delta.set {
                    for delta in deltas {
                        if delta.pos.is_none() {
                            let egui::ImageData::Color(img) = &delta.image;
                            textures.insert(id, img.clone());
                        }
                    }
                }
                out
            };
            // The middle gap was skipped during playback and must stay blue.
            for index in (0..4).chain(0..18).chain(24..42) {
                paint(index).drop_without_applying_deltas();
            }
            let out = paint(41);
            let meshes = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
            textures.insert(egui::TextureId::default(), ctx.fonts(|f| f.image()).into());
            let mut image = image::RgbaImage::new(w, h);
            exomotion_raster::compose(&mut image, [0, 0, 0, 255], &meshes, &textures).unwrap();
            out.drop_without_applying_deltas();
            if let Some(dir) = std::env::var_os("EXOMOTION_CACHE_CAPTURE") {
                image
                    .save(std::path::PathBuf::from(dir).join(format!("ruler-{w}.png")))
                    .unwrap();
            }
            let green = [54, 214, 114, 255];
            let blue = [77, 119, 171, 255];
            let row = image
                .rows()
                .find(|row| row.clone().filter(|p| p.0 == green).count() >= 12)
                .expect("green preview bar missing");
            let colors: Vec<_> = row.map(|pixel| pixel.0).collect();
            let first = colors.iter().position(|c| *c == green).unwrap();
            let last = colors.iter().rposition(|c| *c == green).unwrap();
            assert!(
                colors[first..last].contains(&blue),
                "missing uncached gap at {w}"
            );
            assert!(
                colors[last..].contains(&blue),
                "uncached extent missing at {w}"
            );
        }
    }

    #[test]
    fn camera_guide_drag_moves_the_lens_and_leaves_artwork_alone() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 716.);
        let mut app = editor();
        let st = app.editor.as_mut().unwrap();
        st.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        let history = st.undo_stack.len();
        let shape = st.layers[1].position;
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let cross = egui::pos2(180., 216.);
        phone_gesture(&ctx, &mut app, size, cross, cross + Vec2::X * 36.);
        let st = app.editor.as_ref().unwrap();
        assert!((st.layers[0].position[0] - 0.6).abs() < 0.001);
        assert_eq!(st.layers[1].position, shape);
        assert_eq!(st.undo_stack.len(), history + 1);
    }

    #[test]
    fn preview_tools_on_phone_tablet_and_desktop() {
        for (w, h) in [
            (258., 574.),
            (360., 716.),
            (768., 1024.),
            (1024., 768.),
            (1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w, h);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            st.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
            st.show_grid = false;
            let history = st.undo_stack.len();
            let selected = st.selected_layer.clone();
            let hint = |labels: &[(String, egui::Rect)]| {
                labels
                    .iter()
                    .any(|(t, _)| t.contains("Active Camera View."))
            };
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let stacked = crate::mobile::stacked(size);
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert_eq!(hint(&labels), stacked, "hint {size:?}");
            assert!(
                labels.iter().any(|(t, _)| t == "100%"),
                "permanent canvas zoom {size:?}"
            );
            if !stacked {
                // Simulate rotating with the preview panel open. The permanent
                // canvas HUD and the existing desktop rail both remain available.
                app.editor.as_mut().unwrap().stage_tools = true;
                let labels = render_size(&ctx, &mut app, size, vec![]);
                let zoom: Vec<_> = labels.iter().filter(|(t, _)| t == "100%").collect();
                assert!(!zoom.is_empty() && zoom.iter().any(|(_, r)| r.center().x < 50.));
                assert!(
                    zoom.iter().any(|(_, r)| r.center().x > 50.),
                    "canvas HUD {size:?}"
                );
                let plus = labels
                    .iter()
                    .find(|(t, r)| t == "+" && r.center().x < 50.)
                    .unwrap()
                    .1
                    .center();
                phone_gesture(&ctx, &mut app, size, plus, plus);
                assert_eq!(
                    app.editor.as_ref().unwrap().zoom_pct,
                    110,
                    "left zoom {size:?}"
                );
                continue;
            }
            let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
            let button = egui::pos2(w * 6.5 / 7., ruler.y - 45.);
            let tap = |app: &mut MotionApp, point| phone_gesture(&ctx, app, size, point, point);
            tap(&mut app, button);
            assert!(app.editor.as_ref().unwrap().stage_tools, "panel {size:?}");
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(!hint(&labels));
            let plus = labels
                .iter()
                .filter(|(t, r)| t == "+" && r.center().x > w * 0.5)
                .max_by(|a, b| a.1.center().x.total_cmp(&b.1.center().x))
                .unwrap()
                .1
                .center();
            tap(&mut app, plus);
            assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 110, "zoom {size:?}");
            let null_button = phone_label(&ctx, &mut app, size, "Null ▶");
            let icon = |index: f32| {
                egui::pos2(plus.x, 42. + (index + 0.5) * ((null_button.y - 42.) / 4.5))
            };
            tap(&mut app, icon(0.));
            assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 100);
            tap(&mut app, icon(1.));
            assert!(app.editor.as_ref().unwrap().show_grid, "grid {size:?}");
            tap(&mut app, icon(3.));
            assert!(app.editor.as_ref().unwrap().camera_view, "camera {size:?}");
            tap(&mut app, button);
            let st = app.editor.as_ref().unwrap();
            assert!(!st.stage_tools && st.camera_view && st.inspector_open);
            assert_eq!(st.selected_layer, selected);
            assert_eq!(st.undo_stack.len(), history);
            tap(&mut app, button);
            tap(&mut app, icon(2.));
            assert!(
                app.editor.as_ref().unwrap().is_multi(),
                "layer stack {size:?}"
            );
        }
    }

    #[test]
    fn phone_layer_actions_close_in_timeline_gaps_without_seeking() {
        for (w, h) in [(258., 578.), (412., 924.), (768., 1024.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let size = Vec2::new(w, h);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            let id = st.selected_layer.clone();
            let history = st.undo_stack.len();
            for right in [true, false] {
                app.editor.as_mut().unwrap().select_layer(id.clone());
                for _ in 0..3 {
                    render_size(&ctx, &mut app, size, vec![]);
                }
                let clock = phone_label(&ctx, &mut app, size, "00:00:00");
                let row = render_size(&ctx, &mut app, size, vec![])
                    .into_iter()
                    .find(|(s, r)| s == "Rectangle 1" && r.center().y > clock.y)
                    .unwrap()
                    .1
                    .center();
                let pos = if right {
                    egui::pos2(w * 0.8, clock.y - 6.)
                } else {
                    egui::pos2((w * 0.18).max(68.), row.y - 9.)
                };
                phone_gesture(&ctx, &mut app, size, pos, pos);
                let st = app.editor.as_ref().unwrap();
                assert_eq!(st.inspector_open, w > 600., "{size:?} {pos:?}");
                assert_eq!(st.undo_stack.len(), history);
                if w <= 600. {
                    assert_eq!(st.playhead_sec, 0.);
                    assert!(st.selected_layer.is_none());
                }
                app.editor.as_mut().unwrap().seek(0.);
            }
        }
    }

    #[test]
    fn phone_layer_actions_keep_ruler_drags_and_tick_taps() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(412., 924.);
        let mut app = editor();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let clock = phone_label(&ctx, &mut app, size, "00:00:00");
        let gap = egui::pos2(330., clock.y - 6.);
        phone_gesture(&ctx, &mut app, size, gap, gap - Vec2::X * 60.);
        let st = app.editor.as_ref().unwrap();
        let t = st.playhead_sec;
        assert!(t > 0. && st.inspector_open);
        let tick = egui::pos2(330., clock.y - 22.);
        phone_gesture(&ctx, &mut app, size, tick, tick);
        let st = app.editor.as_ref().unwrap();
        assert!(st.playhead_sec > t && st.inspector_open);
    }

    #[test]
    fn phone_transform_background_taps_close_only_on_phones() {
        for (w, h) in [(258., 578.), (412., 924.), (768., 1024.)] {
            let size = Vec2::new(w, h);
            let tablet = w > 600.;
            let targets = if w < 300. { 3 } else { 4 };
            for target in 0..targets {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = editor();
                let state = app.editor.as_mut().unwrap();
                state.layers.clear();
                state.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
                let history = state.undo_stack.len();
                state.tab = InspectorTab::Transform;
                for _ in 0..3 {
                    render_size(&ctx, &mut app, size, vec![]);
                }
                let row = phone_label(&ctx, &mut app, size, "Null 1");
                let pos = match target {
                    0 => egui::pos2(w * 0.65, 64.),
                    1 => egui::pos2(w * 0.4, row.y - if w < 300. { 102. } else { 130. }),
                    2 => egui::pos2(w * 0.26, row.y),
                    _ => egui::pos2(w * 0.26, row.y - 20.),
                };
                phone_gesture(&ctx, &mut app, size, pos, pos);
                let labels = render_size(&ctx, &mut app, size, vec![]);
                let state = app.editor.as_ref().unwrap();
                assert_eq!(state.inspector_open, tablet, "{size:?} tap {pos:?}");
                assert_eq!(state.selected_layer.is_some(), tablet);
                assert_eq!(
                    labels.iter().any(|(s, _)| s == "Swipe here to move layer"),
                    tablet
                );
                assert_eq!(state.undo_stack.len(), history);
                assert_eq!(state.playhead_sec, 0.);
            }
        }
    }

    #[test]
    fn phone_transform_background_leaves_controls_and_swipes_alone() {
        let size = Vec2::new(412., 924.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        app.editor.as_mut().unwrap().tab = InspectorTab::Transform;
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let pad = phone_label(&ctx, &mut app, size, "Swipe here to move layer");
        let ruler = phone_label(&ctx, &mut app, size, "00:00:00");
        let scrub = egui::pos2(ruler.x + 40., ruler.y);
        phone_gesture(&ctx, &mut app, size, scrub, scrub);
        let st = app.editor.as_ref().unwrap();
        assert!(st.inspector_open && st.playhead_sec > 0.);
        let margin = egui::pos2(160., 78.);
        let tools = egui::pos2(size.x * 6.5 / 7., ruler.y - 45.);
        for (a, b) in [
            (margin, margin + Vec2::X * 60.),
            (pad, pad + Vec2::X * 35.),
            (tools, tools),
        ] {
            phone_gesture(&ctx, &mut app, size, a, b);
            let st = app.editor.as_ref().unwrap();
            assert!(st.inspector_open);
            assert_eq!(st.tab, InspectorTab::Transform);
        }
        let st = app.editor.as_ref().unwrap();
        assert!(st.stage_tools);
        assert_ne!(st.layers[0].position, [0.5, 0.5]);
    }

    #[test]
    fn portrait_transform_keeps_playback_and_selected_track_above_the_pad() {
        for (w, h) in [
            (258., 580.),
            (320., 640.),
            (390., 844.),
            (768., 1024.),
            (1024., 768.),
            (1440., 900.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let size = Vec2::new(w, h);
            render_size(&ctx, &mut app, size, vec![]);
            let state = app.editor.as_mut().unwrap();
            state.tab = InspectorTab::Transform;
            let time = state.timecode();
            let selected = state.selected().unwrap().name.clone();
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let labels = render_size(&ctx, &mut app, size, vec![]);
            let find = |text: &str| {
                labels
                    .iter()
                    .find(|(s, _)| s == text)
                    .unwrap_or_else(|| panic!("{size:?} {text} in {labels:?}"))
                    .1
            };
            let pad = find("Swipe here to move layer");
            if h > w {
                let clock = find(&time);
                assert!((clock.center().x - w / 2.).abs() < 2.);
                let track = find(&selected);
                assert!(clock.bottom() <= track.top() && track.bottom() < pad.top());
                assert!(pad.left() > 0. && pad.right() < w && pad.bottom() < h);
                assert!(!labels.iter().any(|(s, _)| s == "Done"));
            } else {
                assert!(pad.center().x > w - 365.);
            }
        }
    }

    #[test]
    fn last_track_stays_visible_when_rotating_back_to_a_small_phone() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.project.width = state.project.height;
        for _ in 0..17 {
            state.add_layer(LayerKind::Shape, "Foreground", "Circle", Color32::WHITE);
        }
        let bottom = state.layers.last_mut().unwrap();
        bottom.name = "Background".into();
        let id = bottom.id.clone();
        state.select_layer(Some(id));
        for (w, h) in [
            (390., 844.),
            (360., 740.),
            (667., 375.),
            (1024., 768.),
            (1440., 900.),
            (768., 1024.),
            (320., 640.),
            (258., 580.),
        ] {
            let size = Vec2::new(w, h);
            render_size(&ctx, &mut app, size, vec![]);
            app.editor.as_mut().unwrap().tab = InspectorTab::Transform;
            for _ in 0..2 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(
                labels.iter().any(|(text, _)| text == "Background"),
                "{size:?} {labels:?}"
            );
        }
    }

    #[test]
    fn effect_studio_full_page_and_discard_protection() {
        for size in [Vec2::new(360., 780.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            app.editor.as_mut().unwrap().tab = InspectorTab::Browser;
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let create = phone_label(&ctx, &mut app, size, "+ Create");
            phone_gesture(&ctx, &mut app, size, create, create);
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(
                labels
                    .iter()
                    .any(|(s, r)| s == "Effect Studio" && r.top() < 60.),
                "{size:?} {labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|(s, _)| s == "Effect Browser" || s == "FEATURED"),
                "Browser should not remain behind Studio"
            );
            let shader = phone_label(&ctx, &mut app, size, "Shader");
            phone_gesture(&ctx, &mut app, size, shader, shader);
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(
                labels.iter().any(|(s, _)| s == "Shader source"),
                "{labels:?}"
            );
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(
                labels
                    .iter()
                    .any(|(s, _)| s == "Discard unsaved source changes?"),
                "{labels:?}"
            );
            let discard = phone_label(&ctx, &mut app, size, "Discard & back");
            phone_gesture(&ctx, &mut app, size, discard, discard);
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(
                labels.iter().any(|(s, _)| s == "Effect Browser"),
                "{labels:?}"
            );
            assert_eq!(app.editor.as_ref().unwrap().tab, InspectorTab::Browser);
        }
    }

    #[test]
    fn effects_library_tabs_filter_actual_native_browser() {
        for size in [Vec2::new(360., 780.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            render_size(&ctx, &mut app, size, vec![]);
            app.editor.as_mut().unwrap().tab = InspectorTab::Browser;
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            for (tab, create, featured) in [("My effects", true, false), ("Built-in", false, true)]
            {
                let p = phone_label(&ctx, &mut app, size, tab);
                phone_gesture(&ctx, &mut app, size, p, p);
                let labels = render_size(&ctx, &mut app, size, vec![]);
                assert_eq!(
                    labels.iter().any(|(label, _)| label == "+ Create"),
                    create,
                    "{size:?} {tab}: {labels:?}"
                );
                assert_eq!(
                    labels.iter().any(|(label, _)| label == "FEATURED"),
                    featured,
                    "{size:?} {tab}: {labels:?}"
                );
            }
        }
    }

    #[test]
    fn phone_effect_search_and_back_keep_the_selected_layer() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(320., 640.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        let selected = state.selected_layer.clone();
        state.tab = InspectorTab::Browser;
        state.effect_search = "chroma key".into();
        render_size(&ctx, &mut app, size, vec![]);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(labels.iter().any(|(s, _)| s == "RESULTS (2)"), "{labels:?}");
        assert!(labels.iter().any(|(s, _)| s == "Chroma Key"));
        for tab in [InspectorTab::Effects, InspectorTab::LayerActions] {
            let pos = egui::pos2(21., 21.);
            for pressed in [true, false] {
                render_size(
                    &ctx,
                    &mut app,
                    size,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            render_size(&ctx, &mut app, size, vec![]);
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.selected_layer, selected);
            assert_eq!(state.tab, tab);
        }
    }

    #[test]
    fn phone_curve_audio_switches_family_and_persists() {
        use crate::animation::Motion;
        use crate::state::ScalarKeyframe;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        render_size(&ctx, &mut app, size, vec![]);
        let s = app.editor.as_mut().unwrap();
        s.tab = InspectorTab::Audio;
        s.audio_curve_open = true;
        s.selected_mut().unwrap().volume_keyframes = [(0., 0.), (1., 100.), (2., 50.)]
            .map(|(time_sec, value)| ScalarKeyframe {
                time_sec,
                value,
                curve: None,
            })
            .to_vec();
        s.seek(0.4);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(
            !labels
                .iter()
                .any(|(t, _)| matches!(t.as_str(), "All" | "Rot" | "Skew" | "Volume Curve"))
        );
        for (y, name, mode) in [
            (610., "Bounce", Motion::Bounce),
            (700., "Steps · 4", Motion::Steps),
        ] {
            let pt = egui::pos2(330., y);
            phone_gesture(&ctx, &mut app, size, pt, pt);
            phone_label(&ctx, &mut app, size, name);
            let k = &app
                .editor
                .as_ref()
                .unwrap()
                .selected()
                .unwrap()
                .volume_keyframes;
            assert_eq!(k[0].curve, Some(mode.curve()));
            assert_eq!(k[1].curve, None);
        }
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.selected().unwrap().volume, 25.);
        s.sync_project().unwrap();
        let loaded = EditorState::new(s.project.clone(), None);
        assert_eq!(
            loaded.layers[0].volume_keyframes[0].curve,
            Some(Motion::Steps.curve())
        );
        s.undo();
        assert_eq!(
            s.selected().unwrap().volume_keyframes[0].curve,
            Some(Motion::Bounce.curve())
        );
    }

    #[test]
    #[ignore = "Set EXO_DEMO_OUTPUT to render the native easing panels"]
    fn curve_screenshots() {
        use crate::animation::{Curve, Motion};
        use crate::state::ScalarKeyframe;
        let out = std::path::PathBuf::from(std::env::var_os("EXO_DEMO_OUTPUT").unwrap());
        std::fs::create_dir_all(&out).unwrap();
        for (name, curve, tab) in [
            (
                "transform",
                Curve::Cubic([0.25, 0.25, 0.75, 0.75]),
                InspectorTab::Transform,
            ),
            ("audio", Motion::Bounce.curve(), InspectorTab::Audio),
            ("speed", Motion::Steps.curve(), InspectorTab::Speed),
            ("studio", Motion::Bounce.curve(), InspectorTab::Transform),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let s = app.editor.as_mut().unwrap();
            if name == "studio" {
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/roblox/Lookout.rbxl");
                let (label, model) = crate::spatial::load(&[path]).unwrap();
                crate::spatial::open_import(s, label, model);
                s.studio.as_mut().unwrap().sample_curve(curve);
            } else {
                if tab == InspectorTab::Transform {
                    for t in [0., 1.] {
                        s.seek(t);
                        s.selected_mut().unwrap().rotation = 50. * t;
                        inspector::keyframe(s);
                    }
                    s.selected_mut().unwrap().transform_keyframes[0].curve = Some(curve);
                } else {
                    use base64::{Engine, engine::general_purpose::STANDARD};
                    let url = format!(
                        "data:video/mp4;base64,{}",
                        STANDARD.encode(include_bytes!("server/tests/silent.mp4"))
                    );
                    crate::media::Asset::from_url("Recording", &url)
                        .unwrap()
                        .insert(&ctx, s)
                        .unwrap();
                    crate::audio::extract(s).unwrap();
                    let l = s.selected_mut().unwrap();
                    assert!(crate::audio::is_audio(l));
                    let (start, end, list) = if tab == InspectorTab::Audio {
                        (0., 100., &mut l.volume_keyframes)
                    } else {
                        (1., 2., &mut l.speed_keyframes)
                    };
                    *list = [(0., start), (0.4, end)]
                        .map(|(time_sec, value)| ScalarKeyframe {
                            time_sec,
                            value,
                            curve: Some(curve),
                        })
                        .to_vec();
                }
                app.inspector_selection = s.selected_layer.clone();
                s.tab = tab;
                inspector::open_curve(s);
                s.seek(if tab == InspectorTab::Transform {
                    0.7
                } else {
                    0.28
                });
            }
            let size = Vec2::new(360., 740.);
            let frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| app.editor_ui(ui, &ctx, 0.016),
            );
            let title = match name {
                "audio" | "studio" => "Bounce",
                "speed" => "Steps · 4",
                _ => "Cubic Bézier",
            };
            assert!(
                frame
                    .shapes
                    .iter()
                    .any(|p| matches!(&p.shape,egui::Shape::Text(t) if t.galley.text()==title)),
                "missing {title} in {name}"
            );
            let mut textures = std::collections::HashMap::new();
            for (&id, deltas) in &frame.textures_delta.set {
                let egui::ImageData::Color(image) = &deltas[0].image;
                textures.insert(id, image.clone());
            }
            let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
            let mut pixels = image::RgbaImage::new(360, 740);
            exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures).unwrap();
            frame.drop_without_applying_deltas();
            pixels.save(out.join(format!("{name}.png"))).unwrap();
        }
    }

    #[test]
    fn phone_curve_drag_changes_one_segment_and_undo_restores_it() {
        use crate::animation::Curve;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        render_size(&ctx, &mut app, size, vec![]);
        let state = app.editor.as_mut().unwrap();
        for t in [0., 1., 2.] {
            state.seek(t);
            inspector::keyframe(state);
        }
        let initial = Curve::Cubic([0.45, 0., 0.55, 1.]);
        state.selected_mut().unwrap().transform_keyframes[0].curve = Some(initial);
        state.seek(0.4);
        state.transform_curve_open = true;
        let history = state.undo_stack.len();
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let start = egui::pos2(144., 694.);
        let end = egui::pos2(112., 611.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        for i in 1..=4 {
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::PointerMoved(start.lerp(end, i as f32 / 4.))],
            );
        }
        render_size(&ctx, &mut app, size, vec![button(end, false)]);
        let state = app.editor.as_mut().unwrap();
        let keys = &state.selected().unwrap().transform_keyframes;
        assert!(matches!(keys[0].curve,Some(Curve::Cubic([x,y,_,_])) if x<0.32 && y>0.35));
        assert_eq!(keys[1].curve, None);
        assert_eq!(state.undo_stack.len(), history + 1);
        state.undo();
        assert_eq!(
            state.selected().unwrap().transform_keyframes[0].curve,
            Some(initial)
        );
    }

    #[test]
    fn dedicated_position_does_not_overwrite_combined_key() {
        use crate::animation::Channel;
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.layers[0].position = [0.3, 0.4];
        inspector::keyframe(s);
        s.transform_channel = Channel::X;
        inspector::keyframe(s);
        s.layers[0].position = [0.75, 0.25];
        s.layers[0].update_pose_keys(0., 0.01);
        s.seek(0.);
        assert_eq!(s.layers[0].position, [0.75, 0.25]);
        inspector::keyframe(s);
        s.seek(0.);
        assert_eq!(s.layers[0].position, [0.3, 0.25]);
        s.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
        assert_eq!(s.transform_channel, Channel::All);
    }

    #[test]
    #[ignore = "Use EXO_MODELS and EXO_DEMO_OUTPUT to render 3D scene screenshots"]
    fn studio_draft_screenshots() {
        let root = std::path::PathBuf::from(std::env::var_os("EXO_MODELS").unwrap());
        let out = std::path::PathBuf::from(std::env::var_os("EXO_DEMO_OUTPUT").unwrap());
        std::fs::create_dir_all(&out).unwrap();
        let project = std::env::var_os("EXO_STUDIO_SAMPLE")
            .map(|zip| crate::archive::read(&std::fs::read(zip).unwrap()).unwrap());
        let sample = project
            .is_none()
            .then(|| crate::spatial::load(&[root.join("Matched-ExoBot/ExoBot.blend")]).unwrap());
        for (width, height) in [
            (360, 740),
            (320, 568),
            (390, 664),
            (518, 790),
            (740, 360),
            (1280, 800),
        ] {
            let ctx = egui::Context::default();
            if width < 760 {
                ctx.set_os(egui::os::OperatingSystem::Android);
            }
            if width == 518 || width == 320 || width == 390 {
                theme::apply_light(&ctx);
            } else {
                theme::apply(&ctx);
            }
            let mut app = editor();
            if let Some(project) = &project {
                let mut state = EditorState::new(project.clone(), None);
                let id = state
                    .layers
                    .iter()
                    .find(|l| l.model.is_some())
                    .unwrap()
                    .id
                    .clone();
                state.select_layer(Some(id));
                state.seek_frame(55);
                crate::spatial::edit(&mut state);
                app.editor = Some(state);
            } else if let Some((name, model)) = &sample {
                crate::spatial::open_import(
                    app.editor.as_mut().unwrap(),
                    name.clone(),
                    model.clone(),
                );
            }
            let size = Vec2::new(width as f32, height as f32);
            if let Some(part) = std::env::var("EXO_STUDIO_PART")
                .ok()
                .filter(|_| width < 760)
            {
                app.editor
                    .as_mut()
                    .unwrap()
                    .studio
                    .as_mut()
                    .unwrap()
                    .focus_sample(&part);
            }
            if width < 760 {
                app.editor
                    .as_mut()
                    .unwrap()
                    .studio
                    .as_mut()
                    .unwrap()
                    .set_sample_folded(std::env::var_os("EXO_FOLDED").is_some());
            }
            if std::env::var_os("EXO_TRACKS").is_some() {
                app.editor
                    .as_mut()
                    .unwrap()
                    .studio
                    .as_mut()
                    .unwrap()
                    .toggle_tracks();
            }
            let frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| app.editor_ui(ui, &ctx, 0.016),
            );
            let mut textures = std::collections::HashMap::new();
            for (&id, deltas) in &frame.textures_delta.set {
                let egui::ImageData::Color(image) = &deltas[0].image;
                textures.insert(id, image.clone());
            }
            let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
            let mut pixels = image::RgbaImage::new(width, height);
            exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures).unwrap();
            frame.drop_without_applying_deltas();
            pixels
                .save(out.join(format!("studio-{width}.png")))
                .unwrap();
        }
    }

    #[test]
    fn installed_template_packs_insert_native_media_and_model_on_phone() {
        let Some(source) =
            std::env::var_os("EXOMOTION_LOOSE_FIXTURE_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        crate::server::with_temporary_library(|| {
            let (id, requests) = crate::server::seed_resource_pack(&source).unwrap();
            assert_eq!(
                requests.len(),
                75,
                "four starter files, index and every indexed resource"
            );
            assert!(crate::server::template_cached_media_open(&id, "../outside.png").is_err());
            assert!(
                crate::server::template_cached_media_open(
                    &id,
                    "characters/previews/neutral_bases.jpg"
                )
                .is_ok()
            );
            let (name, bytes) = crate::server::template_cached_media_open(
                &id,
                "worlds/textures/Cafe_Cream_Plaster_base.png",
            )
            .unwrap();
            assert_eq!(name, "Cafe_Cream_Plaster_base.png");
            assert!(image::load_from_memory(&bytes).is_ok());
            let ctx = egui::Context::default();
            ctx.set_os(egui::os::OperatingSystem::Android);
            theme::apply(&ctx);
            let size = Vec2::new(390., 820.);
            let mut app = editor();
            let st = app.editor.as_mut().unwrap();
            st.tab = InspectorTab::Add;
            st.add_tab = state::AddSubTab::Shape;
            st.inspector_open = true;
            app.inspector_selection = st.selected_layer.clone();
            let count = st.layers.len();
            let tap = |app: &mut MotionApp, label: &str| {
                let p = phone_label(&ctx, app, size, label);
                phone_gesture(&ctx, app, size, p, p);
            };
            let wait_label = |app: &mut MotionApp, label: &str| {
                for _ in 0..240 {
                    if render_size(&ctx, app, size, vec![])
                        .iter()
                        .any(|(s, _)| s == label)
                    {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let actual = render_size(&ctx, app, size, vec![]);
                panic!("Resource label not reached: {label}; rendered labels: {actual:?}");
            };
            let search = |app: &mut MotionApp, text: &str| {
                tap(app, "Search resources…");
                render_size(&ctx, app, size, vec![egui::Event::Text(text.to_owned())]);
                render_size(&ctx, app, size, vec![]);
            };
            let capture = |app: &mut MotionApp, name: &str, min_previews: usize, size: Vec2| {
                let Some(out) =
                    std::env::var_os("EXO_RESOURCE_SCREENSHOTS").map(std::path::PathBuf::from)
                else {
                    return;
                };
                std::fs::create_dir_all(&out).unwrap();
                app.editor
                    .as_mut()
                    .unwrap()
                    .media_browser
                    .clear_pack_previews_for_capture();
                std::thread::sleep(std::time::Duration::from_millis(100));
                let capture_ctx = egui::Context::default();
                if size.x < 760. {
                    capture_ctx.set_os(egui::os::OperatingSystem::Android);
                }
                theme::apply(&capture_ctx);
                let mut textures = std::collections::HashMap::<
                    egui::TextureId,
                    std::sync::Arc<egui::ColorImage>,
                >::new();
                let mut captured = false;
                for _ in 0..200 {
                    let frame = capture_ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ui| app.editor_ui(ui, &capture_ctx, 0.016),
                    );
                    for (&id, deltas) in &frame.textures_delta.set {
                        for delta in deltas {
                            let egui::ImageData::Color(im) = &delta.image;
                            if let Some([x, y]) = delta.pos {
                                if let Some(dest) = textures.get_mut(&id) {
                                    let dest = std::sync::Arc::make_mut(dest);
                                    for j in 0..im.height() {
                                        for i in 0..im.width() {
                                            dest[(x + i, y + j)] = im[(i, j)];
                                        }
                                    }
                                }
                            } else {
                                textures.insert(id, im.clone());
                            }
                        }
                    }
                    if app
                        .editor
                        .as_ref()
                        .unwrap()
                        .media_browser
                        .pack_preview_count()
                        >= min_previews
                    {
                        let meshes =
                            capture_ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                        let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                        exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                            .unwrap();
                        pixels.save(out.join(name)).unwrap();
                        captured = true;
                    }
                    frame.drop_without_applying_deltas();
                    if captured {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                assert!(captured, "Not enough real preview thumbnails for {name}");
                app.editor
                    .as_mut()
                    .unwrap()
                    .media_browser
                    .clear_pack_previews_for_capture();
            };
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            tap(&mut app, "Packs");
            // Opening the native shelf automatically enumerates completed local packs.
            wait_label(&mut app, "Open pack");
            capture(&mut app, "gallery-polished-packs.png", 1, size);
            tap(&mut app, "Open pack");
            wait_label(&mut app, "Images");
            tap(&mut app, "Images");
            wait_label(&mut app, "Dressed Examples");
            capture(&mut app, "gallery-polished-2d.png", 5, size);
            tap(&mut app, "List");
            wait_label(&mut app, "Dressed Examples");
            capture(&mut app, "gallery-polished-list.png", 5, size);
            tap(&mut app, "Grid");
            search(&mut app, "Cafe_Cream_Plaster_base");
            wait_label(&mut app, "Add media");
            assert!(
                !render_size(&ctx, &mut app, size, vec![])
                    .iter()
                    .any(|(s, _)| s.contains("Download & add"))
            );
            tap(&mut app, "Add media");
            for _ in 0..240 {
                render_size(&ctx, &mut app, size, vec![]);
                if app.editor.as_ref().unwrap().layers.len() > count {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let st = app.editor.as_mut().unwrap();
            assert_eq!(st.layers.len(), count + 1);
            assert!(
                st.layers
                    .iter()
                    .any(|l| l.name == "Cafe_Cream_Plaster_base.png")
            );
            let count = st.layers.len();
            crate::spatial::open_import(st, "New scene".into(), crate::spatial::Model::default());
            tap(&mut app, "+ Add");
            tap(&mut app, "Template Packs");
            // Opening the native shelf automatically enumerates completed local packs.
            wait_label(&mut app, "Open pack");
            tap(&mut app, "Open pack");
            wait_label(&mut app, "Props");
            tap(&mut app, "Props");
            wait_label(&mut app, "Chair");
            capture(&mut app, "gallery-polished-3d.png", 5, size);
            tap(&mut app, "Characters");
            wait_label(&mut app, "Bob Hair");
            capture(
                &mut app,
                "gallery-polished-desktop.png",
                7,
                Vec2::new(1280., 800.),
            );
            tap(&mut app, "Props");
            search(&mut app, "notebook.glb");
            wait_label(&mut app, "Add model");
            tap(&mut app, "Add model");
            for _ in 0..240 {
                render_size(&ctx, &mut app, size, vec![]);
                if !app.editor.as_ref().unwrap().media_browser.busy() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            wait_label(&mut app, "Done");
            tap(&mut app, "Done");
            let st = app.editor.as_ref().unwrap();
            assert_eq!(st.layers.len(), count + 1);
            let model = st.layers.iter().find_map(|l| l.model.as_ref()).unwrap();
            assert!(
                crate::spatial::bridge::stats(model)["triangles"]
                    .as_u64()
                    .unwrap()
                    > 0
            );
        });
    }

    fn discard_studio(ctx: &egui::Context, app: &mut MotionApp, size: Vec2, empty: bool) {
        if !empty {
            let pos = phone_label(ctx, app, size, "Tools");
            phone_gesture(ctx, app, size, pos, pos);
        }
        for label in ["Discard draft…", "Discard changes"] {
            let pos = phone_label(ctx, app, size, label);
            phone_gesture(ctx, app, size, pos, pos);
        }
        render_size(ctx, app, size, vec![]);
    }

    #[test]
    fn preview_quality_3d_studio_and_rotation_share_preference() {
        use crate::playback::Quality;
        for size in [Vec2::new(360., 740.), Vec2::new(1280., 820.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            app.preview_mode = Quality::Half;
            let state = app.editor.as_mut().unwrap();
            let n = state.undo_stack.len();
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/roblox/Lookout.rbxl");
            let (name, model) = crate::spatial::load(&[file]).unwrap();
            crate::spatial::open_import(state, name, model);
            render_size(&ctx, &mut app, size, vec![]);
            let tap = |app: &mut MotionApp, label: &str| {
                let p = phone_label(&ctx, app, size, label);
                assert!(p.x < size.x && p.y < size.y, "{label} {p:?}");
                phone_gesture(&ctx, app, size, p, p);
                render_size(&ctx, app, size, vec![]);
            };
            tap(&mut app, "3D · Auto");
            tap(&mut app, "¼ · 25%");
            assert_eq!(app.preview_3d_mode, Quality::Quarter);
            discard_studio(&ctx, &mut app, size, false);
            let state = app.editor.as_mut().unwrap();
            state.tab = InspectorTab::Transform;
            state.inspector_open = true;
            state.transform_subtab = crate::state::TransformSubTab::Rotation;
            state.orbit_open = true;
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            tap(&mut app, "3D · ¼");
            tap(&mut app, "Full · 100%");
            assert_eq!(app.preview_3d_mode, Quality::Full);
            assert_eq!(app.preview_mode, Quality::Half);
            assert_eq!(app.editor.as_ref().unwrap().undo_stack.len(), n);
        }
    }

    #[test]
    fn studio_draft_phone_toolbar_reclaims_track_space_without_changing_the_pose() {
        for size in [
            Vec2::new(320., 568.),
            Vec2::new(390., 664.),
            Vec2::new(740., 360.),
        ] {
            let ctx = egui::Context::default();
            ctx.set_os(egui::os::OperatingSystem::Android);
            theme::apply_light(&ctx);
            let mut app = editor();
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/roblox/Lookout.rbxl");
            let (name, model) = crate::spatial::load(&[file]).unwrap();
            crate::spatial::open_import(app.editor.as_mut().unwrap(), name, model);
            let tap = |app: &mut MotionApp, label: &str| {
                let p = phone_label(&ctx, app, size, label);
                assert!(p.x < size.x && p.y < size.y, "{label} {p:?}");
                phone_gesture(&ctx, app, size, p, p);
            };
            render_size(&ctx, &mut app, size, vec![]);
            tap(&mut app, "Move");
            tap(&mut app, "Rotate");
            tap(&mut app, "Type");
            tap(&mut app, "4");
            tap(&mut app, "5");
            tap(&mut app, "Apply");
            phone_label(&ctx, &mut app, size, "45.00°");
            let y = phone_label(&ctx, &mut app, size, "Rotate").y;
            let pos = egui::pos2(size.x - 26., y);
            let before = phone_label(&ctx, &mut app, size, "00:00:00");
            phone_gesture(&ctx, &mut app, size, pos, pos);
            let folded = phone_label(&ctx, &mut app, size, "00:00:00");
            assert!(
                before.y - folded.y >= 40.,
                "fold on {size:?} {before:?} {folded:?}"
            );
            assert!(
                !render_size(&ctx, &mut app, size, vec![])
                    .iter()
                    .any(|(t, _)| t == "Type")
            );
            phone_gesture(&ctx, &mut app, size, pos, pos);
            phone_label(&ctx, &mut app, size, "45.00°");
            let more = pos - Vec2::X * 44.;
            phone_gesture(&ctx, &mut app, size, more, more);
            tap(&mut app, "Hide object");
            phone_gesture(&ctx, &mut app, size, more, more);
            tap(&mut app, "Show object");
            tap(&mut app, "‹ Back");
            assert!(app.editor.as_ref().unwrap().studio.is_none());
        }
    }

    #[test]
    fn studio_phone_my_models_has_room_to_save() {
        let size = Vec2::new(360., 740.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.tab = InspectorTab::Add;
        s.inspector_open = true;
        app.inspector_open = true;
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "3D");
        tap(&mut app, "3D Character");
        tap(&mut app, "Tools");
        tap(&mut app, "My Models");
        for _ in 0..60 {
            if render_size(&ctx, &mut app, size, vec![])
                .iter()
                .any(|(label, _)| label == "Save")
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        tap(&mut app, "Save");
        for size in [size, Vec2::new(320., 568.)] {
            for label in [
                "Save model and animation",
                "Save to My Models",
                "Save file",
                "Close",
            ] {
                let pos = phone_label(&ctx, &mut app, size, label);
                assert!(
                    pos.x > 10. && pos.x < size.x - 10. && pos.y < size.y - 12.,
                    "{label}: {pos:?}"
                );
            }
        }
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "Close");
        phone_label(&ctx, &mut app, size, "Undo");
    }

    #[test]
    fn studio_camera_switch_and_directions() {
        let size = Vec2::new(360., 710.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply_light(&ctx);
        let mut app = editor();
        app.editor.as_mut().unwrap().studio =
            Some(Box::new(crate::spatial::Studio::camera_example(false)));
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            assert!(pos.x < size.x && pos.y < size.y);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        tap(&mut app, "Right");
        tap(&mut app, "Up");
        let xy = "X +0.025      Y -0.025";
        phone_label(&ctx, &mut app, size, xy);
        tap(&mut app, "Main View");
        phone_label(&ctx, &mut app, size, "Drag to orbit scene");
        let start = egui::pos2(205., 194.);
        phone_gesture(&ctx, &mut app, size, start, start + Vec2::new(33., 16.));
        tap(&mut app, "Camera View");
        phone_label(&ctx, &mut app, size, "Drag to move camera");
        phone_label(&ctx, &mut app, size, xy);
        tap(&mut app, "Undo");
        phone_label(&ctx, &mut app, size, "X +0.025      Y +0.000");
        tap(&mut app, "Redo");
        tap(&mut app, "Down");
        tap(&mut app, "Left");
        phone_label(&ctx, &mut app, size, "X +0.000      Y +0.000");
    }

    #[test]
    fn studio_frame_preset_resizes_only_on_done_and_undo_restores_project() {
        let size = Vec2::new(360., 710.);
        let ctx = egui::Context::default();
        theme::apply_light(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        let old = [state.project.width, state.project.height];
        state.studio = Some(Box::new(crate::spatial::Studio::camera_example(false)));
        for label in ["1:1", "9:16", "Done"] {
            let state = app.editor.as_ref().unwrap();
            assert_eq!(old, [state.project.width, state.project.height]);
            render_size(&ctx, &mut app, size, vec![]);
            let pos = phone_label(&ctx, &mut app, size, label);
            phone_gesture(&ctx, &mut app, size, pos, pos);
        }
        let state = app.editor.as_mut().unwrap();
        assert_eq!([1080, 1920], [state.project.width, state.project.height]);
        assert_eq!(state.selected().unwrap().scale, [1., 1.]);
        state.undo();
        assert_eq!(old, [state.project.width, state.project.height]);
    }

    #[test]
    fn studio_phone_fly_sensitivity_presets() {
        let size = Vec2::new(320., 568.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply_light(&ctx);
        let mut app = editor();
        app.editor.as_mut().unwrap().studio =
            Some(Box::new(crate::spatial::Studio::fly_example(true)));
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            assert!(pos.x < size.x && pos.y < size.y);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        tap(&mut app, "Controls");
        phone_label(&ctx, &mut app, size, "Swipe sensitivity");
        for (name, pct) in [("Fast", 150), ("Fine", 25), ("Smooth", 60)] {
            tap(&mut app, name);
            let settings = serde_json::to_value(app.fly_controls).unwrap();
            assert_eq!(settings["sensitivity_pct"], pct);
        }
    }

    #[test]
    fn studio_phone_fly_set_cancel_undo() {
        let size = Vec2::new(360., 710.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply_light(&ctx);
        let mut app = editor();
        app.editor.as_mut().unwrap().studio =
            Some(Box::new(crate::spatial::Studio::camera_example(false)));
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            assert!(pos.x < size.x && pos.y < size.y);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        for label in [
            "Fly",
            "Top",
            "‹ Back",
            "Undo",
            "Redo",
            "Fly",
            "Top",
            "Set camera",
            "Undo",
            "Fly",
            "Controls",
            "Discard flight pose",
        ] {
            tap(&mut app, label);
        }
        let current = app.editor.as_ref().unwrap().studio.as_ref().unwrap();
        if current.test_fly_eye().is_none() {
            tap(&mut app, "Fly");
        }
        let eye = |app: &MotionApp| {
            app.editor
                .as_ref()
                .unwrap()
                .studio
                .as_ref()
                .unwrap()
                .test_fly_eye()
                .unwrap()
        };
        // If egui still has a menu open, dismiss it with the same outside tap
        // a phone user makes before using the directional pads.
        if egui::Popup::is_any_open(&ctx) {
            let outside = egui::pos2(size.x * 0.5, size.y * 0.5);
            phone_gesture(&ctx, &mut app, size, outside, outside);
        }
        let before = eye(&app);
        let pos = phone_label(&ctx, &mut app, size, "D");
        phone_gesture_after_hold(&ctx, &mut app, size, pos, pos, 0.25);
        assert_ne!(
            eye(&app),
            before,
            "the right travel pad must move the native camera eye"
        );
    }

    #[test]
    fn studio_camera_view_layouts() {
        for (width, height) in [(360, 710), (320, 568), (740, 360), (1240, 800)] {
            for (main, flying) in [(false, false), (true, false), (false, true)] {
                let ctx = egui::Context::default();
                if width < 760 {
                    ctx.set_os(egui::os::OperatingSystem::Android);
                }
                theme::apply_light(&ctx);
                let mut app = editor();
                app.editor.as_mut().unwrap().studio = Some(Box::new(if flying {
                    crate::spatial::Studio::fly_example(width < 760)
                } else {
                    crate::spatial::Studio::camera_example(main)
                }));
                let size = Vec2::new(width as f32, height as f32);
                let frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                if let Some(dir) = std::env::var_os("EXO_CAMERA_OUTPUT") {
                    let mut textures = std::collections::HashMap::new();
                    for (&id, deltas) in &frame.textures_delta.set {
                        let egui::ImageData::Color(image) = &deltas[0].image;
                        textures.insert(id, image.clone());
                    }
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(width, height);
                    exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    let name = if flying {
                        "fly"
                    } else if main {
                        "main"
                    } else {
                        "camera"
                    };
                    pixels
                        .save(std::path::PathBuf::from(dir).join(format!("{name}-{width}.png")))
                        .unwrap();
                }
                frame.drop_without_applying_deltas();
                if flying {
                    for label in ["‹ Back", "Controls", "Top", "Set camera"] {
                        let pos = phone_label(&ctx, &mut app, size, label);
                        assert!(pos.x < size.x && pos.y < size.y, "{label} on {width}");
                    }
                    continue;
                }
                for label in ["Main View", "Camera View", "Left", "Up", "Down", "Right"] {
                    let pos = phone_label(&ctx, &mut app, size, label);
                    assert!(pos.x < size.x && pos.y < size.y, "{label} on {width}");
                }
            }
        }
    }

    #[test]
    fn studio_phone_camera_swipe_type_and_undo() {
        let size = Vec2::new(360., 740.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.tab = InspectorTab::Add;
        s.inspector_open = true;
        app.inspector_open = true;
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "3D");
        tap(&mut app, "3D Character");
        tap(&mut app, "Camera");
        tap(&mut app, "Aim");
        phone_label(&ctx, &mut app, size, "Drag to aim camera");
        let point = egui::pos2(160., 230.);
        phone_gesture(&ctx, &mut app, size, point, point + Vec2::new(80., 40.));
        phone_label(&ctx, &mut app, size, "48.0°");
        phone_label(&ctx, &mut app, size, "-26.0°");
        tap(&mut app, "Undo");
        phone_label(&ctx, &mut app, size, "28.0°");
        tap(&mut app, "Lens");
        let mid = phone_label(&ctx, &mut app, size, "Swipe Lens");
        phone_gesture(&ctx, &mut app, size, mid, mid - Vec2::X * 80.);
        phone_label(&ctx, &mut app, size, "-20.0%");
        tap(&mut app, "Type");
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        for key in ["5", "0", "±", "Apply"] {
            tap(&mut app, key);
        }
        phone_label(&ctx, &mut app, size, "-50.0%");
        tap(&mut app, "Undo");
        phone_label(&ctx, &mut app, size, "-20.0%");
        tap(&mut app, "Redo");
        tap(&mut app, "Done");
        assert_eq!(
            app.editor.as_ref().unwrap().selected().unwrap().orbit[2],
            -50.
        );
    }

    #[test]
    fn studio_phone_long_press_group_and_edit_appearance_without_committing() {
        let size = Vec2::new(360., 800.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        let before = s.layers.len();
        s.tab = InspectorTab::Add;
        s.inspector_open = true;
        app.inspector_open = true;
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "3D");
        tap(&mut app, "3D Character");
        let pos = phone_label(&ctx, &mut app, size, "Head");
        phone_gesture_after_hold(&ctx, &mut app, size, pos, pos, 0.6);
        phone_label(&ctx, &mut app, size, "1 selected");
        tap(&mut app, "Arm L");
        phone_label(&ctx, &mut app, size, "2 selected");
        tap(&mut app, "Group");
        phone_label(&ctx, &mut app, size, "Group 1");
        let outside = render_size(&ctx, &mut app, size, vec![]);
        assert!(
            !outside
                .iter()
                .any(|(t, _)| matches!(t.as_str(), "Head" | "Arm L"))
        );
        phone_label(&ctx, &mut app, size, "Visor");
        tap(&mut app, "Edit Group");
        phone_label(&ctx, &mut app, size, "Head");
        phone_label(&ctx, &mut app, size, "Arm L");
        let inside = render_size(&ctx, &mut app, size, vec![]);
        assert!(
            !inside.iter().any(|(t, _)| matches!(
                t.as_str(),
                "Visor" | "Body" | "Camera" | "Arm R" | "Leg L"
            ))
        );
        tap(&mut app, "Back");
        phone_label(&ctx, &mut app, size, "Group 1");
        tap(&mut app, "Tools");
        tap(&mut app, "Blending & Opacity");
        let percent = phone_label(&ctx, &mut app, size, "100%");
        let pos = egui::pos2(183., percent.y);
        phone_gesture(&ctx, &mut app, size, pos, pos);
        tap(&mut app, "Back to 3D");
        assert_eq!(app.editor.as_ref().unwrap().layers.len(), before);
        tap(&mut app, "Tools");
        tap(&mut app, "Color & Fill");
        tap(&mut app, "Back to 3D");
        tap(&mut app, "Done");
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.layers.len(), before + 1);
        let opacity = s.selected().unwrap().opacity;
        assert!(opacity > 0.1 && opacity < 0.9, "opacity {opacity}");
        crate::spatial::edit(s);
        tap(&mut app, "Tools");
        tap(&mut app, "Select parts");
        tap(&mut app, "All");
        phone_label(&ctx, &mut app, size, "6 selected");
        tap(&mut app, "Group");
        discard_studio(&ctx, &mut app, size, false);
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.selected().unwrap().opacity, opacity);
        crate::spatial::edit(s);
        assert!(
            !render_size(&ctx, &mut app, size, vec![])
                .iter()
                .any(|(name, _)| name == "Group 2")
        );
    }

    #[test]
    fn studio_phone_scrub_extrude_and_revert() {
        let size = Vec2::new(360., 568.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply_light(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.tab = InspectorTab::Add;
        s.inspector_open = true;
        app.inspector_open = true;
        let tap = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, p, p);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "3D");
        tap(&mut app, "3D Character");
        let body = phone_label(&ctx, &mut app, size, "Body");
        let p = egui::pos2(285., body.y);
        phone_gesture(&ctx, &mut app, size, p, p - Vec2::X * 75.);
        assert!(
            !render_size(&ctx, &mut app, size, vec![])
                .iter()
                .any(|(t, _)| t == "00:00:00")
        );
        let timeline = |app: &MotionApp| {
            app.editor
                .as_ref()
                .unwrap()
                .studio
                .as_ref()
                .unwrap()
                .timeline_state()
        };
        let (frame, zoom) = timeline(&app);
        use egui::{Event, TouchPhase};
        for (phase, span) in [
            (TouchPhase::Start, 20.),
            (TouchPhase::Move, 44.),
            (TouchPhase::End, 44.),
        ] {
            let events = [-1., 1.]
                .into_iter()
                .enumerate()
                .map(|(i, dir)| Event::Touch {
                    device_id: egui::TouchDeviceId(1),
                    id: egui::TouchId(i as u64),
                    phase,
                    pos: p + Vec2::X * (span * dir),
                    force: None,
                })
                .collect();
            render_size(&ctx, &mut app, size, events);
        }
        assert!(timeline(&app).1 > 1.5 * zoom);
        assert_eq!(timeline(&app).0, frame);
        tap(&mut app, "+ Add");
        tap(&mut app, "Shapes & Draw");
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        tap(&mut app, "Star");
        tap(&mut app, "Extrude");
        let selected = |app: &mut MotionApp| {
            render_size(&ctx, app, size, vec![])
                .iter()
                .any(|(t, _)| t.contains("Sketch"))
        };
        assert!(selected(&mut app));
        tap(&mut app, "Undo");
        assert!(!selected(&mut app));
        tap(&mut app, "Redo");
        assert!(selected(&mut app));
        tap(&mut app, "Tools");
        tap(&mut app, "Effects");
        assert!(app.editor.as_ref().unwrap().studio.is_some());
        phone_label(&ctx, &mut app, size, "Effects");
        tap(&mut app, "Back to 3D");
        tap(&mut app, "Done");
        let s = app.editor.as_ref().unwrap();
        assert!(s.studio.is_none());
        assert!(s.selected().unwrap().model.is_some());
    }

    #[test]
    fn studio_draft_mobile_scrolls_labels_curves_and_keys_without_seeking() {
        let size = Vec2::new(360., 568.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply_light(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.tab = InspectorTab::Add;
        s.inspector_open = true;
        app.inspector_open = true;
        let tap = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, p, p);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "3D");
        tap(&mut app, "3D Character");
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(!labels.iter().any(|(t, _)| t == "Type" || t == "Rotate"));
        let clock = phone_label(&ctx, &mut app, size, "00:00:00");
        let key = egui::pos2(286., clock.y);
        phone_gesture(&ctx, &mut app, size, key, key);
        let body = phone_label(&ctx, &mut app, size, "Body");
        let diamond = egui::pos2(137., body.y);
        phone_gesture(
            &ctx,
            &mut app,
            size,
            diamond,
            diamond + Vec2::new(11., -85.),
        );
        phone_label(&ctx, &mut app, size, "Leg R");
        phone_label(&ctx, &mut app, size, "00:00:00");
        let reset = |app: &mut MotionApp| {
            let arm = phone_label(&ctx, app, size, "Arm L");
            let p = egui::pos2(260., arm.y);
            phone_gesture(&ctx, app, size, p, p + Vec2::new(2., 95.));
            for _ in 0..12 {
                render_size(&ctx, app, size, vec![]);
            }
            phone_label(&ctx, app, size, "Body");
        };
        reset(&mut app);
        let arm = phone_label(&ctx, &mut app, size, "Arm L");
        phone_gesture(&ctx, &mut app, size, arm, arm - Vec2::Y * 88.);
        phone_label(&ctx, &mut app, size, "Leg R");
        reset(&mut app);
        phone_label(&ctx, &mut app, size, "1   Body");
        phone_label(&ctx, &mut app, size, "00:00:00");
        let diamond = egui::pos2(137., phone_label(&ctx, &mut app, size, "Body").y);
        phone_gesture(&ctx, &mut app, size, diamond, diamond + Vec2::new(55., 1.));
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(
            labels
                .iter()
                .any(|(t, _)| t.len() == 8 && t.starts_with("00:") && t != "00:00:00")
        );
    }

    #[test]
    fn studio_draft_swipe_step_and_exact_input() {
        for size in [
            Vec2::new(320., 568.),
            Vec2::new(740., 360.),
            Vec2::new(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/roblox/Lookout.rbxl");
            let (name, model) = crate::spatial::load(&[file]).unwrap();
            crate::spatial::open_import(app.editor.as_mut().unwrap(), name, model);
            let tap = |app: &mut MotionApp, label: &str| {
                let pos = phone_label(&ctx, app, size, label);
                assert!(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains(pos),
                    "{size:?} {label} {pos:?}"
                );
                phone_gesture(&ctx, app, size, pos, pos);
            };
            let key = |key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            render_size(&ctx, &mut app, size, vec![]);
            if is_mobile_layout(size.x) {
                let y = phone_label(&ctx, &mut app, size, "Move").y;
                let arrow = egui::pos2(size.x - 26., y);
                phone_gesture(&ctx, &mut app, size, arrow, arrow);
            }
            tap(&mut app, "Type");
            for text in ["0", ".", "2", "5", "±", "Apply"] {
                tap(&mut app, text);
            }
            phone_label(&ctx, &mut app, size, "-0.250");
            tap(&mut app, "XY");
            let pos = phone_label(&ctx, &mut app, size, "Swipe to move X / Y");
            phone_gesture(&ctx, &mut app, size, pos, pos + Vec2::new(35., -16.));
            phone_label(&ctx, &mut app, size, "-0.215");
            phone_label(&ctx, &mut app, size, "-0.016");
            tap(&mut app, "XY");
            if is_mobile_layout(size.x) {
                tap(&mut app, "Move");
            }
            tap(&mut app, "Rotate");
            tap(&mut app, "Type");
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Text("-37.5".into()), key(egui::Key::Enter)],
            );
            phone_label(&ctx, &mut app, size, "-37.50°");
            let row = phone_label(&ctx, &mut app, size, "Swipe X");
            let inc = render_size(&ctx, &mut app, size, vec![])
                .into_iter()
                .find(|(s, r)| s == "+" && (r.center().y - row.y).abs() < 5.)
                .unwrap()
                .1
                .center();
            phone_gesture(&ctx, &mut app, size, inc, inc);
            phone_label(&ctx, &mut app, size, "-36.50°");
            if is_mobile_layout(size.x) {
                tap(&mut app, "Rotate");
            }
            tap(&mut app, "Scale");
            tap(&mut app, "Type");
            render_size(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Text("12".into()), key(egui::Key::Enter)],
            );
            phone_label(&ctx, &mut app, size, "Scale X");
            render_size(&ctx, &mut app, size, vec![key(egui::Key::BrowserBack)]);
            phone_label(&ctx, &mut app, size, "1.000");
            assert!(app.editor.as_ref().unwrap().studio.is_some());
        }
    }

    #[test]
    fn studio_draft_track_filters_zoom_and_precision_scrub() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(360., 740.);
        let mut app = editor();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/roblox/Lookout.rbxl");
        let (name, model) = crate::spatial::load(&[file]).unwrap();
        crate::spatial::open_import(app.editor.as_mut().unwrap(), name, model);
        let tap = |app: &mut MotionApp, text: &str| {
            let pos = phone_label(&ctx, app, size, text);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "All");
        tap(&mut app, "Selected track");
        tap(&mut app, "Solo");
        tap(&mut app, "Expand timeline");
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(!labels.iter().any(|(s, _)| s == "Rotate"));
        let clock = phone_label(&ctx, &mut app, size, "00:00:00");
        phone_gesture(&ctx, &mut app, size, clock, clock + Vec2::new(40., 0.));
        phone_label(&ctx, &mut app, size, "00:00:10");
        let diamond = egui::pos2(286., clock.y);
        phone_gesture(&ctx, &mut app, size, diamond, diamond);
        tap(&mut app, "Solo");
        tap(&mut app, "Animated tracks");
        let filter = phone_label(&ctx, &mut app, size, "Motion");
        let plus = egui::pos2(113., filter.y);
        phone_gesture(&ctx, &mut app, size, plus, plus);
        assert!(
            render_size(&ctx, &mut app, size, vec![])
                .iter()
                .any(|(text, _)| text == "2s")
        );
        tap(&mut app, "Motion");
        tap(&mut app, "Restore timeline");
        tap(&mut app, "Move");
        tap(&mut app, "Rotate");
        phone_label(&ctx, &mut app, size, "Rotate");
        tap(&mut app, "Done");
        assert!(app.editor.as_ref().unwrap().studio.is_none());
    }

    #[test]
    fn studio_phone_long_press_delete_one_or_many_and_undo() {
        let size = Vec2::new(360., 800.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.tab = InspectorTab::Add;
        s.inspector_open = true;
        app.inspector_open = true;
        let tap = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, p, p);
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "3D");
        tap(&mut app, "3D Character");
        for multi in [false, true] {
            let p = phone_label(&ctx, &mut app, size, "Head");
            phone_gesture_after_hold(&ctx, &mut app, size, p, p, 0.6);
            phone_label(&ctx, &mut app, size, "1 selected");
            if multi {
                tap(&mut app, "Arm L");
                phone_label(&ctx, &mut app, size, "2 selected");
            }
            let group = phone_label(&ctx, &mut app, size, "Group");
            let trash = group - Vec2::new(57., 0.);
            phone_gesture(&ctx, &mut app, size, trash, trash);
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(!labels.iter().any(|(t, _)| t == "Head"));
            assert_eq!(labels.iter().any(|(t, _)| t == "Arm L"), !multi);
            phone_label(&ctx, &mut app, size, "Visor");
            tap(&mut app, "Undo");
            phone_label(&ctx, &mut app, size, "Head");
            phone_label(&ctx, &mut app, size, "Arm L");
        }
    }

    #[test]
    fn studio_phone_delete_last_media_undo_redo_and_commit() {
        let size = Vec2::new(360., 710.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        let before = s.layers.len();
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 8, image::Rgba([0, 180, 210, 255]))
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let media = crate::media::Asset::read("Portrait", buf.into_inner()).unwrap();
        crate::spatial::open_import(
            s,
            "Portrait".into(),
            crate::spatial::Model::picture(media, 0.),
        );
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            assert!(pos.x < size.x && pos.y < size.y);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        tap(&mut app, "Delete");
        phone_label(&ctx, &mut app, size, "Empty scene");
        tap(&mut app, "Undo");
        phone_label(&ctx, &mut app, size, "Portrait");
        tap(&mut app, "Redo");
        phone_label(&ctx, &mut app, size, "Empty scene");
        tap(&mut app, "Undo");
        tap(&mut app, "Done");
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.layers.len(), before + 1);
        let id = s.selected().unwrap().id.clone();
        crate::spatial::edit(s);
        tap(&mut app, "Delete");
        discard_studio(&ctx, &mut app, size, true);
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.selected().unwrap().id, id);
        crate::spatial::edit(s);
        tap(&mut app, "Delete");
        tap(&mut app, "Delete scene layer");
        let s = app.editor.as_mut().unwrap();
        assert!(s.studio.is_none());
        assert_eq!(s.layers.len(), before);
        assert!(!s.layers.iter().any(|l| l.id == id));
        s.undo();
        assert!(s.layers.iter().any(|l| l.id == id));
    }

    #[test]
    fn studio_phone_media_timing_and_beat_taps() {
        let size = Vec2::new(360., 740.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.seek_frame(0);
        let beat = 8. / s.fps();
        let next_label = s.frame_code(8);
        s.markers.clear();
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let plane = |start| {
            crate::spatial::Model::picture(
                crate::media::Asset::read("Card", buf.get_ref().clone()).unwrap(),
                start,
            )
        };
        crate::spatial::open_import(s, "Card".into(), plane(0.));
        // Empty ruler keeps single-frame stepping on phones.
        let initial = phone_label(&ctx, &mut app, size, "00:00:00");
        let step = egui::pos2(142., initial.y);
        phone_gesture(&ctx, &mut app, size, step, step);
        phone_label(&ctx, &mut app, size, "00:00:01");
        discard_studio(&ctx, &mut app, size, false);
        let s = app.editor.as_mut().unwrap();
        s.markers = vec![beat];
        crate::spatial::open_import(s, "Card".into(), plane(0.));
        let tap = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, p, p);
            p
        };
        let time = tap(&mut app, "00:00:00");
        let next = egui::pos2(142., time.y);
        phone_gesture(&ctx, &mut app, size, next, next);
        tap(&mut app, &next_label);
        crate::spatial::open_import(app.editor.as_mut().unwrap(), "Card".into(), plane(beat));
        tap(&mut app, "Done");
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.markers, vec![0.]);
        let model = s.selected().unwrap().model.as_ref().unwrap();
        let starts: Vec<_> = model.surfaces().map(|(_, m)| m.start).collect();
        assert_eq!(starts, vec![0., beat]);
        crate::spatial::edit(s);
        tap(&mut app, &next_label);
        discard_studio(&ctx, &mut app, size, false);
        assert_eq!(app.editor.as_ref().unwrap().markers, vec![0.]);
    }

    #[test]
    fn studio_draft_motion_controls_commit_and_cancel() {
        let size = Vec2::new(360., 740.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.markers.clear();
        s.seek_frame(0);
        let count = s.layers.len();
        // With a beat at the start and none later, Next lands on the last frame.
        let last_label = s.frame_code(s.frame(s.duration_sec) - 1);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/roblox/Lookout.rbxl");
        let (name, m) = crate::spatial::load(&[path]).unwrap();
        crate::spatial::open_import(s, name, m);
        let tap = |app: &mut MotionApp, p: egui::Pos2| {
            phone_gesture(&ctx, app, size, p, p);
        };
        let named = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            tap(app, p);
        };
        let time = phone_label(&ctx, &mut app, size, "00:00:00");
        tap(&mut app, egui::pos2(246., time.y));
        named(&mut app, "Camera");
        named(&mut app, "Reset camera");
        let time = phone_label(&ctx, &mut app, size, "00:00:00");
        tap(&mut app, egui::pos2(286., time.y));
        tap(&mut app, egui::pos2(142., time.y));
        phone_label(&ctx, &mut app, size, &last_label);
        tap(&mut app, egui::pos2(286., time.y));
        tap(&mut app, egui::pos2(325., time.y));
        let label = phone_label(&ctx, &mut app, size, "Cubic Bézier");
        tap(&mut app, egui::pos2(270., label.y - 20.));
        tap(&mut app, egui::pos2(32., label.y - 237.));
        named(&mut app, "Done");
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.markers, vec![0.]);
        assert_eq!(s.layers.len(), count + 1);
        let keys = &s.selected().unwrap().transform_keyframes;
        assert_eq!(keys.len(), 2);
        assert_eq!(
            keys[0].curve,
            Some(crate::animation::Curve::Cubic([0.42, 0., 0.58, 1.]))
        );
        crate::spatial::edit(s);
        let time = phone_label(&ctx, &mut app, size, &last_label);
        tap(&mut app, egui::pos2(246., time.y));
        discard_studio(&ctx, &mut app, size, false);
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.markers, vec![0.]);
        s.undo();
        assert_eq!(s.layers.len(), count);
        assert!(s.markers.is_empty());
        s.redo();
        assert_eq!(s.layers.len(), count + 1);
        assert_eq!(s.markers, vec![0.]);
    }

    fn open_phone_object_settings(ctx: &egui::Context, app: &mut MotionApp, size: Vec2) {
        let y = phone_label(ctx, app, size, "Move").y;
        let pos = egui::pos2(size.x - 70., y);
        phone_gesture(ctx, app, size, pos, pos);
    }

    #[test]
    fn studio_toolbar_and_android_back_save_existing_layer_and_fly_camera() {
        let size = Vec2::new(360., 740.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        let count = s.layers.len();
        let before = s.undo_stack.len();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/roblox/Lookout.rbxl");
        let (name, model) = crate::spatial::load(&[path]).unwrap();
        crate::spatial::open_import(s, name, model);
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        tap(&mut app, "‹ Back");
        let s = app.editor.as_mut().unwrap();
        assert!(s.studio.is_none());
        assert_eq!(s.layers.len(), count + 1);
        assert_eq!(s.undo_stack.len(), before + 1);
        let id = s.selected().unwrap().id.clone();
        crate::spatial::edit(s);
        tap(&mut app, "Camera");
        tap(&mut app, "Fly");
        tap(&mut app, "Top");
        // First system Back applies the actual free camera, then Studio
        // toolbar Back commits that camera to the existing timeline layer.
        let key = |pressed| egui::Event::Key {
            key: egui::Key::BrowserBack,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(&ctx, &mut app, size, vec![key(true)]);
        render_size(&ctx, &mut app, size, vec![key(false)]);
        phone_label(&ctx, &mut app, size, "Fly");
        tap(&mut app, "‹ Back");
        let s = app.editor.as_mut().unwrap();
        assert!(s.studio.is_none());
        assert_eq!(s.layers.len(), count + 1);
        assert_eq!(s.selected().unwrap().id, id);
        assert_eq!(s.selected().unwrap().orbit[0], -90.);
        assert_eq!(s.undo_stack.len(), before + 2);
        s.sync_project().unwrap();
        let zip = crate::archive::zip(&s.project).unwrap();
        let reopened = EditorState::new(crate::archive::read(&zip).unwrap(), None);
        assert_eq!(reopened.layers[0].id, id);
        assert_eq!(reopened.layers[0].orbit[0], -90.);
        crate::spatial::edit(s);
        render_size(&ctx, &mut app, size, vec![key(true)]);
        render_size(&ctx, &mut app, size, vec![key(false)]);
        let s = app.editor.as_mut().unwrap();
        assert!(s.studio.is_none());
        assert_eq!(s.layers.len(), count + 1);
        assert_eq!(s.selected().unwrap().id, id);
    }

    #[test]
    fn studio_draft_roblox_on_phone_and_desktop() {
        for size in [Vec2::new(360., 740.), Vec2::new(1280., 820.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let state = app.editor.as_mut().unwrap();
            let n = state.layers.len();
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/roblox/Lookout.rbxl");
            let (name, model) = crate::spatial::load(&[file]).unwrap();
            crate::spatial::open_import(state, name, model);
            render_size(&ctx, &mut app, size, vec![]);
            let tap = |app: &mut MotionApp, label: &str| {
                let p = phone_label(&ctx, app, size, label);
                assert!(p.x < size.x && p.y < size.y, "{label} {p:?}");
                phone_gesture(&ctx, app, size, p, p);
                render_size(&ctx, app, size, vec![]);
            };
            tap(&mut app, "Done");
            let state = app.editor.as_mut().unwrap();
            assert_eq!(state.layers.len(), n + 1);
            assert_eq!(state.selected().unwrap().name, "Lookout 1");
            crate::spatial::edit(state);
            render_size(&ctx, &mut app, size, vec![]);
            if is_mobile_layout(size.x) {
                open_phone_object_settings(&ctx, &mut app, size);
                tap(&mut app, "Hide object");
            } else {
                tap(&mut app, "Hide");
            }
            tap(&mut app, "Done");
            let state = app.editor.as_mut().unwrap();
            assert!(state.studio.is_none());
            state.undo();
            assert_eq!(state.layers.len(), n + 1);
            state.undo();
            assert_eq!(state.layers.len(), n);
        }
    }

    #[test]
    fn studio_draft_on_phone_and_desktop() {
        for size in [Vec2::new(360., 740.), Vec2::new(1280., 820.)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            let state = app.editor.as_mut().unwrap();
            let n = state.layers.len();
            state.tab = crate::state::InspectorTab::Add;
            state.inspector_open = true;
            app.inspector_open = true;
            let tap = |app: &mut MotionApp, label: &str| {
                let p = phone_label(&ctx, app, size, label);
                assert!(p.x < size.x && p.y < size.y, "{label} {p:?}");
                phone_gesture(&ctx, app, size, p, p);
                render_size(&ctx, app, size, vec![]);
            };
            render_size(&ctx, &mut app, size, vec![]);
            tap(&mut app, "3D");
            tap(&mut app, "3D Text");
            assert!(app.editor.as_ref().unwrap().studio.is_some());
            discard_studio(&ctx, &mut app, size, false);
            assert_eq!(app.editor.as_ref().unwrap().layers.len(), n);
            if size.x < 500. {
                tap(&mut app, "3D Character");
                tap(&mut app, "1   Body");
                tap(&mut app, "4   Arm L");
                phone_label(&ctx, &mut app, size, "4   Arm L");
                tap(&mut app, "Focus");
                let labels = render_size(&ctx, &mut app, size, vec![]);
                assert!(
                    labels
                        .iter()
                        .any(|(text, _)| text.ends_with('%') && text != "100%")
                );
                open_phone_object_settings(&ctx, &mut app, size);
                phone_label(&ctx, &mut app, size, "Rotation pivot");
                tap(&mut app, "Reset transform");
                discard_studio(&ctx, &mut app, size, false);
                assert_eq!(app.editor.as_ref().unwrap().layers.len(), n);
            }
            tap(&mut app, "3D Scene");
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(labels.iter().any(|(t, _)| t == "Empty scene"));
            assert!(!labels.iter().any(|(t, _)| t == "Cube" || t == "Delete"));
            tap(&mut app, "Done");
            assert_eq!(app.editor.as_ref().unwrap().layers.len(), n);
            tap(&mut app, "+ Add");
            tap(&mut app, "Cube");
            phone_label(&ctx, &mut app, size, "Cube");
            tap(&mut app, "Undo");
            phone_label(&ctx, &mut app, size, "Empty scene");
            tap(&mut app, "Redo");
            tap(&mut app, "Delete");
            phone_label(&ctx, &mut app, size, "Empty scene");
            tap(&mut app, "Undo");
            if is_mobile_layout(size.x) {
                tap(&mut app, "Move");
            }
            tap(&mut app, "Rotate");
            tap(&mut app, "Done");
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.layers.len(), n + 1);
            assert!(state.selected().unwrap().model.is_some());
            tap(&mut app, "Edit 3D scene");
            if is_mobile_layout(size.x) {
                open_phone_object_settings(&ctx, &mut app, size);
                tap(&mut app, "Hide object");
            } else {
                tap(&mut app, "Hide");
            }
            discard_studio(&ctx, &mut app, size, false);
            let state = app.editor.as_mut().unwrap();
            assert!(state.studio.is_none());
            state.undo();
            assert_eq!(state.layers.len(), n);
        }
    }

    #[test]
    fn phone_add_object_and_create_parent_by_touch() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let size = Vec2::new(360., 740.);
        let tap = |app: &mut MotionApp, pos: egui::Pos2| {
            for pressed in [true, false] {
                render_size(
                    &ctx,
                    app,
                    size,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            render_size(&ctx, app, size, vec![]);
        };
        let find = |app: &mut MotionApp, name: &str| {
            let labels = render_size(&ctx, app, size, vec![]);
            labels
                .iter()
                .find(|(text, _)| text == name)
                .unwrap_or_else(|| panic!("missing {name} in {labels:?}"))
                .1
                .center()
        };
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, egui::pos2(21., 21.));
        assert!(!app.editor.as_ref().unwrap().inspector_open);
        tap(&mut app, egui::pos2(324., 704.));
        let object = find(&mut app, "Object");
        tap(&mut app, object);
        let null = find(&mut app, "Null");
        tap(&mut app, null);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.selected().unwrap().kind, LayerKind::Null);
        assert_eq!(state.tab, InspectorTab::Transform);
        tap(&mut app, egui::pos2(size.x - 22., 21.));
        let child = find(&mut app, "Circle 1");
        tap(&mut app, child);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(
            state.layers[2].binding.as_ref().unwrap().parent_id.as_ref(),
            state.selected_layer.as_ref()
        );
        let second = find(&mut app, "Rectangle 1");
        tap(&mut app, second);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(
            state.layers[1].binding.as_ref().unwrap().parent_id.as_ref(),
            state.selected_layer.as_ref()
        );
        let parent = find(&mut app, "Parent layer");
        tap(&mut app, parent);
        let new = find(&mut app, "+ New Null parent");
        tap(&mut app, new);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.layers.len(), 4);
        assert_eq!(
            state.layers[1].binding.as_ref().unwrap().parent_id.as_ref(),
            state.selected_layer.as_ref()
        );
    }

    fn click(ctx: &egui::Context, app: &mut MotionApp, pos: egui::Pos2) {
        let pointer = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            ctx,
            app,
            1280.0,
            vec![egui::Event::PointerMoved(pos), pointer(true)],
        );
        render(ctx, app, 1280.0, vec![pointer(false)]);
        render(ctx, app, 1280.0, vec![]);
    }
    fn drag(ctx: &egui::Context, app: &mut MotionApp, start: egui::Pos2, end: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(
            ctx,
            app,
            1280.,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        for step in 1..=4 {
            render(
                ctx,
                app,
                1280.,
                vec![egui::Event::PointerMoved(start.lerp(end, step as f32 / 4.))],
            );
        }
        render(ctx, app, 1280., vec![button(end, false)]);
    }

    #[test]
    fn shortcuts_control_the_editor_and_null_depth_pad() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let press = |app: &mut MotionApp, key, modifiers| {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                modifiers,
                pressed,
                repeat: false,
            };
            render(&ctx, app, 1280., vec![event(true), event(false)]);
        };
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        render(&ctx, &mut app, 1280., vec![]);
        press(&mut app, Key::F1, Modifiers::NONE);
        render(&ctx, &mut app, 1280., vec![]);
        let labels = render(&ctx, &mut app, 1280., vec![]);
        assert!(labels.iter().any(|(txt, _)| txt == "Keyboard shortcuts"));
        press(&mut app, Key::Space, Modifiers::NONE);
        assert!(!app.editor.as_ref().unwrap().playing);
        press(&mut app, Key::F1, Modifiers::NONE);
        render(&ctx, &mut app, 1280., vec![]);
        press(&mut app, Key::M, Modifiers::SHIFT);
        assert!(app.editor.as_ref().unwrap().is_multi());
        press(&mut app, Key::A, ctrl | Modifiers::SHIFT);
        assert_eq!(app.editor.as_ref().unwrap().selected_ids.len(), 2);
        press(&mut app, Key::N, ctrl | Modifiers::SHIFT);
        assert_eq!(
            app.editor.as_ref().unwrap().selected().unwrap().kind,
            LayerKind::Null
        );
        press(&mut app, Key::K, Modifiers::NONE);
        let labels = render(&ctx, &mut app, 1280., vec![]);
        let z = labels
            .iter()
            .filter(|(t, _)| t == "Z")
            .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()))
            .unwrap()
            .1;
        click(&ctx, &mut app, z.center() - Vec2::new(0., 20.));
        let labels = render(&ctx, &mut app, 1280., vec![]);
        let pad = labels
            .iter()
            .find(|(t, _)| t.contains("Farther"))
            .unwrap()
            .1
            .center();
        let s = app.editor.as_ref().unwrap();
        assert!(s.depth_pad);
        let history = s.undo_stack.len();
        drag(&ctx, &mut app, pad, pad - Vec2::new(17., 40.));
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.undo_stack.len(), history + 1);
        assert_eq!(s.layers[0].position, [0.5, 0.5]);
        assert!(s.layers[0].z > 0.);
        let z = s.layers[0].z;
        s.seek(1.);
        s.seek(0.);
        assert_eq!(s.layers[0].z, z);
        press(&mut app, Key::Z, ctrl);
        assert_eq!(app.editor.as_ref().unwrap().layers[0].z, 0.);
        press(&mut app, Key::Space, Modifiers::NONE);
        assert!(app.editor.as_ref().unwrap().playing);
        press(&mut app, Key::Space, Modifiers::NONE);
        assert!(!app.editor.as_ref().unwrap().playing);
        press(&mut app, Key::End, Modifiers::NONE);
        let s = app.editor.as_mut().unwrap();
        assert_eq!(s.frame(s.playhead_sec), 959);
        s.playing = true;
        s.advance_playback(16.1);
        assert!(!s.playing);
        assert_eq!(s.frame(s.playhead_sec), 959);
        s.toggle_playback();
        assert!(s.playing && s.playhead_sec == 0.);
        press(&mut app, Key::A, ctrl);
        assert!(app.connections.open && !app.editor.as_ref().unwrap().playing);
        app.connections.open = false;
        render(&ctx, &mut app, 1280., vec![]);
        press(&mut app, Key::E, ctrl);
        assert!(app.composition.editing());
    }

    #[test]
    fn drawing_history_uses_modifiers_at_key_press() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280., vec![]);
        click(&ctx, &mut app, egui::pos2(24., 78.));
        drag(
            &ctx,
            &mut app,
            egui::pos2(385., 208.),
            egui::pos2(549., 323.),
        );
        let state = app.editor.as_mut().unwrap();
        assert_eq!(state.layers[0].kind, LayerKind::Drawing);
        assert_eq!(state.layers[0].strokes.len(), 1);
        let points = state.layers[0].strokes[0].points.clone();
        // Include the original press, even when egui detects the drag later.
        assert_eq!(points.len(), 5);
        // Verify both endpoints against the current composition, independent of letterboxing.
        let stage = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("transform-stage")))
            .unwrap();
        for (point, x, y) in [(&points[0], 385., 208.), (&points[4], 549., 323.)] {
            assert!((stage.left() + point[0] * stage.width() - x).abs() < 0.1);
            assert!((stage.top() + point[1] * stage.height() - y).abs() < 0.1);
        }
        state.sync_project().unwrap();
        state.dirty = false;

        // The OS can deliver the entire shortcut before the next repaint.
        let shortcut = |app: &mut MotionApp, key, modifiers| {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            };
            render(
                &ctx,
                app,
                1280.,
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    event(true),
                    event(false),
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                ],
            );
        };
        let command = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
        for (key, modifiers) in [
            (egui::Key::Y, command),
            (egui::Key::Z, command | egui::Modifiers::SHIFT),
        ] {
            shortcut(&mut app, egui::Key::Z, command);
            let state = app.editor.as_mut().unwrap();
            assert!(state.layers[0].strokes.is_empty());
            assert!(state.dirty);
            state.sync_project().unwrap();
            assert_eq!(
                state.project.metadata["exoalign.editor.layers"][0]["strokes"],
                serde_json::json!([])
            );
            shortcut(&mut app, key, modifiers);
            assert_eq!(
                app.editor.as_ref().unwrap().layers[0].strokes[0].points,
                points
            );
        }
    }

    #[test]
    fn camera_and_transport_edits_survive_reopening() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280., vec![]);
        render(&ctx, &mut app, 1280., vec![]);
        for label in ["+ Add", "Object", "Camera"] {
            let labels = render(&ctx, &mut app, 1280., vec![]);
            let button = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1
                .center();
            click(&ctx, &mut app, button);
        }
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.tab, InspectorTab::Camera);
        let original_fov = state.fov;
        let history = state.undo_stack.len();
        drag(
            &ctx,
            &mut app,
            egui::pos2(1105., 106.),
            egui::pos2(1145., 135.),
        );
        let state = app.editor.as_ref().unwrap();
        let adjusted_fov = state.fov;
        assert_ne!(adjusted_fov, original_fov);
        assert_eq!(state.undo_stack.len(), history + 1);

        // Scrub, mark, rewind, play a few frames, pause and mark again.
        for (x, y) in [(748., 582.), (530., 551.), (405., 551.), (446., 551.)] {
            click(&ctx, &mut app, egui::pos2(x, y));
        }
        assert!(app.editor.as_ref().unwrap().playing);
        render(&ctx, &mut app, 1280., vec![]);
        click(&ctx, &mut app, egui::pos2(446., 551.));
        click(&ctx, &mut app, egui::pos2(530., 551.));
        let state = app.editor.as_mut().unwrap();
        assert!(!state.playing);
        state.sync_project().unwrap();
        let reopened = EditorState::new(state.project.clone(), None);
        assert_eq!(reopened.layers[0].kind, LayerKind::Camera);
        assert_eq!(reopened.fov, adjusted_fov);
        assert_eq!(reopened.markers.len(), 2);
        assert!(reopened.markers[0] > 0. && reopened.markers[0] < reopened.markers[1]);
    }

    #[test]
    fn canvas_and_clip_drags_are_single_undo_steps() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280., vec![]);
        let labels = render(&ctx, &mut app, 1280., vec![]);
        let add = labels
            .iter()
            .find(|(s, _)| s == "+ Add")
            .unwrap()
            .1
            .center();
        let center = egui::pos2((48. + add.x + 38.) / 2., 287.);
        let state = app.editor.as_ref().unwrap();
        let before = state.undo_stack.len();
        let original = state.layers[0].position;
        drag(&ctx, &mut app, center, center + egui::vec2(72., 3.));
        let state = app.editor.as_mut().unwrap();
        assert!(state.layers[0].position[0] > original[0]);
        assert_eq!(state.layers[0].position[1], 0.5);
        assert_eq!(state.undo_stack.len(), before + 1);
        assert!(state.viewport_drag.is_none());
        state.undo();
        assert_eq!(state.layers[0].position, original);
        let labels = render(&ctx, &mut app, 1280., vec![]);
        let clip = labels
            .iter()
            .find(|(s, r)| s == "Rectangle 1" && r.center().y > 560.)
            .unwrap()
            .1
            .center();
        drag(&ctx, &mut app, clip, clip + egui::vec2(56., 0.));
        let state = app.editor.as_mut().unwrap();
        assert!(state.layers[0].start_sec > 0.);
        assert!((state.layers[0].end_sec - state.layers[0].start_sec - 12.).abs() < 0.001);
        assert!(state.timeline_drag_start.is_none());
        assert_eq!(state.undo_stack.len(), before + 1);
        state.undo();
        assert_eq!(state.layers[0].start_sec, 0.);
    }

    #[test]
    fn group_edit_routes_and_breadcrumb_preserve_history() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(state::GroupMode::Normal));
        let group_id = state.layers[0].id.clone();
        let history = state.undo_stack.len();
        render(&ctx, &mut app, 1280., vec![]);
        let click_label = |app: &mut MotionApp, label: &str| {
            let labels = render(&ctx, app, 1280., vec![]);
            let pos = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1
                .center();
            click(&ctx, app, pos);
        };
        for route in ["Edit ›", "✎ Edit Group", "Edit\nGroup"] {
            click_label(&mut app, route);
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.group_path, [group_id.clone()], "{route}");
            assert_eq!(state.active_layers().len(), 2);
            click_label(&mut app, "« Laptop check");
            assert!(app.editor.as_ref().unwrap().group_path.is_empty());
            click(&ctx, &mut app, egui::pos2(705., 609.));
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.selected_layer.as_ref(), Some(&group_id));
            assert_eq!(state.undo_stack.len(), history);
        }
    }

    #[test]
    fn nested_mask_edit_targets_and_header_actions() {
        use crate::state::GroupMode;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.layers[0].skew_x = 15.0;
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(GroupMode::Exclude));
        state.add_layer(LayerKind::Shape, "Stencil", "Circle", Color32::WHITE);
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.create_group_from_selection(GroupMode::Mask));
        let before = state.undo_stack.len();
        render(&ctx, &mut app, 1280.0, vec![]);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let edit = labels
            .iter()
            .find(|(s, _)| s == "Edit ›")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, edit);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.group_path.len(), 1);
        assert_eq!(state.undo_stack.len(), before);
        assert!(state.timeline_drag_start.is_none());
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let edit = labels
            .iter()
            .find(|(s, _)| s == "Edit ›")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, edit);
        assert_eq!(app.editor.as_ref().unwrap().group_path.len(), 2);
    }

    #[test]
    fn laptop_transport_and_inspector_clicks() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = editor();
        render(&ctx, &mut app, 1280.0, vec![]);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let pos = |label: &str| {
            labels
                .iter()
                .find(|(s, _)| s == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1
                .center()
        };
        let add = pos("+ Add");
        assert!((add.y - 551.0).abs() < 3.0, "{labels:?}");
        click(&ctx, &mut app, add - Vec2::new(48.0, 0.0));
        assert!(app.editor.as_ref().unwrap().is_multi());
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        assert!(
            labels.iter().any(|(s, _)| s == "1 layer selected"),
            "{labels:?}"
        );
        let second = labels
            .iter()
            .find(|(s, _)| s == "Circle 1")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, second);
        assert_eq!(app.editor.as_ref().unwrap().selected_ids.len(), 2);
        click(&ctx, &mut app, egui::pos2(79.0, 21.0));
        assert!(!app.editor.as_ref().unwrap().is_multi());
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let button = labels
            .iter()
            .find(|(s, _)| s == "+ Add")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, button);
        assert_eq!(app.editor.as_ref().unwrap().tab, InspectorTab::Add);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let draw = labels
            .iter()
            .find(|(s, _)| s == "Draw")
            .unwrap_or_else(|| panic!("{labels:?}"))
            .1
            .center();
        click(&ctx, &mut app, draw);
        let labels = render(&ctx, &mut app, 1280.0, vec![]);
        let freehand = labels
            .iter()
            .find(|(s, _)| s == "Freehand Drawing")
            .unwrap()
            .1
            .center();
        click(&ctx, &mut app, freehand);
        assert_eq!(app.editor.as_ref().unwrap().tab, InspectorTab::Drawing);
    }
    #[test]
    fn grouped_insert_tools_open_collapse_switch_and_dispatch() {
        use inspector::insert_menu::Group;
        for size in [
            Vec2::new(258., 574.),
            Vec2::new(360., 780.),
            Vec2::new(1280., 800.),
        ] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut app = editor();
            {
                let s = app.editor.as_mut().unwrap();
                s.tab = InspectorTab::Add;
                s.inspector_open = true;
                app.inspector_selection = s.selected_layer.clone();
            }
            for _ in 0..3 {
                render_size(&ctx, &mut app, size, vec![]);
            }
            let tap = |app: &mut MotionApp, label: &str| {
                let p = phone_label(&ctx, app, size, label);
                phone_gesture(&ctx, app, size, p, p);
            };
            let labels = render_size(&ctx, &mut app, size, vec![]);
            assert!(labels.iter().any(|(name, _)| name == "Draw"));
            assert!(!labels.iter().any(|(name, _)| name == "Freehand Drawing"));
            let n = app.editor.as_ref().unwrap().layers.len();
            tap(&mut app, "Draw");
            assert_eq!(
                inspector::insert_menu::active(&ctx, app.editor.as_ref().unwrap()),
                Some(Group::Draw)
            );
            phone_label(&ctx, &mut app, size, "Freehand Drawing");
            assert_eq!(app.editor.as_ref().unwrap().layers.len(), n);
            tap(&mut app, "Draw");
            assert_eq!(
                inspector::insert_menu::active(&ctx, app.editor.as_ref().unwrap()),
                None
            );
            tap(&mut app, "Draw");
            tap(&mut app, "Type");
            assert_eq!(
                inspector::insert_menu::active(&ctx, app.editor.as_ref().unwrap()),
                Some(Group::Type)
            );
            // Switching the primary category closes the expanded tool group.
            tap(&mut app, "Object");
            assert_eq!(
                inspector::insert_menu::active(&ctx, app.editor.as_ref().unwrap()),
                None
            );
            assert_eq!(app.editor.as_ref().unwrap().add_tab, AddSubTab::Object);
            tap(&mut app, "Draw");
            tap(&mut app, "Freehand Drawing");
            let state = app.editor.as_ref().unwrap();
            assert_eq!(state.tab, InspectorTab::Drawing);
            assert_eq!(state.layers.len(), n + 1);
            assert_eq!(state.selected().unwrap().kind, LayerKind::Drawing);
        }
    }

    #[test]
    fn grouped_insert_object_and_rig_use_real_editor_actions() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let size = Vec2::new(390., 910.);
        let mut app = editor();
        let first = app.editor.as_ref().unwrap().layers[0].id.clone();
        {
            let s = app.editor.as_mut().unwrap();
            s.select_layer(None);
            s.tab = InspectorTab::Add;
            s.inspector_open = true;
            app.inspector_selection = None;
        }
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        let tap = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, p, p);
        };
        tap(&mut app, "Rig");
        phone_label(&ctx, &mut app, size, "2D joints");
        // Add view hides timeline rows, so the part name selects an existing
        // sibling layer rather than inserting an unrelated new placeholder.
        tap(&mut app, "Rectangle 1");
        let s = app.editor.as_ref().unwrap();
        assert_eq!(s.tab, InspectorTab::Rig);
        assert_eq!(s.selected_layer.as_deref(), Some(first.as_str()));
        assert_eq!(s.layers.len(), 2);
        {
            let s = app.editor.as_mut().unwrap();
            s.tab = InspectorTab::Add;
            s.inspector_open = true;
        }
        render_size(&ctx, &mut app, size, vec![]);
        tap(&mut app, "Objects");
        tap(&mut app, "Null");
        let s = app.editor.as_ref().unwrap();
        assert_eq!(s.tab, InspectorTab::Transform);
        assert_eq!(s.selected().unwrap().kind, LayerKind::Null);
        assert_eq!(s.layers.len(), 3);
    }

    #[test]
    fn image_studio_native_three_tools_and_outline() {
        use base64::Engine;
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let size = Vec2::new(390., 844.);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.layers.clear();
        state.project.tracks.clear();
        state.project.width = 64;
        state.project.height = 64;
        state.add_layer(LayerKind::Media, "Test image", "media", Color32::WHITE);
        let source_id = state.selected_layer.clone().unwrap();
        let img = image::RgbaImage::from_fn(64, 64, |x, y| {
            image::Rgba(if (16..48).contains(&x) && (16..48).contains(&y) {
                [230, 50, 40, 255]
            } else {
                [30, 70, 150, 255]
            })
        });
        let bytes = img.clone().into_raw();
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        let source: std::sync::Arc<str> = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(encoded.into_inner())
        )
        .into();
        state.selected_mut().unwrap().source = Some(source.clone());
        state.selected_mut().unwrap().scale = [1., 1.];
        state.selected_mut().unwrap().position = [0.5, 0.5];
        state.tab = InspectorTab::LayerActions;
        state.inspector_open = true;
        load_project_images(&ctx, state, 256);
        let tap = |app: &mut MotionApp, label: &str| {
            let pos = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, pos, pos);
        };
        let open = |app: &mut MotionApp| {
            let state = app.editor.as_mut().unwrap();
            state.select_layer(Some(source_id.clone()));
            state.tab = InspectorTab::LayerActions;
            state.inspector_open = true;
            render_size(&ctx, app, size, vec![]);
            // Use the actual selected-layer Image Studio card, not a mock dialog.
            let labels = render_size(&ctx, app, size, vec![]);
            let pos = labels
                .iter()
                .find(|(label, _)| label == "Image Studio")
                .unwrap_or_else(|| panic!("missing Image Studio: {labels:?}"))
                .1
                .center();
            phone_gesture(&ctx, app, size, pos, pos);
            assert_eq!(app.editor.as_ref().unwrap().tab, InspectorTab::ImageStudio);
        };
        let outline = |app: &mut MotionApp| {
            tap(app, "Outline");
            let rect =
                inspector::image_studio_ui::outline_test_rect(&ctx, app.editor.as_ref().unwrap())
                    .expect("native image outline rect");
            for point in [[0.24, 0.24], [0.76, 0.24], [0.76, 0.76], [0.24, 0.76]] {
                let p = rect.lerp_inside(egui::vec2(point[0], point[1]));
                phone_gesture(&ctx, app, size, p, p);
            }
            assert!(
                !inspector::image_studio_ui::worker_busy(&ctx),
                "Drawing the outline must not trigger the Apply action"
            );
        };
        let wait = |app: &mut MotionApp, expected: usize| {
            for _ in 0..240 {
                if app.editor.as_ref().unwrap().layers.len() == expected
                    && !inspector::image_studio_ui::worker_busy(&ctx)
                {
                    break;
                }
                render_size(&ctx, app, size, vec![]);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let state = app.editor.as_ref().unwrap();
            assert!(!inspector::image_studio_ui::worker_busy(&ctx));
            assert_eq!(
                state.layers.len(),
                expected,
                "actual image result; {:?}",
                state.status
            );
            assert_eq!(state.tab, InspectorTab::ImageStudio);
            assert_ne!(state.selected_layer.as_deref(), Some(source_id.as_str()));
            assert_eq!(
                state::find_layer(&state.layers, &source_id)
                    .unwrap()
                    .source
                    .as_ref(),
                Some(&source)
            );
            let output = state.selected().unwrap().source.as_deref().unwrap();
            assert!(output.starts_with("data:image/webp;base64,"));
            crate::media::decode_image(
                &crate::media::raw(output.split_once(',').unwrap().1).unwrap(),
            )
            .unwrap()
            .into_rgba8()
        };
        open(&mut app);
        phone_label(&ctx, &mut app, size, "Remove Background");
        phone_label(&ctx, &mut app, size, "Remove Character");
        phone_label(&ctx, &mut app, size, "Enhance Image");
        outline(&mut app);
        tap(&mut app, "Create cutout");
        let result = wait(&mut app, 2);
        assert_eq!(result.get_pixel(0, 0)[3], 0);
        assert!(result.get_pixel(32, 32)[3] > 200);
        tap(&mut app, "Refine Mask · Erase / Restore");
        render_size(&ctx, &mut app, size, vec![]);
        let brush_rect = ctx
            .data(|d| {
                d.get_temp::<egui::Rect>(egui::Id::unique((
                    "mask-refine-rect",
                    &app.editor.as_ref().unwrap().project.id,
                )))
            })
            .expect("refinement canvas");
        // Two-finger navigation must not lay down an erase dab.
        let center = brush_rect.center();
        let touch = |id, phase, dx: f32| egui::Event::Touch {
            device_id: egui::TouchDeviceId(7),
            id: egui::TouchId(id),
            phase,
            pos: center + Vec2::X * dx,
            force: None,
        };
        let press = |pressed| egui::Event::PointerButton {
            pos: center - Vec2::X * 20.,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render_size(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(center - Vec2::X * 20.),
                press(true),
                touch(1, egui::TouchPhase::Start, -20.),
            ],
        );
        render_size(
            &ctx,
            &mut app,
            size,
            vec![touch(2, egui::TouchPhase::Start, 20.)],
        );
        for dx in [26., 36.] {
            render_size(
                &ctx,
                &mut app,
                size,
                vec![
                    touch(1, egui::TouchPhase::Move, -dx),
                    touch(2, egui::TouchPhase::Move, dx),
                ],
            );
        }
        render_size(
            &ctx,
            &mut app,
            size,
            vec![
                touch(2, egui::TouchPhase::End, 36.),
                touch(1, egui::TouchPhase::End, -36.),
                press(false),
            ],
        );
        assert!(app.editor.as_ref().unwrap().zoom_pct > 100);
        assert!(
            !inspector::image_studio_ui::refinement_changed(&ctx),
            "pinch must not paint"
        );
        crate::viewport::reset_canvas(app.editor.as_mut().unwrap());
        render_size(&ctx, &mut app, size, vec![]);
        let brush_rect = ctx
            .data(|d| {
                d.get_temp::<egui::Rect>(egui::Id::unique((
                    "mask-refine-rect",
                    &app.editor.as_ref().unwrap().project.id,
                )))
            })
            .expect("refinement canvas");
        let center = brush_rect.center();
        phone_gesture(&ctx, &mut app, size, center, center);
        tap(&mut app, "Restore");
        let corner = brush_rect.lerp_inside(egui::vec2(0.1, 0.1));
        phone_gesture(&ctx, &mut app, size, corner, corner);
        tap(&mut app, "Apply mask");
        let edited = app
            .editor
            .as_ref()
            .unwrap()
            .selected()
            .unwrap()
            .source
            .as_deref()
            .unwrap();
        let im = crate::media::decode_image(
            &crate::media::raw(edited.split_once(',').unwrap().1).unwrap(),
        )
        .unwrap()
        .into_rgba8();
        assert_eq!(im.get_pixel(32, 32)[3], 0);
        assert_eq!(im.get_pixel(6, 6)[3], 255);
        open(&mut app);
        tap(&mut app, "Remove Character");
        outline(&mut app);
        tap(&mut app, "Fill character region");
        let result = wait(&mut app, 3);
        assert_eq!(result.get_pixel(32, 32)[3], 255);
        assert_ne!(result.into_raw(), bytes);
        open(&mut app);
        tap(&mut app, "Enhance Image");
        tap(&mut app, "2× upscale");
        tap(&mut app, "Enhance selected image");
        let result = wait(&mut app, 4);
        assert_eq!(result.dimensions(), (128, 128));
        assert_eq!(result.get_pixel(64, 64)[3], 255);
        phone_label(&ctx, &mut app, size, "Actual processed pixels");
        open(&mut app);
        tap(&mut app, "Remove Character");
        tap(&mut app, "Rebuild background");
        outline(&mut app);
        tap(&mut app, "Rebuild background image");
        let result = wait(&mut app, 5);
        assert_eq!(result.dimensions(), (64, 64));
        assert_eq!(result.get_pixel(32, 32)[3], 255);
        assert_ne!(result.into_raw(), bytes);
    }

    #[test]
    fn sky_native_phone_swipe_arrow_and_apply() {
        use base64::Engine;
        let size = Vec2::new(390., 844.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.layers.clear();
        s.project.tracks.clear();
        s.project.width = 240;
        s.project.height = 160;
        s.add_layer(LayerKind::Media, "Coastline", "media", Color32::WHITE);
        let im = image::RgbaImage::from_fn(240, 160, |x, y| {
            image::Rgba(if y > 112 || ((65..123).contains(&x) && y > 68) {
                [120, 78, 47, 255]
            } else {
                [52, 132, 214, 255]
            })
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(im)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        s.selected_mut().unwrap().source = Some(
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())
            )
            .into(),
        );
        s.tab = InspectorTab::LayerActions;
        s.inspector_open = true;
        load_project_images(&ctx, s, 240);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(labels.iter().any(|(x, _)| x.contains("More tools")));
        // Swipe on first-page card (no mutation, only paging).
        let pos = phone_label(&ctx, &mut app, size, "Image Studio");
        phone_gesture(&ctx, &mut app, size, pos, pos - Vec2::new(75., 0.));
        let labels = render_size(&ctx, &mut app, size, vec![]);
        assert!(
            labels.iter().any(|(x, _)| x.contains("2 / 2")),
            "{labels:?}"
        );
        let sky = labels
            .iter()
            .find(|(x, _)| x.contains("Sky Replacement"))
            .unwrap()
            .1
            .center();
        phone_gesture(&ctx, &mut app, size, sky, sky);
        assert_eq!(
            app.editor.as_ref().unwrap().tab,
            InspectorTab::SkyReplacement
        );
        let next = phone_label(&ctx, &mut app, size, "›");
        phone_gesture(&ctx, &mut app, size, next, next);
        phone_label(&ctx, &mut app, size, "Haunted Skies");
        let tile = phone_label(&ctx, &mut app, size, "Crimson night");
        phone_gesture(&ctx, &mut app, size, tile, tile - Vec2::new(85., 0.));
        phone_label(&ctx, &mut app, size, "Dramatic Dusk");
        let tile = phone_label(&ctx, &mut app, size, "Ember");
        phone_gesture(&ctx, &mut app, size, tile, tile);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(
            state
                .selected()
                .unwrap()
                .sky_replacement
                .as_ref()
                .unwrap()
                .preset,
            "dusk-ember"
        );
        let remove = phone_label(&ctx, &mut app, size, "Remove");
        phone_gesture(&ctx, &mut app, size, remove, remove);
        assert!(
            app.editor
                .as_ref()
                .unwrap()
                .selected()
                .unwrap()
                .sky_replacement
                .is_none()
        );
    }

    #[test]
    fn sky_brush_mobile_pinch_edit_apply_undo() {
        use base64::Engine;
        use egui::{Event, TouchPhase};
        let size = Vec2::new(390., 844.);
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let mut app = editor();
        let s = app.editor.as_mut().unwrap();
        s.layers.clear();
        s.project.tracks.clear();
        s.project.width = 240;
        s.project.height = 160;
        s.add_layer(LayerKind::Media, "Sky fixture", "media", Color32::WHITE);
        let id = s.selected_layer.clone().unwrap();
        let im = image::RgbaImage::from_fn(240, 160, |x, y| {
            image::Rgba(if y > 112 || ((65..123).contains(&x) && y > 68) {
                [120, 78, 47, 255]
            } else {
                [52, 132, 214, 255]
            })
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(im)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let src: std::sync::Arc<str> = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())
        )
        .into();
        let l = s.selected_mut().unwrap();
        l.source = Some(src.clone());
        l.scale = [0.72, 0.8];
        l.rotation = 17.;
        crate::sky::configure(
            s,
            &id,
            Some(crate::sky::replace::Settings {
                preset: "sunset-peach".into(),
                deep: true,
                ..Default::default()
            }),
            false,
        )
        .unwrap();
        s.tab = InspectorTab::SkyReplacement;
        s.inspector_open = true;
        load_project_images(&ctx, s, 240);
        let project = s.project.id.clone();
        let tap = |app: &mut MotionApp, text: &str| {
            let at = phone_label(&ctx, app, size, text);
            phone_gesture(&ctx, app, size, at, at);
        };
        for _ in 0..3 {
            render_size(&ctx, &mut app, size, vec![]);
        }
        tap(&mut app, "Refine mask");
        phone_label(&ctx, &mut app, size, "Paint sky");
        let rect = || {
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("sky-refine-rect", &project))))
                .unwrap()
        };
        let at = rect().center();
        let press = |pressed| Event::PointerButton {
            button: egui::PointerButton::Primary,
            pos: at - Vec2::X * 20.,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let touch = |id, phase, x: f32| Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(id),
            phase,
            pos: at + Vec2::X * x,
            force: None,
        };
        render_size(
            &ctx,
            &mut app,
            size,
            vec![
                Event::PointerMoved(at - Vec2::X * 20.),
                press(true),
                touch(1, TouchPhase::Start, -20.),
            ],
        );
        render_size(&ctx, &mut app, size, vec![touch(2, TouchPhase::Start, 20.)]);
        for distance in [25., 30., 40.] {
            render_size(
                &ctx,
                &mut app,
                size,
                vec![
                    Event::PointerMoved(at - Vec2::X * distance),
                    touch(1, TouchPhase::Move, -distance),
                    touch(2, TouchPhase::Move, distance),
                ],
            );
        }
        render_size(
            &ctx,
            &mut app,
            size,
            vec![touch(2, TouchPhase::Cancel, 40.)],
        );
        render_size(
            &ctx,
            &mut app,
            size,
            vec![touch(1, TouchPhase::End, -40.), press(false)],
        );
        assert_eq!(
            inspector::sky_refine_ui::active_strokes(&ctx),
            0,
            "Pinch must not paint"
        );
        assert_eq!(app.editor.as_ref().unwrap().zoom_pct, 200);
        tap(&mut app, "Free");
        assert!(app.editor.as_ref().unwrap().canvas_locked);
        let a = rect().lerp_inside(egui::vec2(0.49, 0.48));
        let b = rect().lerp_inside(egui::vec2(0.57, 0.48));
        phone_gesture(&ctx, &mut app, size, a, b);
        assert_eq!(inspector::sky_refine_ui::active_strokes(&ctx), 1);
        assert!(
            app.editor
                .as_ref()
                .unwrap()
                .selected()
                .unwrap()
                .sky_replacement
                .as_ref()
                .unwrap()
                .strokes
                .is_empty()
        );
        tap(&mut app, "Apply mask");
        let s = app.editor.as_mut().unwrap();
        let l = s.selected().unwrap();
        assert_eq!(l.source.as_ref(), Some(&src));
        assert_eq!(l.scale, [0.72, 0.8]);
        assert_eq!(l.rotation, 17.);
        let strokes = &l.sky_replacement.as_ref().unwrap().strokes;
        assert_eq!(strokes.len(), 1);
        assert!(
            strokes[0]
                .points
                .iter()
                .any(|p| (p[0] - 0.57).abs() < 0.05 && (p[1] - 0.48).abs() < 0.03)
        );
        s.undo();
        assert!(
            s.selected()
                .unwrap()
                .sky_replacement
                .as_ref()
                .unwrap()
                .strokes
                .is_empty()
        );
        s.redo();
        assert_eq!(
            s.selected()
                .unwrap()
                .sky_replacement
                .as_ref()
                .unwrap()
                .strokes
                .len(),
            1
        );
    }

    #[test]
    #[ignore = "Set EXO_SKY_BRUSH_CAPTURE and EXO_SKY_BRUSH_IMAGE to capture actual native source brush"]
    fn sky_brush_native_capture() {
        use base64::Engine;
        use std::{collections::HashMap, sync::Arc};
        let folder = std::path::PathBuf::from(std::env::var_os("EXO_SKY_BRUSH_CAPTURE").unwrap());
        let path = std::env::var_os("EXO_SKY_BRUSH_IMAGE").unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            if size.x < 500. {
                ctx.set_os(egui::os::OperatingSystem::Android);
            }
            theme::apply(&ctx);
            let mut app = editor();
            let s = app.editor.as_mut().unwrap();
            s.layers.clear();
            s.project.tracks.clear();
            let im = image::open(&path).unwrap().thumbnail(960, 960).into_rgba8();
            s.project.width = im.width();
            s.project.height = im.height();
            s.add_layer(LayerKind::Media, "Coastal photo", "media", Color32::WHITE);
            let id = s.selected_layer.clone().unwrap();
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(im)
                .write_to(&mut bytes, image::ImageFormat::WebP)
                .unwrap();
            s.selected_mut().unwrap().source = Some(
                format!(
                    "data:image/webp;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())
                )
                .into(),
            );
            s.selected_mut().unwrap().scale = [1., 1.];
            s.selected_mut().unwrap().position = [0.5, 0.5];
            let cfg = crate::sky::replace::Settings {
                preset: "sunset-peach".into(),
                deep: true,
                lighting: 0.65,
                ..Default::default()
            };
            crate::sky::configure(s, &id, Some(cfg.clone()), false).unwrap();
            s.tab = InspectorTab::SkyReplacement;
            s.inspector_open = true;
            s.show_grid = false;
            load_project_images(&ctx, s, 960);
            let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
            let mut pos = None;
            for step in 0..12 {
                if step == 4 {
                    inspector::sky_refine_ui::start(
                        &ctx,
                        app.editor.as_mut().unwrap(),
                        cfg.clone(),
                    )
                    .unwrap();
                }
                if step == 6 {
                    inspector::sky_refine_ui::capture_mode(&ctx, 0.012, true);
                }
                if step == 7 {
                    let s = app.editor.as_mut().unwrap();
                    s.zoom_pct = 200;
                    s.canvas_locked = true;
                    s.canvas_pan = [0., 0.45];
                }
                let mut events = vec![];
                if step == 8 {
                    let p = &app.editor.as_ref().unwrap().project.id;
                    let rect = ctx
                        .data(|d| {
                            d.get_temp::<egui::Rect>(egui::Id::unique(("sky-refine-rect", p)))
                        })
                        .unwrap();
                    let at = rect.lerp_inside(egui::vec2(0.3656, 0.018));
                    pos = Some(at);
                    events.push(egui::Event::PointerMoved(at));
                    events.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                if step == 9 {
                    if let Some(at) = pos {
                        events.push(egui::Event::PointerButton {
                            pos: at,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
                if step == 10 {
                    inspector::sky_refine_ui::capture_mode(&ctx, 0.012, false);
                }

                let frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        time: Some(step as f64 * 0.1),
                        events,
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                for (&id, deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im) = &delta.image;
                        if let Some([x, y]) = delta.pos {
                            if let Some(dst) = textures.get_mut(&id) {
                                let dst = Arc::make_mut(dst);
                                for j in 0..im.height() {
                                    for k in 0..im.width() {
                                        dst[(x + k, y + j)] = im[(k, j)];
                                    }
                                }
                            }
                        } else {
                            textures.insert(id, im.clone());
                        }
                    }
                }
                if [3, 6, 7, 11].contains(&step) {
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                    exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    image::DynamicImage::ImageRgba8(pixels)
                        .to_rgb8()
                        .save(folder.join(format!("sky-brush-{}-{}.jpg", size.x as u32, step)))
                        .unwrap();
                }
                frame.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    #[ignore = "Set EXO_SKY_CAPTURE and optionally EXO_SKY_IMAGE"]
    fn sky_native_editor_capture() {
        use base64::Engine;
        use std::{collections::HashMap, sync::Arc};
        let folder = std::path::PathBuf::from(std::env::var_os("EXO_SKY_CAPTURE").unwrap());
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            if size.x < 500. {
                ctx.set_os(egui::os::OperatingSystem::Android);
            }
            theme::apply(&ctx);
            let mut app = editor();
            let s = app.editor.as_mut().unwrap();
            s.layers.clear();
            s.project.tracks.clear();
            let im = std::env::var_os("EXO_SKY_IMAGE")
                .and_then(|p| image::open(p).ok())
                .map(|im| im.thumbnail(960, 960).into_rgba8())
                .unwrap_or_else(|| {
                    image::RgbaImage::from_fn(480, 320, |x, y| {
                        image::Rgba(if y > 220 || ((130..246).contains(&x) && y > 130) {
                            [120, 78, 47, 255]
                        } else {
                            [52, 132, 214, 255]
                        })
                    })
                });
            s.project.width = im.width();
            s.project.height = im.height();
            s.add_layer(LayerKind::Media, "Sky scene", "media", Color32::WHITE);
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(im)
                .write_to(&mut bytes, image::ImageFormat::WebP)
                .unwrap();
            s.selected_mut().unwrap().source = Some(
                format!(
                    "data:image/webp;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())
                )
                .into(),
            );
            s.selected_mut().unwrap().scale = [1., 1.];
            s.selected_mut().unwrap().position = [0.5, 0.5];
            s.tab = InspectorTab::LayerActions;
            s.inspector_open = true;
            s.show_grid = false;
            load_project_images(&ctx, s, 960);
            let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
            for step in 0..13 {
                if step == 4 && size.x < 500. {
                    let s = app.editor.as_ref().unwrap();
                    let id = s.selected_layer.as_ref().unwrap();
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            egui::Id::unique(("layer-action-page", &s.project.id, id)),
                            1usize,
                        )
                    });
                }
                if step == 6 {
                    let s = app.editor.as_mut().unwrap();
                    s.tab = InspectorTab::SkyReplacement;
                }
                if step == 8 {
                    let s = app.editor.as_mut().unwrap();
                    let id = s.selected_layer.clone().unwrap();
                    crate::sky::configure(
                        s,
                        &id,
                        Some(crate::sky::replace::Settings {
                            preset: "sunset-peach".into(),
                            threshold: 0.5,
                            strength: 1.,
                            deep: true,
                            lighting: 0.65,
                            ..Default::default()
                        }),
                        false,
                    )
                    .unwrap();
                }
                let frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        time: Some(step as f64 * 0.1),
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                for (&id, deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im) = &delta.image;
                        if let Some([x, y]) = delta.pos {
                            if let Some(dst) = textures.get_mut(&id) {
                                let dst = Arc::make_mut(dst);
                                for j in 0..im.height() {
                                    for k in 0..im.width() {
                                        dst[(x + k, y + j)] = im[(k, j)];
                                    }
                                }
                            }
                        } else {
                            textures.insert(id, im.clone());
                        }
                    }
                }
                if [3, 5, 7, 12].contains(&step) {
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                    exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    image::DynamicImage::ImageRgba8(pixels)
                        .to_rgb8()
                        .save(folder.join(format!("sky-ui-{}-{}.jpg", size.x as u32, step)))
                        .unwrap();
                }
                frame.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    #[ignore = "Set EXO_MASK_CAPTURE and EXO_MASK_ZIP to capture native mask brush"]
    fn image_studio_mask_refinement_capture() {
        use egui::{Pos2, Rect};
        use std::{collections::HashMap, sync::Arc};
        let folder = std::path::PathBuf::from(std::env::var_os("EXO_MASK_CAPTURE").unwrap());
        let zip = std::fs::read(std::env::var_os("EXO_MASK_ZIP").unwrap()).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            if size.x < 500. {
                ctx.set_os(egui::os::OperatingSystem::Android);
            }
            theme::apply(&ctx);
            let project = crate::archive::read(&zip).unwrap();
            let mut state = EditorState::new(project, None);
            let id = state
                .layers
                .iter()
                .find(|l| l.name.ends_with(" · Cutout"))
                .unwrap()
                .id
                .clone();
            for l in &mut state.layers {
                l.visible = l.id == id;
            }
            state.select_layer(Some(id.clone()));
            state.tab = InspectorTab::ImageStudio;
            state.inspector_open = true;
            state.show_grid = false;
            state.seek(0.);
            load_project_images(&ctx, &mut state, 2048);
            inspector::image_studio_ui::capture_refine(&ctx, &mut state).unwrap();
            let name = state.project.title.clone();
            let mut app = MotionApp {
                editor: Some(state),
                page: ProjectPage::Editor,
                project_name: name,
                preview_mode: crate::playback::Quality::Full,
                ..Default::default()
            };
            let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
            let mut events = vec![];
            for i in 0..13 {
                if i == 7 {
                    let state = app.editor.as_mut().unwrap();
                    state.zoom_pct = 225;
                    state.canvas_pan = [0., 0.27];
                    state.canvas_locked = true;
                }
                let frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        time: Some(i as f64 * 0.1),
                        events: std::mem::take(&mut events),
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                for (&id, deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im) = &delta.image;
                        if let Some([x, y]) = delta.pos {
                            if let Some(dst) = textures.get_mut(&id) {
                                let dst = Arc::make_mut(dst);
                                for j in 0..im.height() {
                                    for k in 0..im.width() {
                                        dst[(x + k, y + j)] = im[(k, j)];
                                    }
                                }
                            }
                        } else {
                            textures.insert(id, im.clone());
                        }
                    }
                }
                if i == 2 {
                    let project = &app.editor.as_ref().unwrap().project.id;
                    let rect = ctx
                        .data(|d| {
                            d.get_temp::<Rect>(egui::Id::unique(("mask-refine-rect", project)))
                        })
                        .unwrap();
                    events.push(egui::Event::PointerMoved(
                        rect.lerp_inside(egui::vec2(0.18, 0.36)),
                    ));
                }
                if i == 6 || i == 12 {
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                    exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    image::DynamicImage::ImageRgba8(pixels)
                        .to_rgb8()
                        .save(folder.join(format!(
                            "mask-refinement-{}{}.jpg",
                            if i == 12 { "zoom-locked-" } else { "" },
                            size.x as u32
                        )))
                        .unwrap();
                }
                frame.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    #[ignore = "Set EXO_IMAGE_STUDIO_CAPTURE and EXO_IMAGE_STUDIO_ZIP to capture actual native image-tool results"]
    fn image_studio_native_result_capture() {
        use std::{collections::HashMap, sync::Arc};
        let folder =
            std::path::PathBuf::from(std::env::var_os("EXO_IMAGE_STUDIO_CAPTURE").unwrap());
        let zip = std::fs::read(std::env::var_os("EXO_IMAGE_STUDIO_ZIP").unwrap()).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        use inspector::image_studio_ui::Tool;
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            for (caption, suffix, tool, rebuild) in [
                ("cutout", " · Cutout", Tool::Background, false),
                ("fill", " · Background fill", Tool::Character, false),
                ("enhance", " · Enhanced", Tool::Enhance, false),
                ("rebuild", " · New background", Tool::Character, true),
            ] {
                let ctx = egui::Context::default();
                if size.x < 500. {
                    ctx.set_os(egui::os::OperatingSystem::Android);
                }
                theme::apply(&ctx);
                let project = crate::archive::read(&zip).unwrap();
                let mut state = EditorState::new(project, None);
                let before = state
                    .layers
                    .iter()
                    .find(|l| l.name == "Furina original")
                    .expect("native original image")
                    .id
                    .clone();
                let after = state
                    .layers
                    .iter()
                    .filter(|l| l.name.ends_with(suffix))
                    .max_by_key(|l| l.visible)
                    .expect("native image-tool result")
                    .id
                    .clone();
                assert_ne!(before, after);
                assert_ne!(
                    state::find_layer(&state.layers, &before).unwrap().source,
                    state::find_layer(&state.layers, &after).unwrap().source
                );
                for layer in &mut state.layers {
                    layer.visible = layer.id == after;
                }
                state.select_layer(Some(after.clone()));
                state.tab = InspectorTab::ImageStudio;
                state.inspector_open = true;
                state.show_grid = false;
                state.seek(0.);
                load_project_images(&ctx, &mut state, 2048);
                inspector::image_studio_ui::capture_comparison(
                    &ctx, &state, before, after, tool, rebuild,
                );
                let name = state.project.title.clone();
                let mut app = MotionApp {
                    editor: Some(state),
                    page: ProjectPage::Editor,
                    project_name: name,
                    preview_mode: crate::playback::Quality::Full,
                    ..Default::default()
                };
                let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
                for i in 0..6 {
                    let frame = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            time: Some(i as f64 * 0.15),
                            ..Default::default()
                        },
                        |ui| app.editor_ui(ui, &ctx, 0.016),
                    );
                    for (&id, deltas) in &frame.textures_delta.set {
                        for delta in deltas {
                            let egui::ImageData::Color(im) = &delta.image;
                            if let Some([x, y]) = delta.pos {
                                if let Some(dst) = textures.get_mut(&id) {
                                    let dst = Arc::make_mut(dst);
                                    for j in 0..im.height() {
                                        for k in 0..im.width() {
                                            dst[(x + k, y + j)] = im[(k, j)];
                                        }
                                    }
                                }
                            } else {
                                textures.insert(id, im.clone());
                            }
                        }
                    }
                    if i == 5 {
                        let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                        let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                        exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                            .unwrap();
                        image::DynamicImage::ImageRgba8(pixels)
                            .to_rgb8()
                            .save(
                                folder
                                    .join(format!("image-studio-{caption}-{}.jpg", size.x as u32)),
                            )
                            .unwrap();
                    }
                    frame.drop_without_applying_deltas();
                }
            }
        }
    }

    #[test]
    fn portrait_create_and_node_drag_use_actual_native_layer() {
        use base64::Engine;
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let size = Vec2::new(390., 844.);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.layers.clear();
        state.project.tracks.clear();
        state.project.width = 256;
        state.project.height = 256;
        state.add_layer(LayerKind::Media, "Face", "media", Color32::WHITE);
        let source_id = state.selected_layer.clone().unwrap();
        let img = image::RgbaImage::from_fn(64, 64, |x, y| {
            image::Rgba(
                if (x as i32 - 32).pow(2) + (y as i32 - 26).pow(2) < 17 * 17 {
                    [245, 198, 174, 255]
                } else {
                    [35, 43, 70, 255]
                },
            )
        });
        let mut data = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        state.selected_mut().unwrap().source = Some(
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(data.into_inner())
            )
            .into(),
        );
        state.selected_mut().unwrap().scale = [1., 1.];
        state.selected_mut().unwrap().position = [0.5, 0.5];
        state.tab = InspectorTab::Portrait;
        state.inspector_open = true;
        load_project_images(&ctx, state, 256);
        let labels = render_size(&ctx, &mut app, size, vec![]);
        let create = labels
            .iter()
            .find(|(s, _)| s.contains("Create character"))
            .unwrap()
            .1
            .center();
        phone_gesture(&ctx, &mut app, size, create, create);
        let state = app.editor.as_ref().unwrap();
        assert_eq!(state.layers.len(), 2);
        assert!(state.selected().unwrap().portrait.is_some());
        assert!(
            !state::find_layer(&state.layers, &source_id)
                .unwrap()
                .visible
        );
        let labels = render_size(&ctx, &mut app, size, vec![]);
        let pos = labels
            .iter()
            .filter(|(s, _)| s == "Head")
            .min_by(|(_, a), (_, b)| a.center().y.total_cmp(&b.center().y))
            .unwrap()
            .1
            .center()
            - Vec2::Y * 15.;
        let before = app
            .editor
            .as_ref()
            .unwrap()
            .selected()
            .unwrap()
            .portrait
            .as_ref()
            .unwrap()
            .base;
        phone_gesture(&ctx, &mut app, size, pos, pos + egui::vec2(9., -7.));
        let state = app.editor.as_ref().unwrap();
        let after = state.selected().unwrap().portrait.as_ref().unwrap().base;
        assert_ne!(
            before.head, after.head,
            "dragging the Head node must edit native pose"
        );
        assert!(after.head[0] > 0.3);
    }

    #[test]
    fn portrait_polished_pages_dispatch_real_actions() {
        use base64::Engine;
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let size = Vec2::new(390., 844.);
        let mut app = editor();
        let state = app.editor.as_mut().unwrap();
        state.layers.clear();
        state.project.tracks.clear();
        state.project.width = 256;
        state.project.height = 256;
        state.add_layer(LayerKind::Media, "Face", "media", Color32::WHITE);
        let img = image::RgbaImage::from_fn(64, 64, |x, y| {
            image::Rgba(
                if (x as i32 - 32).pow(2) + (y as i32 - 26).pow(2) < 17 * 17 {
                    [245, 198, 174, 255]
                } else {
                    [35, 43, 70, 255]
                },
            )
        });
        let mut data = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        state.selected_mut().unwrap().source = Some(
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(data.into_inner())
            )
            .into(),
        );
        state.selected_mut().unwrap().scale = [1., 1.];
        state.selected_mut().unwrap().position = [0.5, 0.5];
        state.tab = InspectorTab::Portrait;
        state.inspector_open = true;
        load_project_images(&ctx, state, 256);
        let tap = |app: &mut MotionApp, label: &str| {
            let p = phone_label(&ctx, app, size, label);
            phone_gesture(&ctx, app, size, p, p);
        };
        tap(&mut app, "Create character");
        tap(&mut app, "Poses");
        let labels = render_size(&ctx, &mut app, size, vec![]);
        for label in [
            "Neutral",
            "Happy",
            "Laughing",
            "Sad",
            "Angry",
            "Surprised",
            "Shy",
            "Wink",
            "Sleepy",
            "Smug",
        ] {
            assert!(
                labels.iter().any(|(name, _)| name == label),
                "missing pose {label}: {labels:?}"
            );
        }
        tap(&mut app, "Wink");
        let portrait = app
            .editor
            .as_ref()
            .unwrap()
            .selected()
            .unwrap()
            .portrait
            .as_ref()
            .unwrap();
        assert_eq!(portrait.keys.len(), 1);
        assert_eq!(
            portrait.keys[0].pose,
            crate::portrait::PortraitRig::expression("wink").unwrap()
        );
        app.editor.as_mut().unwrap().seek(1.);
        tap(&mut app, "Motion");
        tap(&mut app, "Sway");
        let portrait = app
            .editor
            .as_ref()
            .unwrap()
            .selected()
            .unwrap()
            .portrait
            .as_ref()
            .unwrap();
        assert!(portrait.keys.len() > 2, "Motion writes real keys");
        tap(&mut app, "Video");
        phone_label(&ctx, &mut app, size, "Unavailable in this build");
        tap(&mut app, "Open Motion");
        phone_label(&ctx, &mut app, size, "Motion library");
        tap(&mut app, "Settings");
        let old = app
            .editor
            .as_ref()
            .unwrap()
            .selected()
            .unwrap()
            .portrait
            .as_ref()
            .unwrap()
            .idle;
        tap(&mut app, "Automatic idle motion");
        assert_ne!(
            app.editor
                .as_ref()
                .unwrap()
                .selected()
                .unwrap()
                .portrait
                .as_ref()
                .unwrap()
                .idle,
            old
        );
        let old = app
            .editor
            .as_ref()
            .unwrap()
            .selected()
            .unwrap()
            .portrait
            .as_ref()
            .unwrap()
            .refined_expression;
        tap(&mut app, "Refined expressions");
        assert_ne!(
            app.editor
                .as_ref()
                .unwrap()
                .selected()
                .unwrap()
                .portrait
                .as_ref()
                .unwrap()
                .refined_expression,
            old
        );
        tap(&mut app, "Controls");
        tap(&mut app, "Mouth");
        tap(&mut app, "Close mouth");
        let state = app.editor.as_ref().unwrap();
        let l = state.selected().unwrap();
        assert_eq!(
            l.portrait
                .as_ref()
                .unwrap()
                .sample(state.playhead_sec - l.start_sec, false)
                .mouth[1],
            1.
        );
        tap(&mut app, "Open mouth");
        let state = app.editor.as_ref().unwrap();
        let l = state.selected().unwrap();
        assert_eq!(
            l.portrait
                .as_ref()
                .unwrap()
                .sample(state.playhead_sec - l.start_sec, false)
                .mouth[1],
            -0.75
        );
        tap(&mut app, "Head");
        tap(&mut app, "Adjust points");
        phone_label(&ctx, &mut app, size, "Match facial landmarks");
        tap(&mut app, "Done");
        phone_label(&ctx, &mut app, size, "Key pose");
    }
    #[test]
    #[ignore = "Set EXO_PORTRAIT_CAPTURE and EXO_PORTRAIT_ZIP to render native portrait controls"]
    fn portrait_control_board_capture() {
        use std::{collections::HashMap, sync::Arc};
        let folder = std::path::PathBuf::from(std::env::var_os("EXO_PORTRAIT_CAPTURE").unwrap());
        let zip = std::fs::read(std::env::var_os("EXO_PORTRAIT_ZIP").unwrap()).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            if size.x < 500. {
                ctx.set_os(egui::os::OperatingSystem::Android);
            }
            theme::apply(&ctx);
            let project = crate::archive::read(&zip).unwrap();
            let mut state = EditorState::new(project, None);
            let id = state
                .layers
                .iter()
                .find(|l| l.portrait.is_some())
                .unwrap()
                .id
                .clone();
            state.select_layer(Some(id));
            state.tab = InspectorTab::Portrait;
            state.inspector_open = true;
            state.show_grid = false;
            state.seek(0.6);
            load_project_images(&ctx, &mut state, 2048);
            let name = state.project.title.clone();
            let mut app = MotionApp {
                editor: Some(state),
                page: ProjectPage::Editor,
                project_name: name,
                preview_mode: crate::playback::Quality::Full,
                ..Default::default()
            };
            let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
            let mut events = vec![];
            let mut target = None;
            for i in 0..55 {
                let frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        time: Some(i as f64 * 0.15),
                        events: std::mem::take(&mut events),
                        ..Default::default()
                    },
                    |ui| app.editor_ui(ui, &ctx, 0.016),
                );
                for (&id, deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im) = &delta.image;
                        if let Some([x, y]) = delta.pos {
                            if let Some(dst) = textures.get_mut(&id) {
                                let dst = Arc::make_mut(dst);
                                for j in 0..im.height() {
                                    for k in 0..im.width() {
                                        dst[(x + k, y + j)] = im[(k, j)];
                                    }
                                }
                            }
                        } else {
                            textures.insert(id, im.clone());
                        }
                    }
                }
                if [4, 10, 16, 22, 28, 46, 52].contains(&i) {
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                    exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                        .unwrap();
                    let label = match i {
                        4 => "controls",
                        10 => "poses",
                        16 => "motion",
                        22 => "video",
                        28 => "settings",
                        46 => "mouth-closed",
                        _ => "hair",
                    };
                    image::DynamicImage::ImageRgba8(pixels)
                        .to_rgb8()
                        .save(folder.join(format!("portrait-{label}-{}.jpg", size.x as u32)))
                        .unwrap();
                }
                if [5, 11, 17, 23, 29, 35, 41, 47].contains(&i) {
                    let label = match i {
                        5 => "Poses",
                        11 => "Motion",
                        17 => "Video",
                        23 => "Settings",
                        29 => "Controls",
                        35 => "Mouth",
                        41 => "Close mouth",
                        _ => "Hair",
                    };
                    let pos = frame
                        .shapes
                        .iter()
                        .find_map(|shape| {
                            if let egui::Shape::Text(text) = &shape.shape {
                                let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                                (text.galley.text() == label && rect.intersects(shape.clip_rect))
                                    .then_some(rect.center())
                            } else {
                                None
                            }
                        })
                        .expect("portrait tab");
                    target = Some(pos);
                    events = vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ];
                } else if [6, 12, 18, 24, 30, 36, 42, 48].contains(&i) {
                    let pos = target.take().unwrap();
                    events = vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    }];
                }
                frame.drop_without_applying_deltas();
            }
        }
    }
    #[test]
    #[ignore = "Set EXO_INSERT_SCREENSHOTS to capture native grouped tools in phone and desktop layouts"]
    fn grouped_insert_tools_screenshots() {
        use std::{collections::HashMap, sync::Arc};
        let Some(folder) = std::env::var_os("EXO_INSERT_SCREENSHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(360., 780.), Vec2::new(1280., 800.)] {
            for (name, group) in [
                ("closed", None),
                ("draw", Some("Draw")),
                ("objects", Some("Objects")),
                ("rig", Some("Rig")),
            ] {
                let ctx = egui::Context::default();
                if size.x < 500. {
                    ctx.set_os(egui::os::OperatingSystem::Android);
                }
                theme::apply(&ctx);
                let mut app = editor();
                app.project_name = "New Project".into();
                let state = app.editor.as_mut().unwrap();
                state.project.title = "New Project".into();
                state.project.width = 1080;
                state.project.height = 1920;
                state.select_layer(None);
                state.tab = InspectorTab::Add;
                state.inspector_open = true;
                app.inspector_selection = None;
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
                let mut frame_events = vec![];
                let mut clicked = false;
                for i in 0..9 {
                    let frame = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            time: Some(i as f64 * 0.18),
                            events: std::mem::take(&mut frame_events),
                            ..Default::default()
                        },
                        |ui| app.editor_ui(ui, &ctx, 0.016),
                    );
                    for (&id, deltas) in &frame.textures_delta.set {
                        for delta in deltas {
                            let egui::ImageData::Color(im) = &delta.image;
                            if let Some([x, y]) = delta.pos {
                                if let Some(dst) = textures.get_mut(&id) {
                                    let dst = Arc::make_mut(dst);
                                    for j in 0..im.height() {
                                        for k in 0..im.width() {
                                            dst[(x + k, y + j)] = im[(k, j)];
                                        }
                                    }
                                }
                            } else {
                                textures.insert(id, im.clone());
                            }
                        }
                    }
                    if i == 3 {
                        if let Some(group) = group {
                            let pos = frame
                                .shapes
                                .iter()
                                .find_map(|shape| {
                                    if let egui::Shape::Text(text) = &shape.shape {
                                        let rect =
                                            egui::Rect::from_min_size(text.pos, text.galley.size());
                                        (text.galley.text() == group
                                            && rect.intersects(shape.clip_rect))
                                        .then_some(rect.center())
                                    } else {
                                        None
                                    }
                                })
                                .expect("capture rail header");
                            frame_events = vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: egui::PointerButton::Primary,
                                    pressed: true,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ];
                            clicked = true;
                        }
                    } else if i == 4 && clicked {
                        let pos = ctx.input(|input| input.pointer.interact_pos()).unwrap();
                        frame_events = vec![egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        }];
                    }
                    if i == 8 {
                        if group.is_some() {
                            assert!(
                                inspector::insert_menu::active(&ctx, app.editor.as_ref().unwrap())
                                    .is_some()
                            );
                        }
                        let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                        let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                        exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures)
                            .unwrap();
                        image::DynamicImage::ImageRgba8(pixels)
                            .to_rgb8()
                            .save(folder.join(format!("insert-{name}-{}.jpg", size.x as u32)))
                            .unwrap();
                    }
                    frame.drop_without_applying_deltas();
                }
            }
        }
    }

    #[test]
    fn workspace_switch_preserves_layers_and_draws_both_layouts() {
        assert_eq!(MotionApp::default().workspace_theme, theme::WorkspaceTheme::Exocore);
        assert_eq!(editor_panel_order(theme::WorkspaceTheme::Exocore), [EditorPanel::Header, EditorPanel::CommandBar, EditorPanel::Timeline, EditorPanel::Rails]);
        assert_eq!(editor_panel_order(theme::WorkspaceTheme::Classic), [EditorPanel::Rails, EditorPanel::Header, EditorPanel::Timeline, EditorPanel::CommandBar]);
        for size in [Vec2::new(360., 780.), Vec2::new(768., 1024.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            let mut app = editor();
            let layers = serde_json::to_value(&app.editor.as_ref().unwrap().layers).unwrap();
            for workspace in [theme::WorkspaceTheme::Exocore, theme::WorkspaceTheme::Classic, theme::WorkspaceTheme::Exocore] {
                app.workspace_theme = workspace;
                for mode in [theme::ThemeMode::Dark, theme::ThemeMode::Light] {
                    app.theme_mode = mode;
                    app.apply_theme(&ctx);
                    for _ in 0..2 { render_size(&ctx, &mut app, size, vec![]); }
                    for tab in [InspectorTab::LayerActions, InspectorTab::Transform, InspectorTab::Effects, InspectorTab::Add] {
                        let st = app.editor.as_mut().unwrap();
                        st.tab = tab;
                        st.inspector_open = true;
                        render_size(&ctx, &mut app, size, vec![]);
                    }
                    assert_eq!(serde_json::to_value(&app.editor.as_ref().unwrap().layers).unwrap(), layers);
                }
            }
        }
    }

    #[test]
    fn workspace_original_phone_tabs_use_real_native_editor_state() {
        use crate::mobile::ExocoreView;
        let ctx=egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        let mut app=editor();
        app.workspace_theme=theme::WorkspaceTheme::Exocore;
        app.theme_mode=theme::ThemeMode::Dark;
        app.apply_theme(&ctx);
        let size=Vec2::new(360.,780.);
        let layers=serde_json::to_value(&app.editor.as_ref().unwrap().layers).unwrap();
        let key=egui::Id::unique(("exocore-workbench-tab", &app.editor.as_ref().unwrap().project.id));
        for (title,expected) in [("Timeline",ExocoreView::Timeline),("Properties",ExocoreView::Properties),("Insert",ExocoreView::Insert),("Canvas",ExocoreView::Canvas)] {
            let labels=render_size(&ctx,&mut app,size,vec![]);
            let pos=labels.iter().find(|(s,_)|s==title).unwrap_or_else(||panic!("missing tab {title}")).1.center();
            phone_gesture(&ctx,&mut app,size,pos,pos);
            assert_eq!(ctx.data(|d|d.get_temp::<ExocoreView>(key)),Some(expected));
        }
        assert_eq!(serde_json::to_value(&app.editor.as_ref().unwrap().layers).unwrap(),layers);
    }

    #[test]
    fn workspace_theme_picker_expands_selects_and_collapses() {
        for size in [Vec2::new(360.,780.),Vec2::new(1280.,800.)] {
            let ctx=egui::Context::default();
            let mut app=MotionApp::default();
            app.settings_open=true;
            app.theme_mode=theme::ThemeMode::Dark;
            let mut frame = 0;
            let mut render = |app:&mut MotionApp,events:Vec<egui::Event>| {
                frame+=1;
                app.apply_theme(&ctx);
                let out=ctx.run_pass(egui::RawInput {screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,size)),time:Some(frame as f64*0.12),events,..Default::default()},|ctx| {draw_settings_drawer(ctx,app,false);});
                let labels=out.shapes.iter().filter_map(|s|match &s.shape {egui::Shape::Text(t)=> {let rect=egui::Rect::from_min_size(t.pos,t.galley.size());rect.intersects(s.clip_rect).then_some((t.galley.text().to_owned(),rect.center()))},_=>None}).collect::<Vec<_>>();
                out.drop_without_applying_deltas();
                labels
            };
            let mut click=|app:&mut MotionApp,label:&str| {
                for _ in 0..2 {render(app,vec![]);}
                let labels=render(app,vec![]);
                let pos=labels.iter().find(|(s,_)|s==label).unwrap_or_else(||panic!("Missing {label} at {size:?}")).1;
                for pressed in [true,false] {render(app,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE}]);}
                render(app,vec![])
            };
            assert!(!app.themes_open);
            let labels=click(&mut app,"Themes");
            assert!(app.themes_open && labels.iter().any(|(s,_)|s=="Classic"));
            let labels=click(&mut app,"Classic");
            assert_eq!(app.workspace_theme,theme::WorkspaceTheme::Classic);
            assert!(labels.iter().any(|(s,_)|s=="Active: Classic"));
            let labels=click(&mut app,"Themes");
            assert!(!app.themes_open && labels.iter().any(|(s,_)|s=="Active: Classic"));
            assert!(!labels.iter().any(|(s,_)|s=="Exocore"||s=="Classic"));
            click(&mut app,"Open");
            assert!(app.themes_open);
            click(&mut app,"Exocore");
            assert_eq!(app.workspace_theme,theme::WorkspaceTheme::Exocore);
            click(&mut app,"Close");
            assert!(!app.themes_open && app.settings_open);
        }
    }

    #[test]
    fn workspace_native_3d_previews_and_commit() {
        use std::{collections::HashMap, sync::Arc};
        let folder = std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(std::path::PathBuf::from);
        if let Some(folder) = &folder { std::fs::create_dir_all(folder).unwrap(); }
        for size in [Vec2::new(360., 780.), Vec2::new(1280., 800.)] {
            for workspace in [theme::WorkspaceTheme::Exocore, theme::WorkspaceTheme::Classic] {
                for tracks in [false, true] {
                    let ctx = egui::Context::default();
                    if size.x < 500. { ctx.set_os(egui::os::OperatingSystem::Android); }
                    let mut app = editor();
                    app.workspace_theme = workspace;
                    app.theme_mode = theme::ThemeMode::Dark;
                    app.apply_theme(&ctx);
                    let state = app.editor.as_mut().unwrap();
                    let prior = state.layers.len();
                    crate::spatial::qa_open_character(state);
                    let studio = state.studio.as_mut().unwrap();
                    if tracks { studio.toggle_tracks(); } else if size.x < 500. { studio.set_sample_folded(false); }
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
                    for i in 0..6 {
                        let frame = ctx.run_ui(egui::RawInput {screen_rect: Some(screen), time: Some(i as f64 * 0.16), ..Default::default()}, |ui| app.editor_ui(ui, &ctx, 0.016));
                        for (&id, deltas) in &frame.textures_delta.set {
                            for delta in deltas {
                                let egui::ImageData::Color(im) = &delta.image;
                                if let Some([x, y]) = delta.pos {
                                    if let Some(dst) = textures.get_mut(&id) {
                                        let dst = Arc::make_mut(dst);
                                        for j in 0..im.height() { for k in 0..im.width() { dst[(x+k, y+j)] = im[(k,j)]; } }
                                    }
                                } else { textures.insert(id, im.clone()); }
                            }
                        }
                        if i == 5 {
                            let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                            assert!(meshes.iter().all(|m| match &m.primitive { egui::epaint::Primitive::Mesh(mesh) => mesh.is_valid() && mesh.vertices.iter().all(|v| v.pos.is_finite()), _=> true }));
                            if let Some(folder) = &folder {
                                let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                                exomotion_raster::compose(&mut pixels, [0,0,0,255], &meshes, &textures).unwrap();
                                image::DynamicImage::ImageRgba8(pixels).to_rgb8().save(folder.join(format!("{}-3d-{}-{}.jpg", workspace.label(), if tracks {"tracks"} else {"studio"}, size.x as u32))).unwrap();
                            }
                        }
                        frame.drop_without_applying_deltas();
                    }
                    let done = phone_label(&ctx, &mut app, size, "Done");
                    phone_gesture(&ctx, &mut app, size, done, done);
                    let state = app.editor.as_ref().unwrap();
                    assert!(state.studio.is_none(), "{workspace:?} must commit the native 3D scene");
                    assert_eq!(state.layers.len(), prior + 1);
                    assert!(state.selected().unwrap().model.is_some());
                }
            }
        }
    }

    #[test]
    fn workspace_sprite_animator_preview_capture() {
        use std::{collections::HashMap, sync::Arc};
        let folder=std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(std::path::PathBuf::from);
        if let Some(folder)=&folder { std::fs::create_dir_all(folder).unwrap(); }
        // Native full editor workspaces, plus an extended mobile inspector
        // capture showing the actual sequence and lower timing controls.
        for (size, focused, suffix) in [
            (Vec2::new(390.,844.),false,"mobile"),
            (Vec2::new(1280.,800.),false,"desktop"),
            (Vec2::new(390.,1120.),true,"sequence-panel"),
        ] {
            let ctx=egui::Context::default();
            if size.x<500. {ctx.set_os(egui::os::OperatingSystem::Android);}
            let mut app=editor();
            app.workspace_theme=theme::WorkspaceTheme::Exocore;
            app.theme_mode=theme::ThemeMode::Dark;
            app.project_name="Sprite Animator · Run Cycle".into();
            app.apply_theme(&ctx);
            {
                let state=app.editor.as_mut().unwrap();
                state.layers.clear();
                state.project.tracks.clear();
                state.project.media.clear();
                state.project.title=app.project_name.clone();
                state.show_grid=false;
                inspector::sprite_animation_ui::capture_fixture(&ctx,state);
                app.inspector_selection=state.selected_layer.clone();
                if size.x<500. {
                    crate::mobile::select_exocore_view(&ctx,state,crate::mobile::ExocoreView::Properties);
                }
            }
            let screen=egui::Rect::from_min_size(egui::Pos2::ZERO,size);
            let mut textures=HashMap::<egui::TextureId,Arc<egui::ColorImage>>::new();
            for i in 0..6 {
                let frame=ctx.run_ui(egui::RawInput {
                    screen_rect:Some(screen), time:Some(i as f64*0.16), ..Default::default()
                },|ui| {
                    if focused {
                        inspector::draw(ui,app.editor.as_mut().unwrap());
                    } else {
                        app.editor_ui(ui,&ctx,0.016);
                    }
                });
                for (&id,deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im)=&delta.image;
                        if let Some([x,y])=delta.pos {
                            if let Some(dst)=textures.get_mut(&id) {
                                let dst=Arc::make_mut(dst);
                                for j in 0..im.height(){for k in 0..im.width(){dst[(x+k,y+j)]=im[(k,j)];}}
                            }
                        } else {textures.insert(id,im.clone());}
                    }
                }
                if i==5 {
                    assert_eq!(app.editor.as_ref().unwrap().tab,InspectorTab::ImageStudio);
                    assert!(frame.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("Image tools"))),
                        "Sprite Animator page must be visible in {suffix}");
                    if suffix=="mobile" {
                        let visible=frame.shapes.iter().filter_map(|sh|match &sh.shape{
                            egui::Shape::Text(t)=>{
                                let rect=egui::Rect::from_min_size(t.pos,t.galley.size());
                                (rect.intersects(sh.clip_rect)&&screen.contains(rect.center())).then_some(t.galley.text().to_owned())
                            },_=>None
                        }).collect::<Vec<_>>();
                        for title in ["Sprite Picker","Add pose","Create GIF"]{
                            assert!(visible.iter().any(|v|v==title),"{title} must be visible without scrolling: {visible:?}");
                        }
                        assert!(visible.iter().any(|v|v.starts_with('#')),"Detected pose cards must be visible");
                        assert!(!visible.iter().any(|v|v=="Timeline"||v=="Canvas"),"Full picker must replace editor chrome");
                    }
                    let meshes=ctx.tessellate(frame.shapes.clone(),frame.pixels_per_point);
                    assert!(meshes.iter().all(|m|match &m.primitive{
                        egui::epaint::Primitive::Mesh(mesh)=>mesh.is_valid()&&mesh.vertices.iter().all(|v|v.pos.is_finite()),_=>true
                    }));
                    if let Some(folder)=&folder {
                        let mut pixels=image::RgbaImage::new(size.x as u32,size.y as u32);
                        exomotion_raster::compose(&mut pixels,[0,0,0,255],&meshes,&textures).unwrap();
                        image::DynamicImage::ImageRgba8(pixels).to_rgb8()
                            .save(folder.join(format!("sprite-animator-{suffix}.jpg"))).unwrap();
                    }
                }
                frame.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    fn workspace_native_previews() {
        use std::{collections::HashMap, sync::Arc};
        let Some(folder) = std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(std::path::PathBuf::from) else { return; };
        std::fs::create_dir_all(&folder).unwrap();
        for size in [Vec2::new(360., 780.), Vec2::new(1280., 800.)] {
            for workspace in [theme::WorkspaceTheme::Exocore, theme::WorkspaceTheme::Classic] {
                let pages: &[&str] = if workspace == theme::WorkspaceTheme::Exocore && size.x < 500. {
                     &["home","settings","settings-themes","editor","timeline","properties","insert"]
                } else if workspace == theme::WorkspaceTheme::Exocore {
                     &["home","settings","settings-themes","editor","insert"]
                } else {
                     &["home","settings","settings-themes","editor"]
                };
                for &page in pages {
                    let ctx = egui::Context::default();
                    if size.x < 500. { ctx.set_os(egui::os::OperatingSystem::Android); }
                    let mut app = editor();
                    app.workspace_theme = workspace;
                    app.theme_mode = theme::ThemeMode::Dark;
                    app.feed.reduced = true;
                    app.apply_theme(&ctx);
                    let editing = matches!(page,"editor"|"timeline"|"properties"|"insert");
                    if !editing { app.page = ProjectPage::Home; }
                    app.settings_open = matches!(page,"settings"|"settings-themes");
                    app.themes_open = page == "settings-themes";
                    if editing && workspace == theme::WorkspaceTheme::Exocore {
                        use crate::mobile::ExocoreView;
                        let view=match page {"timeline"=>ExocoreView::Timeline,"properties"=>ExocoreView::Properties,"insert"=>ExocoreView::Insert,_=>ExocoreView::Canvas};
                        if size.x<500. {
                            let st=app.editor.as_mut().unwrap();
                            // Start with a stable selection as after an actual frame;
                            // opening Canvas must not be overridden by first-selection sync.
                            app.inspector_selection=st.selected_layer.clone();
                            crate::mobile::select_exocore_view(&ctx,st,view);
                        }
                        else if page=="insert" {let st=app.editor.as_mut().unwrap();st.tab=InspectorTab::Add;st.inspector_open=true;app.inspector_selection=st.selected_layer.clone();}
                    }
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
                    for i in 0..6 {
                        let frame = ctx.run_ui(egui::RawInput {screen_rect: Some(screen), time: Some(i as f64 * 0.16), ..Default::default()}, |ui| {
                            if editing { app.editor_ui(ui, &ctx, 0.016); } else { app.home_ui(ui, &ctx); }
                        });
                        for (&id, deltas) in &frame.textures_delta.set {
                            for delta in deltas {
                                let egui::ImageData::Color(im) = &delta.image;
                                if let Some([x, y]) = delta.pos {
                                    if let Some(dst) = textures.get_mut(&id) {
                                        let dst = Arc::make_mut(dst);
                                        for j in 0..im.height() { for k in 0..im.width() { dst[(x+k, y+j)] = im[(k,j)]; } }
                                    }
                                } else { textures.insert(id, im.clone()); }
                            }
                        }
                        if i == 5 {
                            if editing && workspace == theme::WorkspaceTheme::Exocore && size.x < 500. {
                                use crate::mobile::ExocoreView;
                                let expected = match page {"timeline"=>ExocoreView::Timeline,"properties"=>ExocoreView::Properties,"insert"=>ExocoreView::Insert,_=>ExocoreView::Canvas};
                                let key=egui::Id::unique(("exocore-workbench-tab",&app.editor.as_ref().unwrap().project.id));
                                assert_eq!(ctx.data(|d|d.get_temp::<ExocoreView>(key)),Some(expected),"capture must display the requested tab");
                            }
                            let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                            let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                            exomotion_raster::compose(&mut pixels, [0,0,0,255], &meshes, &textures).unwrap();
                            image::DynamicImage::ImageRgba8(pixels).to_rgb8().save(folder.join(format!("{}-{page}-{}.jpg", workspace.label(), size.x as u32))).unwrap();
                        }
                        frame.drop_without_applying_deltas();
                    }
                }
            }
        }
    }

    #[test]
    fn workspace_world_scroll_native_screenshots() {
        use base64::Engine;
        use std::{collections::HashMap, sync::Arc};
        let Some(folder) = std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(std::path::PathBuf::from) else { return; };
        std::fs::create_dir_all(&folder).unwrap();

        // Original, periodic QA artwork. No game textures, references or logos.
        let far = image::RgbaImage::from_fn(160, 90, |x, y| {
            let a = x as f32 / 160. * std::f32::consts::TAU;
            let ridge = (48. + 12. * a.cos() + 4. * (a * 3.).cos()) as u32;
            let hill = (67. + 7. * (a * 2. + 0.6).cos()) as u32;
            let sun = (x as i32 - 114).pow(2) + (y as i32 - 24).pow(2) < 11_i32.pow(2);
            image::Rgba(if y >= hill {
                [30, 82, 93, 255]
            } else if y >= ridge {
                [70, 115, 142, 255]
            } else if sun {
                [255, 210, 142, 255]
            } else if y > 36 {
                [217, 171, 155, 255]
            } else if y > 20 {
                [238, 194, 160, 255]
            } else {
                [87, 138, 171, 255]
            })
        });
        let near = image::RgbaImage::from_fn(160, 22, |x, y| {
            use image::Rgba;
            if y < 4 {
                Rgba(if x % 8 < 3 { [205, 199, 115, 255] } else { [123, 168, 107, 255] })
            } else if y < 8 {
                Rgba([55, 100, 81, 255])
            } else if y > 13 && (x % 20 > 14 || y > 18 && x % 10 < 4) {
                Rgba([90, 85, 89, 255])
            } else {
                Rgba([128, 115, 102, 255])
            }
        });
        let fixture = std::env::var_os("EXOMOTION_SONIC_PACK_FIXTURE").map(|root| {
            let root = std::path::PathBuf::from(root);
            if root.join("Sonic-Packs").is_dir() { root.join("Sonic-Packs") } else { root }
        });
        let mut strips = vec![
            ("Far hills · slow parallax".to_owned(), image::imageops::resize(&far, 640, 360, image::imageops::FilterType::Nearest), [0.5, 0.5], [1., 1.], Some(crate::world_scroll::Settings { rate: 0.08, phase: 0., tiles: 1, pixel_snap: true, camera_extend: true })),
            ("Ground · loop strip".to_owned(), image::imageops::resize(&near, 640, 88, image::imageops::FilterType::Nearest), [0.5, 0.87], [1., 0.26], Some(crate::world_scroll::Settings { rate: 0.65, phase: 0.15, tiles: 2, pixel_snap: true, camera_extend: true })),
        ];
        if let Some(root) = &fixture {
            let world = root.join("worlds/green-hill-sonic-1");
            let load = |name: &str| {
                let im = image::open(world.join(name)).unwrap().into_rgba8();
                image::imageops::resize(&im, im.width() / 3, im.height() / 3, image::imageops::FilterType::Nearest)
            };
            strips.clear();
            strips.push(("Green Hill · Sky".into(), load("sky.webp"), [0.5, 0.5], [1., 1.], None));
            for (name, rate) in [("cloud1", 0.015), ("cloud2", 0.02), ("cloud3", 0.025), ("mountain", 0.035), ("waterfall", 0.04), ("water", 0.045)] {
                strips.push((format!("Parallax · {name}"), load(&format!("{name}.webp")), [0.5, 0.5], [1.125, 1.], Some(crate::world_scroll::Settings { rate, phase: 0., tiles: 1, pixel_snap: true, camera_extend: true })));
            }
            strips.push(("World · seamless 768 px tile".into(), load("seamless-foreground-tile.webp"), [0.5, 0.5], [1.2, 1.], Some(crate::world_scroll::Settings { rate: 0.65, phase: 0.15, tiles: 3, pixel_snap: true, camera_extend: true })));
            // The UI screenshot is one frame, so use the actual source GIF's first
            // image as a stationary reference pose while inspecting world settings.
            let pose = image::open(root.join("characters/sonic/animations/01-run.gif")).unwrap().into_rgba8();
            strips.push(("Sonic · run reference pose".into(), pose, [0.39, 0.623], [0.19, 246. / 720.], None));
        }
        for size in [Vec2::new(390., 844.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            if size.x < 500. { ctx.set_os(egui::os::OperatingSystem::Android); }
            let mut app = editor();
            app.workspace_theme = theme::WorkspaceTheme::Exocore;
            app.theme_mode = theme::ThemeMode::Dark;
            app.apply_theme(&ctx);
            app.project_name = if fixture.is_some() { "Sonic Packs • Green Hill".into() } else { "Coastal Trail • World Scroll".into() };
            let s = app.editor.as_mut().unwrap();
            s.project.title = app.project_name.clone();
            s.project.width = 640;
            s.project.height = 360;
            s.layers.clear();
            s.project.tracks.clear();
            s.image_previews.clear();
            let mut ground_id = None;
            for (name, picture, center, scale, settings) in &strips {
                let mut bytes = std::io::Cursor::new(Vec::new());
                picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
                s.add_layer(LayerKind::Media, name.as_str(), "Rectangle", Color32::WHITE);
                let id = s.selected_layer.clone().unwrap();
                let l = s.selected_mut().unwrap();
                l.source = Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes.into_inner())).into());
                l.position = *center;
                l.scale = *scale;
                l.media_display.fit = state::FillMediaFit::Stretch;
                if let Some(cfg) = settings {
                    crate::world_scroll::configure(s, &id, Some(*cfg), false).unwrap();
                    if cfg.tiles > 1 { ground_id = Some(id); }
                }
            }
            s.select_layer(ground_id);
            s.tab = InspectorTab::WorldScroll;
            s.inspector_open = true;
            s.show_grid = false;
            s.seek(1.25);
            app.inspector_selection = s.selected_layer.clone();
            if size.x < 500. {
                crate::mobile::select_exocore_view(&ctx, s, crate::mobile::ExocoreView::Properties);
            }
            load_project_images(&ctx, s, 640);
            let mut textures = HashMap::<egui::TextureId, Arc<egui::ColorImage>>::new();
            for i in 0..6 {
                let frame = ctx.run_ui(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    time: Some(i as f64 * 0.16), ..Default::default()
                }, |ui| app.editor_ui(ui, &ctx, 0.016));
                for (&id, deltas) in &frame.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(im) = &delta.image;
                        if let Some([x, y]) = delta.pos {
                            if let Some(dst) = textures.get_mut(&id) {
                                let dst = Arc::make_mut(dst);
                                for j in 0..im.height() { for k in 0..im.width() { dst[(x+k, y+j)] = im[(k,j)]; } }
                            }
                        } else { textures.insert(id, im.clone()); }
                    }
                }
                if i == 5 {
                    let labels = frame.shapes.iter().filter_map(|sh| match &sh.shape {
                        egui::Shape::Text(t) => Some(t.galley.text()),
                        _ => None,
                    }).collect::<Vec<_>>();
                    assert!(labels.iter().any(|t| t.contains("World Scroll")));
                    assert!(labels.iter().any(|t| t.contains("Apply scroll")));
                    let state = app.editor.as_ref().unwrap();
                    assert_eq!(state.tab, InspectorTab::WorldScroll);
                    assert_eq!(state.selected().unwrap().media_display.world_scroll.unwrap().tiles, if fixture.is_some() { 3 } else { 2 });
                    let meshes = ctx.tessellate(frame.shapes.clone(), frame.pixels_per_point);
                    let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
                    exomotion_raster::compose(&mut pixels, [0,0,0,255], &meshes, &textures).unwrap();
                    image::DynamicImage::ImageRgba8(pixels).to_rgb8()
                        .save(folder.join(format!("Exocore-world-scroll-{}.jpg", size.x as u32))).unwrap();
                }
                frame.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    fn inspector_tabs_render_in_both_themes_and_widths() {
        for (width, light) in [(900., true), (1440., false)] {
            let ctx = egui::Context::default();
            if light {
                theme::apply_light(&ctx)
            } else {
                theme::apply(&ctx)
            }
            let mut app = editor();
            render(&ctx, &mut app, width, vec![]);
            for tab in [
                InspectorTab::LayerActions,
                InspectorTab::Info,
                InspectorTab::ColorFill,
                InspectorTab::Blending,
                InspectorTab::BorderShadow,
                InspectorTab::EditShape,
                InspectorTab::Speed,
                InspectorTab::Audio,
                InspectorTab::Transform,
                InspectorTab::Camera,
                InspectorTab::Effects,
                InspectorTab::Browser,
                InspectorTab::Presets,
                InspectorTab::Add,
                InspectorTab::Drawing,
            ] {
                for k in 0..4 {
                    let state = app.editor.as_mut().unwrap();
                    state.tab = tab;
                    state.add_tab = [
                        AddSubTab::Shape,
                        AddSubTab::Object,
                        AddSubTab::Audio,
                        AddSubTab::Media,
                    ][k];
                    state.transform_subtab = [
                        TransformSubTab::Position,
                        TransformSubTab::Rotation,
                        TransformSubTab::Scale,
                        TransformSubTab::Skew,
                    ][k];
                    state.border_shadow_tab = [
                        BorderShadowTab::Stroke,
                        BorderShadowTab::Border,
                        BorderShadowTab::Shadow,
                    ][k % 3];
                    state.selected_mut().unwrap().fill_mode = [
                        FillMode::Solid,
                        FillMode::Gradient,
                        FillMode::Media,
                        FillMode::None,
                    ][k];
                    let labels = render(&ctx, &mut app, width, vec![]);
                    assert!(
                        labels
                            .iter()
                            .any(|(_, r)| r.center().x > width - 310.0 && r.center().y < 42.0),
                        "{tab:?} {labels:?}"
                    );
                }
            }
        }
    }
    #[test]
    #[ignore = "native desktop/mobile SDK UI capture, requires wgpu"]
    fn capture_open_effects_sdk() {
        use eframe::egui::epaint::{ImageData, Primitive};
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/sdk-qa");
        std::fs::create_dir_all(&dir).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let prior = std::env::var_os("EXOMOTION_EFFECTS_DIR");
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                if let Some(v) = self.0.take() {
                    std::env::set_var("EXOMOTION_EFFECTS_DIR", v)
                } else {
                    std::env::remove_var("EXOMOTION_EFFECTS_DIR");
                }
                crate::custom_effects::invalidate();
            }
        }
        let _restore = Restore(prior);
        std::env::set_var("EXOMOTION_EFFECTS_DIR", folder.path().join("effects"));
        crate::custom_effects::invalidate();
        let src_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ExoMotion/effects");
        let sources = std::fs::read_dir(src_path)
            .unwrap()
            .map(|entry| {
                let files = std::fs::read_dir(entry.unwrap().path())
                    .unwrap()
                    .map(|entry| {
                        let entry = entry.unwrap();
                        (
                            entry.file_name().to_string_lossy().into_owned(),
                            std::fs::read(entry.path()).unwrap(),
                        )
                    })
                    .collect();
                crate::custom_effects::decode(files).unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            crate::custom_effects::install(&sources, false)
                .unwrap()
                .len(),
            15
        );
        let installed = crate::custom_effects::scan().unwrap().0;
        let mut custom = installed
            .iter()
            .find(|s| s.manifest.folder_name == "rgb_split")
            .unwrap()
            .clone();
        custom.manifest.id = "local.exomotion.qa_rgb".into();
        custom.manifest.folder_name = "qa_rgb".into();
        custom.manifest.name = "My RGB Split".into();
        custom.manifest.created_by = "user".into();
        custom.files.insert(
            "effect.json".into(),
            serde_json::to_vec(&custom.manifest).unwrap(),
        );
        crate::custom_effects::install(&[custom.clone()], false).unwrap();
        assert_eq!(installed.len(), 15);
        let package = crate::custom_effects::package(&installed).unwrap();
        std::fs::write(dir.join("ExoMotion-15-Sample-Effects.exoplugins"), package).unwrap();
        for (w, h) in [(360, 780), (1280, 800)] {
            for mode in ["home", "browser", "library", "studio", "custom"] {
                let studio = mode == "studio";
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut app = editor();
                let st = app.editor.as_mut().unwrap();
                st.tab = InspectorTab::Browser;
                st.inspector_open = true;
                st.effect_search = String::new();
                st.effect_browser_category = None;
                if mode == "custom" {
                    st.tab = InspectorTab::Effects;
                    crate::custom_effects::apply_to_layer(st, &custom.manifest.id).unwrap();
                    st.selected_mut().unwrap().effects[0].strength = 0.75;
                }
                app.inspector_selection = st.selected_layer.clone();
                crate::custom_effects::ui::captured_library(&ctx, mode == "library");
                if studio {
                    crate::custom_effects::ui::captured_studio(
                        &ctx,
                        installed
                            .iter()
                            .find(|s| s.manifest.folder_name == "rgb_split")
                            .unwrap()
                            .clone(),
                    );
                }
                let size = egui::vec2(w as f32, h as f32);
                let mut textures =
                    std::collections::HashMap::<egui::TextureId, egui::ColorImage>::new();
                for n in 0..6 {
                    let out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            time: Some(n as f64 * 0.14),
                            ..Default::default()
                        },
                        |ui| {
                            if mode == "home" {
                                app.page = ProjectPage::Home;
                                app.home_ui(ui, &ctx);
                            } else {
                                app.editor_ui(ui, &ctx, 0.016);
                            }
                        },
                    );
                    for (id, deltas) in &out.textures_delta.set {
                        for delta in deltas {
                            let ImageData::Color(src) = &delta.image;
                            if let Some([x, y]) = delta.pos {
                                let dst = textures.get_mut(id).unwrap();
                                for row in 0..src.height() {
                                    for col in 0..src.width() {
                                        dst[(x + col, y + row)] = src[(col, row)];
                                    }
                                }
                            } else {
                                textures.insert(*id, src.as_ref().clone());
                            }
                        }
                    }
                    if n == 5 {
                        let mut image = image::RgbaImage::new(w, h);
                        for prim in ctx.tessellate(out.shapes.clone(), out.pixels_per_point) {
                            if let Primitive::Mesh(m) = prim.primitive {
                                if let Some(tex) = textures.get(&m.texture_id) {
                                    for tri in m.indices.chunks_exact(3) {
                                        let v = [0, 1, 2].map(|i| m.vertices[tri[i] as usize]);
                                        crate::export::raster(
                                            &mut image,
                                            tex,
                                            prim.clip_rect.intersect(egui::Rect::from_min_size(
                                                egui::Pos2::ZERO,
                                                size,
                                            )),
                                            v,
                                        );
                                    }
                                }
                            }
                        }
                        image.save(dir.join(format!("SDK-{mode}-{w}.png"))).unwrap();
                    }
                    out.drop_without_applying_deltas();
                }
                if mode == "custom" {
                    let labels = render_size(&ctx, &mut app, size, vec![]);
                    let find = |t: &str| {
                        labels
                            .iter()
                            .find(|(s, _)| s == t)
                            .unwrap_or_else(|| panic!("missing {t}: {labels:?}"))
                            .1
                    };
                    let name = find("Strength");
                    let val = find("0.60");
                    let ruler = name.center().lerp(val.center(), 0.5);
                    let initial = app.editor.as_ref().unwrap().selected().unwrap().effects[0]
                        .parameters["strength"]
                        .as_f64()
                        .unwrap();
                    phone_gesture(&ctx, &mut app, size, ruler, ruler + Vec2::X * 20.);
                    let edited = app.editor.as_ref().unwrap().selected().unwrap().effects[0]
                        .parameters["strength"]
                        .as_f64()
                        .unwrap();
                    assert!(edited < initial, "{size:?} changed {initial} -> {edited}");
                    // The ruler must not edit a value on a vertical scroll.
                    phone_gesture(&ctx, &mut app, size, ruler, ruler - Vec2::Y * 35.);
                    assert_eq!(
                        app.editor.as_ref().unwrap().selected().unwrap().effects[0].parameters
                            ["strength"]
                            .as_f64()
                            .unwrap(),
                        edited
                    );
                    assert!(
                        app.editor.as_ref().unwrap().selected().unwrap().effects[0]
                            .keyframes
                            .is_empty()
                    );
                    // The actual shared inspector stores the selected parameter, and
                    // its rail uses the same fixed coordinate layout as native effects.
                    assert_eq!(app.editor.as_ref().unwrap().effect_ui.param, "strength");
                    let st = app.editor.as_mut().unwrap();
                    let effect = &mut st.selected_mut().unwrap().effects[0];
                    assert_eq!(effect.strength, 0.75);
                    assert_eq!(effect.effect_type, format!("custom:{}", custom.manifest.id));
                    // Toggle a real key using the same diamond rail as Brightness /
                    // Contrast, then scrub to another frame and use the ruler again.
                    let title = find("My RGB Split");
                    let key = egui::pos2(title.left() - 65., title.center().y + 12.);
                    phone_gesture(&ctx, &mut app, size, key, key);
                    assert_eq!(
                        app.editor.as_ref().unwrap().selected().unwrap().effects[0].keyframes
                            ["strength"]
                            .len(),
                        1
                    );
                    let st = app.editor.as_mut().unwrap();
                    st.seek(st.selected().unwrap().start_sec + 0.5);
                    for _ in 0..3 {
                        render_size(&ctx, &mut app, size, vec![]);
                    }
                    phone_gesture(&ctx, &mut app, size, ruler, ruler - Vec2::X * 20.);
                    let effect = &app.editor.as_ref().unwrap().selected().unwrap().effects[0];
                    let keys = &effect.keyframes["strength"];
                    assert_eq!(keys.len(), 2, "{size:?} {keys:?}");
                    assert_eq!(keys[0].frame, 0);
                    assert_eq!(keys[1].frame, 30);
                    assert!(keys[1].value.as_f64().unwrap() > keys[0].value.as_f64().unwrap());
                    let first = crate::custom_effects::render(
                        &custom,
                        &crate::custom_effects::sample(),
                        effect,
                        0.,
                        60.,
                        1.,
                    )
                    .unwrap();
                    let last = crate::custom_effects::render(
                        &custom,
                        &crate::custom_effects::sample(),
                        effect,
                        30.,
                        60.,
                        1.,
                    )
                    .unwrap();
                    assert_ne!(
                        first.as_raw(),
                        last.as_raw(),
                        "SDK keyframe values must change real GPU output"
                    );
                    // The easing rail opens the native animation graph.
                    let curve = key + Vec2::Y * 72.;
                    phone_gesture(&ctx, &mut app, size, curve, curve);
                    let labels = render_size(&ctx, &mut app, size, vec![]);
                    assert!(
                        labels.iter().any(|(s, _)| s.contains("Curve")
                            || s.contains("Easing")
                            || s.contains("Linear")
                            || s.contains("Bézier")),
                        "{size:?} {labels:?}"
                    );
                }
            }
        }
    }
}
