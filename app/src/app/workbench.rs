//! Original Exocore desktop workbench. Native state and actions are shared with Classic.
use super::*;
use crate::state::InspectorTab;
use crate::widgets::Icon;

pub(super) fn home_navigation(ui: &mut egui::Ui, app: &mut MotionApp) {
    let p = theme::palette();
    let area = ui.available_rect_before_wrap();
    let mut nav = area;
    if app.remote.active() {
        let badge_width = 174.0_f32.min(area.width()*0.32);
        nav.max.x -= badge_width;
        let badge=egui::Rect::from_min_max(egui::pos2(nav.right(),area.top()),area.max);
        app.remote.badge(ui,badge,false);
    }
    ui.scope_builder(egui::UiBuilder::new().max_rect(nav),|ui| {
        ui.set_clip_rect(nav.intersect(ui.clip_rect()));
        egui::ScrollArea::horizontal().id_salt("exo-home-navigation").show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(30.), egui::Sense::hover());
                widgets::paint_icon(ui.painter(), Icon::Brand, mark.shrink(2.), p.text);
                ui.label(RichText::new("ExoMotion").font(theme::font_bold(18.)).color(p.text));
                ui.separator();
                for (page, label) in [(ProjectPage::Home, "Studio"), (ProjectPage::Projects, "Projects"), (ProjectPage::Templates, "Resources"), (ProjectPage::Tutorials, "Learn")] {
                    if ui.add_sized([80.,36.], egui::Button::selectable(app.page == page, RichText::new(label).font(theme::font_semibold(13.)))).clicked() {
                        if app.page != page { app.search_text.clear(); app.library.cancel(); app.status.clear(); }
                        app.page = page;
                    }
                }
                ui.separator();
                if ui.add_sized([104.,36.], egui::Button::new(RichText::new("New project").color(p.accent_text).strong()).fill(p.accent).corner_radius(5)).clicked() { app.create_dialog = true; }
            });
        });
    });
}

pub(super) fn command_bar(ui: &mut egui::Ui, state: &mut EditorState, leave: &mut bool, inspector: &mut bool) {
    let p = theme::palette();
    egui::ScrollArea::horizontal().id_salt("exo-command-strip").show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if ui.button("‹ Projects").clicked() { *leave = true; }
            ui.separator();
            let insert = state.inspector_open && state.tab == InspectorTab::Add;
            if ui.add_sized([80.,32.], egui::Button::new(RichText::new("+ Insert").strong().color(p.accent_text)).fill(p.accent).corner_radius(5)).clicked() {
                state.inspector_open = !insert;
                if !insert { state.tab = InspectorTab::Add; }
                *inspector = state.inspector_open;
            }
            if ui.add_sized([80.,32.], egui::Button::selectable(state.inspector_open && !insert, "Properties")).clicked() {
                state.inspector_open = !state.inspector_open || insert;
                state.tab = InspectorTab::LayerActions;
                *inspector = state.inspector_open;
            }
            ui.separator();
            if ui.add_enabled_ui(!state.undo_stack.is_empty(), |ui| widgets::icon_button(ui, Icon::Undo,false,"Undo")).inner.clicked() {state.undo();}
            if ui.add_enabled_ui(!state.redo_stack.is_empty(), |ui| widgets::icon_button(ui, Icon::Redo,false,"Redo")).inner.clicked(){state.redo();}
            if widgets::icon_button(ui, Icon::Drawing,false,"Open Drawing Mode").clicked() { inspector::open_drawing(state); *inspector = true; }
            if widgets::icon_button(ui, Icon::Grid,state.show_grid,"Toggle grid").clicked() {state.show_grid = !state.show_grid;}
            let menu = widgets::icon_button(ui, Icon::Layers,false,"Layer menu");
            timeline::layer_menu(&menu,state);
            if widgets::icon_button(ui, crate::preview::camera_icon(state.camera_view && !state.null_preview), state.camera_view && !state.null_preview,"Active camera view").clicked(){state.camera_view=state.null_preview || !state.camera_view;state.exit_null_preview();}
            let (null, _) = ui.allocate_exact_size(Vec2::new(50.,30.),egui::Sense::hover());
            let (quality, _) = ui.allocate_exact_size(Vec2::new(45.,30.),egui::Sense::hover());
            crate::preview::view_modes(ui,state,null,quality);
            ui.separator();
            if widgets::icon_button(ui, Icon::Keyframe,false,"Toggle keyframe (K)").clicked(){inspector::keyframe(state);}
            if widgets::icon_button(ui, Icon::Curve,state.transform_curve_open,"Curve editor").clicked(){inspector::open_curve(state);*inspector=state.inspector_open;}
            if ui.add_enabled(!state.canvas_locked,egui::Button::new("−")).clicked(){ state.zoom_pct=state.zoom_pct.saturating_sub(10).max(40); if state.zoom_pct<=100{state.canvas_pan=[0.,0.];}}
            ui.label(RichText::new(format!("{}%", state.zoom_pct)).font(theme::font_mono(11.)).color(p.text_muted));
            if ui.add_enabled(!state.canvas_locked,egui::Button::new("+")).clicked(){state.zoom_pct=state.zoom_pct.saturating_add(10).min(800);}
            if widgets::icon_button(ui, if state.playing {Icon::Pause} else {Icon::PlayOutline},state.playing,"Play / Pause (Space)").clicked(){state.toggle_playback();}
        });
    });
}
