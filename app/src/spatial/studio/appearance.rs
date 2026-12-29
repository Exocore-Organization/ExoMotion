//! Scene appearance uses the normal layer inspector and composition renderer.
//! Keep the isolated draft alive only while the inspector is on screen.
use super::*;
use crate::state::InspectorTab;
use crate::widgets::{self, Icon};

pub(super) fn apply(layer: &mut Layer, style: &Layer) {
    layer.color = style.color;
    layer.color_keyframes.clone_from(&style.color_keyframes);
    layer.fill_mode = style.fill_mode;
    layer.opacity = style.opacity;
    layer.opacity_keyframes.clone_from(&style.opacity_keyframes);
    layer.opacity_easing = style.opacity_easing;
    layer.blend_mode = style.blend_mode;
    layer.effects.clone_from(&style.effects);
}

impl Studio {
    pub(super) fn open_appearance(&mut self, s: &EditorState, tab: InspectorTab) {
        self.seq.playing = None;
        let p = &s.project;
        let mut project = exomotion_shared::project::Project::new(
            "studio",
            "3D Scene",
            p.width,
            p.height,
            p.frame_rate,
        );
        project.duration_frames = p.duration_frames;
        let mut editor = Box::new(EditorState::new(project, None));
        editor.duration_sec = s.duration_sec;
        editor.playhead_sec = s.playhead_sec;
        editor.image_previews.clone_from(&s.image_previews);
        let mut preview = self.model.clone();
        if self.kit.level.is_some() {
            // Keep parent matrices intact. Only the draft preview is isolated.
            let targets = preview.targets(self.kit.level);
            for (part, target) in preview.parts.iter_mut().zip(targets) {
                part.hidden |= !part.group && target == u16::MAX;
            }
            if let Some(layer) = s
                .selected()
                .filter(|layer| self.target.as_ref() == Some(&layer.id))
            {
                editor.layers.push(layer.clone());
            }
        } else {
            editor.group_path.clone_from(&s.group_path);
            editor.layers.clone_from(&s.layers);
        }
        if let Some(id) = self.target.clone() {
            editor.select_layer(Some(id));
            let Some(l) = editor.selected_mut() else {
                self.message = "Layer changed outside the scene. Reopen the scene.".into();
                return;
            };
            l.model = Some(Arc::new(preview));
        } else {
            super::super::insert(&mut editor, &self.name, preview);
            editor.selected_mut().unwrap().orbit = self.pose;
        }
        let l = editor.selected_mut().unwrap();
        l.model_origin_sec = Some(self.seq.origin);
        self.seq.write_camera(l, self.pose);
        if let Some(style) = self.kit.style.as_deref() {
            apply(l, style);
        }
        editor.seek(self.seq.frame as f32 / self.seq.fps);
        editor.tab = tab;
        editor.undo_stack.clear();
        editor.dirty = false;
        self.kit.editor = Some(editor);
    }

