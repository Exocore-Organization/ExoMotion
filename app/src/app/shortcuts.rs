// Match modifiers on the event itself. Modifier releases can arrive in the
// same update and holding a key must not repeatedly toggle or delete.
use super::{composition::Composition, connect::Panel, inspector, EditorState, InspectorTab};
use crate::state::{GroupMode, LayerKind};
use eframe::egui::{self, Key};

pub(super) fn available(ctx: &egui::Context) -> bool {
    !ctx.egui_wants_keyboard_input()
        && ctx.memory(|m| m.top_modal_layer().is_none())
        && !egui::Popup::is_any_open(ctx)
        && !ctx.input(|i| i.pointer.any_down())
}

pub(super) fn open_mcp(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::A))
}

pub(super) fn editor(
    ctx: &egui::Context,
    s: &mut EditorState,
    connections: &mut Panel,
    composition: &mut Composition,
) {
    let help = egui::Id::unique("editor-keyboard-help");
    if ctx.data(|d| d.get_temp::<bool>(help)).unwrap_or(false) {
        let mut done = false;
        let modal = egui::Modal::new(help).show(ctx, |ui| {
            ui.set_width(360_f32.min((ctx.content_rect().width() - 48.).max(192.)));
            ui.horizontal(|ui| {
                ui.heading("Keyboard shortcuts");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    done = ui.button("Close").clicked();
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() * 0.68)
                .show(ui, |ui| {
                    for (keys, action) in [
                        ("Space", "Play / pause"),
                        ("Home / End", "First / last frame"),
                        ("← / →", "Step one frame"),
                        ("Shift + ← / →", "Step 10 frames"),
                        ("M", "Toggle marker"),
                        ("Ctrl + ← / →", "Jump between markers"),
                        ("L", "Toggle loop"),
                        ("Shift + M", "Multi-select"),
                        ("Ctrl + Shift + A", "Select all layers"),
                        ("Ctrl + Shift + N", "New Null parent"),
                        ("P", "Position controls"),
                        ("K", "Toggle keyframe"),
                        ("Ctrl + B", "Split at playhead"),
                        ("Ctrl + D", "Duplicate layers"),
                        ("Ctrl + G", "Group"),
                        ("Ctrl + Shift + G", "Ungroup"),
                        ("Delete", "Delete layers"),
                        ("Ctrl + Z / Y", "Undo / redo"),
                        ("Ctrl + ,", "Project settings"),
                        ("Ctrl + A", "MCP connections"),
                        ("Ctrl + E", "Export & Share"),
                    ] {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized(
                                [124., 20.],
                                egui::Label::new(
                                    egui::RichText::new(keys)
                                        .monospace()
                                        .color(crate::theme::palette().accent_dark),
                                ),
                            );
                            ui.label(action);
                        });
                    }
                });
        });
        if done || modal.should_close() || ctx.input(|i| i.key_pressed(Key::F1)) {
            ctx.data_mut(|d| d.remove::<bool>(help));
        }
        return;
    }
    if connections.open
        || composition.editing()
        || s.timeline_drag_start.is_some()
        || s.holding_track()
        || s.viewport_drag.is_some()
        || s.media_browser.busy()
        || s.font_picker.busy()
        || !available(ctx)
    {
        return;
    }
    let Some((cmd, shift, key)) = ctx.input(|input| {
        input.events.iter().find_map(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers: m,
                ..
            } = event
            else {
                return None;
            };
            if m.alt || (*repeat && !matches!(key, Key::ArrowLeft | Key::ArrowRight)) {
                return None;
            }
            Some((m.command || m.ctrl, m.shift, *key))
        })
    }) else {
        return;
    };
    let single = !s.is_multi() && s.selected().is_some();
    match (cmd, shift, key) {
        (false, false, Key::Escape) if s.null_preview => s.exit_null_preview(),
        (false, false, Key::F1) => {
            s.playing = false;
            ctx.data_mut(|d| d.insert_temp(help, true));
        }
        (true, false, Key::A) => {
            s.playing = false;
            connections.open_panel();
        }
        (true, false, Key::E) => composition.open_export(s),
        (true, false, Key::Comma) => composition.open_settings(s),
        (true, true, Key::Z) | (true, false, Key::Y) => s.redo(),
        (true, false, Key::Z) => s.undo(),
        (true, false, Key::D) => s.duplicate_selected_layers(),
        (true, false, Key::B) if single => s.split_at_playhead(),
        (true, false, Key::G) => {
            s.create_group_from_selection(GroupMode::Normal);
        }
        (true, true, Key::G) if single => {
            s.ungroup_selected();
        }
        (true, true, Key::A) => {
            let ids = s.active_layers().iter().map(|l| l.id.clone()).collect();
            let _ = s.select_siblings(ids);
        }
        (true, true, Key::N) => {
            if s.selected_ids.is_empty() {
                s.add_layer(
                    LayerKind::Null,
                    "Null",
                    "Null",
                    LayerKind::Null.timeline_color(),
                );
                s.tab = InspectorTab::Transform;
                s.transform_subtab = crate::state::TransformSubTab::Position;
            } else if !s.new_null_parent() {
                s.status = Some("Choose artwork or a Null within one group".into());
            }
        }
        (false, true, Key::M) => s.toggle_multi_mode(),
        (false, false, Key::M) => s.toggle_marker(),
        (false, false, Key::Space) => s.toggle_playback(),
        (false, false, Key::L) => s.looping = !s.looping,
        (false, false, Key::Home) => s.seek_frame(0),
        (false, false, Key::End) => s.seek_frame(s.last_frame()),
        (true, false, Key::ArrowLeft | Key::ArrowRight) => s.jump_marker(key == Key::ArrowRight),
        (false, _, Key::ArrowLeft | Key::ArrowRight) => {
            let step = if shift { 10 } else { 1 };
            s.seek_frame(
                s.frame(s.playhead_sec) + if key == Key::ArrowRight { step } else { -step },
            );
        }
        (false, false, Key::K) if single => inspector::keyframe(s),
        (false, false, Key::P) if single => {
            s.inspector_open = true;
            s.tab = InspectorTab::Transform;
            s.transform_subtab = crate::state::TransformSubTab::Position;
            s.transform_channel = Default::default();
            s.depth_pad = false;
            s.transform_curve_open = false;
            s.key_selection = None;
        }
        (false, false, Key::Delete)
            if !s.selected_ids.is_empty() && !s.editing_keys() && !crate::vector::editing(s) =>
        {
            s.delete_selected_layers()
        }
        _ => return,
    }
    ctx.request_repaint();
}