    pub(super) fn appearance(&mut self, ui: &mut egui::Ui, s: &EditorState, back: bool) {
        let mut editor = self.kit.editor.take().unwrap();
        let ctx = ui.ctx().clone();
        crate::inspector::effect_browser::Trial::show(&ctx, &mut editor);
        let mut close = false;
        let mobile = crate::mobile::stacked(ctx.content_rect().size());
        let p = crate::theme::palette();
        ui.horizontal(|ui| {
            if ui
                .add_sized([88., 36.], egui::Button::new("Back to 3D"))
                .clicked()
            {
                close = true;
            }
            if mobile
                && (editor.tab == InspectorTab::Browser
                    || editor.expanded_effect.is_some()
                    || editor.color_curve_open
                    || editor.blending_curve_open)
                && widgets::icon_button(ui, Icon::ArrowLeft, false, "Back").clicked()
            {
                crate::mobile::back(&mut editor);
            }
            if mobile && ui.available_width() > 150. {
                ui.add_sized(
                    [ui.available_width() - 84., 34.],
                    egui::Label::new(
                        egui::RichText::new(crate::inspector::panel_title(&editor)).strong(),
                    )
                    .truncate(),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(!editor.redo_stack.is_empty(), |ui| {
                    if widgets::icon_button(ui, Icon::Redo, false, "Redo").clicked() {
                        editor.redo();
                    }
                });
                ui.add_enabled_ui(!editor.undo_stack.is_empty(), |ui| {
                    if widgets::icon_button(ui, Icon::Undo, false, "Undo").clicked() {
                        editor.undo();
                    }
                });
            });
        });
        let area = ui.available_rect_before_wrap();
        let mut view = area;
        let mut panel = area;
        if mobile || area.width() < 620. {
            view.max.y = view.top() + area.height() * 0.40;
            panel.min.y = view.bottom();
        } else {
            panel.min.x = panel.right() - (area.width() * 0.4).clamp(318., 440.);
            view.max.x = panel.left();
        }
        let mut slider = view;
        slider.min.y = slider.bottom() - 36.;
        view.max.y = slider.top();
        ui.scope_builder(egui::UiBuilder::new().max_rect(slider.shrink(4.)), |ui| {
            ui.horizontal(|ui| {
                ui.monospace(editor.timecode());
                let (r, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 28.),
                    Sense::click_and_drag(),
                );
                let track = r.shrink2(Vec2::new(10., 0.));
                let len = (self.seq.last - self.seq.first).max(1);
                if let Some(pos) = resp
                    .interact_pointer_pos()
                    .filter(|_| resp.clicked() || resp.dragged())
                {
                    let t = ((pos.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
                    self.seek(self.seq.first + (t * len as f32).round() as i64);
                    editor.seek(self.seq.frame as f32 / self.seq.fps);
                }
                let t = (self.seq.frame - self.seq.first) as f32 / len as f32;
                let knob = track.left_center().lerp(track.right_center(), t);
                ui.painter().line_segment(
                    [track.left_center(), track.right_center()],
                    Stroke::new(3., p.text_muted),
                );
                ui.painter()
                    .line_segment([track.left_center(), knob], Stroke::new(3., p.accent));
                ui.painter().circle_filled(knob, 6., p.accent);
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
            ui.set_clip_rect(panel);
            crate::inspector::draw(ui, &mut editor);
        });
        let size = Vec2::new(
            s.project.width.max(1) as f32,
            s.project.height.max(1) as f32,
        );
        let stage = Rect::from_center_size(
            view.center(),
            size * (view.size() / size).min_elem().max(0.01),
        );
        ui.painter().rect_filled(view, 0., p.viewport);
        let painter = ui.painter_at(stage);
        let [r, g, b, a] = crate::state::background(&s.project).unwrap_or([0, 0, 0, 0]);
        painter.rect_filled(stage, 0., p.stage);
        painter.rect_filled(stage, 0., Color32::from_rgba_unmultiplied(r, g, b, a));
        let rig = crate::preview::null_frame(&editor, false);
        crate::viewport::draw_layer_tree(
            &painter,
            stage,
            &editor.layers,
            editor.playhead_sec,
            false,
            &editor.image_previews,
            &rig,
        );
        if back {
            crate::mobile::back(&mut editor);
        }
        if close || editor.tab == InspectorTab::LayerActions {
            if editor.dirty {
                if let Some(mut l) = editor.selected().cloned() {
                    self.before_import();
                    l.model = None;
                    self.kit.style = Some(Arc::new(l));
                    self.end_input(&ctx);
                }
            }
        } else {
            self.kit.editor = Some(editor);
        }
    }
}

#[cfg(test)]
#[test]
fn draft_effect_changes_render_and_supports_scene_history() {
    use crate::export::effect_checks::{fixture, render_state};
    let mut s = fixture(128, 128, None);
    s.layers.clear();
    crate::spatial::insert(&mut s, "Cube", Model::cube());
    s.selected_mut().unwrap().color = [255, 0, 0, 255];
    crate::spatial::edit(&mut s);
    let mut scene = s.studio.take().unwrap();
    scene.open_appearance(&s, InspectorTab::Effects);
    let draft = scene.kit.editor.as_deref_mut().unwrap();
    assert!(crate::inspector::add_catalog_effect(draft, "invert"));
    assert!(s.selected().unwrap().effects.is_empty());
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    // System Back closes the parameter panel first, then the effect stack.
    let back = |scene: &mut Studio| {
        let mut pressed = true;
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360., 740.))),
                ..Default::default()
            },
            |ui| scene.appearance(ui, &s, std::mem::take(&mut pressed)),
        )
        .drop_without_applying_deltas();
    };
    back(&mut scene);
    let stack = scene.kit.editor.as_ref().unwrap();
    assert_eq!(stack.tab, InspectorTab::Effects);
    assert!(stack.expanded_effect.is_none());
    assert_eq!(stack.selected().unwrap().effects.len(), 1);
    back(&mut scene);
    assert!(scene.kit.editor.is_none());
    assert!(s.selected().unwrap().effects.is_empty());
    scene.restore(false);
    assert!(scene.kit.style.is_none());
    scene.restore(true);
    apply(s.selected_mut().unwrap(), scene.kit.style.as_ref().unwrap());
    let pixel = render_state(&mut s, 0)[(64, 64)].0;
    assert!(
        pixel[1] > 240 && pixel[2] > 240 && pixel[0] < 210,
        "{pixel:?}"
    );
}
