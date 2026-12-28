//! Preview an actual preset on a copy of the current frame. No file output.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

type Pair = [RgbaImage; 2];
enum ResultState {
    Pending(mpsc::Receiver<Result<Pair, String>>),
    Ready([egui::TextureHandle; 2], bool),
    Error(String),
}

pub(crate) struct Trial {
    key: String,
    layer: String,
    frame: i64,
    preset: Preset,
    result: ResultState,
    after: bool,
    cancel: Arc<AtomicBool>,
}

impl Drop for Trial {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// At most one decode/render in flight, including when a dialog is dismissed.
static ACTIVE: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

use crate::playback::snapshot;

impl Trial {
    pub(crate) fn ready(&self) -> bool {
        matches!(self.result, ResultState::Ready(..))
    }

    pub(super) fn start(ctx: &egui::Context, s: &EditorState, key: &str, preset: Preset) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let result =
            Self::request(ctx, s, key, &preset, cancel.clone()).unwrap_or_else(ResultState::Error);
        Self {
            key: key.to_owned(),
            layer: s.selected_layer.clone().unwrap_or_default(),
            frame: s.frame(s.playhead_sec),
            preset,
            result,
            after: true,
            cancel,
        }
    }

    fn request(
        ctx: &egui::Context,
        s: &EditorState,
        key: &str,
        preset: &Preset,
        cancel: Arc<AtomicBool>,
    ) -> Result<ResultState, String> {
        let layer = s.selected().ok_or("Select a layer first")?;
        if !layer.visible || s.playhead_sec < layer.start_sec || s.playhead_sec >= layer.end_sec {
            return Err("Show this layer and move the playhead inside its clip.".into());
        }
        if let Some(reason) = crate::motion_effects::project_problem(s, key) {
            return Err(reason.into());
        }
        let edge = match crate::playback::pressure(ctx) {
            exomotion_health::Pressure::High => {
                return Err("Low memory. Close other apps and try again.".into())
            }
            exomotion_health::Pressure::Elevated => 256,
            _ if cfg!(target_os = "android") => 384,
            _ => 640,
        };
        let edge = edge.min(crate::playback::image_limit(ctx));
        ACTIVE
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| "The previous preview is finishing. Try again shortly.")?;
        let guard = Permit;
        let (tx, rx) = mpsc::sync_channel(1);
        let copy = snapshot(s);
        let ctx = ctx.clone();
        let (key, preset) = (key.to_owned(), preset.clone());
        std::thread::Builder::new()
            .name("effect-preview".into())
            .spawn(move || {
                let result = crate::export::try_preset(copy(), &key, &preset, edge, &cancel);
                drop(guard);
                if tx.send(result).is_ok() {
                    ctx.request_repaint();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ResultState::Pending(rx))
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let ResultState::Pending(rx) = &self.result else {
            return;
        };
        self.result = match rx.try_recv() {
            Ok(Ok(images)) => {
                let unchanged = images[0] == images[1];
                let textures = images.map(|im| {
                    let rgba = egui::ColorImage::from_rgba_unmultiplied(
                        [im.width() as usize, im.height() as usize],
                        im.as_raw(),
                    );
                    ctx.load_texture("layer-comparison", rgba, egui::TextureOptions::LINEAR)
                });
                ResultState::Ready(textures, unchanged)
            }
            Ok(Err(e)) => ResultState::Error(e),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => ResultState::Error("The preview stopped. Try again.".into()),
        };
    }

    pub(crate) fn show(ctx: &egui::Context, s: &mut EditorState) {
        let Some(mut trial) = s.effect_trial.take() else {
            return;
        };
        if s.tab != InspectorTab::Browser
            || !s.inspector_open
            || s.effect_detail.as_ref() != Some(&trial.key)
            || s.selected_layer.as_ref() != Some(&trial.layer)
            || trial.frame != s.frame(s.playhead_sec)
        {
            return;
        }
        trial.poll(ctx);
        let open = ctx.content_rect();
        let w = (open.width() - 44.).clamp(180., 620.);
        let size = Vec2::new(
            s.project.width.max(1) as f32,
            s.project.height.max(1) as f32,
        );
        let fit = size * (w / size.x).min((open.height() - 205.).max(64.) / size.y);
        let mut close = false;
        let mut commit = false;
        let modal = egui::Modal::new(egui::Id::unique("try-layer-effect")).show(ctx, |ui| {
            ui.set_width(w);
            let name = s
                .effect_catalog
                .and_then(|c| c.get(&trial.key))
                .map(|d| d.name.as_str())
                .unwrap_or(&trial.key);
            ui.add(egui::Label::new(egui::RichText::new(name).strong().size(16.)).truncate());
            ui.add(
                egui::Label::new(format!(
                    "{}  ·  {}  ·  {}",
                    s.timecode(),
                    trial.preset.name,
                    s.selected().map_or("", |l| l.name.as_str())
                ))
                .truncate(),
            );
            ui.add_space(4.);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, fit.y), Sense::hover());
            ui.painter()
                .rect_filled(rect, 4., Color32::from_rgb(21, 24, 34));
            match &trial.result {
                ResultState::Pending(_) => {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "Rendering frame…",
                        theme::font_regular(13.),
                        Color32::WHITE,
                    );
                }
                ResultState::Error(e) => {
                    let text = ui.painter().layout(
                        e.clone(),
                        theme::font_regular(13.),
                        Color32::WHITE,
                        w - 16.,
                    );
                    ui.painter_at(rect).galley(
                        rect.center() - text.size() * 0.5,
                        text,
                        Color32::WHITE,
                    );
                }
                ResultState::Ready(images, same) => {
                    ui.painter().image(
                        images[trial.after as usize].id(),
                        Rect::from_center_size(rect.center(), fit),
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                    if *same {
                        ui.small("No visible change at this frame.");
                    }
                }
            }
            let ready = trial.ready();
            ui.add_enabled_ui(ready, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut trial.after, false, "Before");
                    ui.selectable_value(&mut trial.after, true, "After");
                });
            });
            ui.horizontal(|ui| {
                let btn = Vec2::new((w - ui.spacing().item_spacing.x) * 0.5, 36.);
                close = ui.add_sized(btn, egui::Button::new("Cancel")).clicked();
                commit = ui
                    .add_enabled(ready, egui::Button::new("Apply").min_size(btn))
                    .clicked();
            });
        });
        if commit {
            apply(s, &trial.key, &trial.preset);
        } else if !close
            && !modal.should_close()
            && !ctx.input(|i| i.key_pressed(egui::Key::BrowserBack))
        {
            s.effect_trial = Some(trial);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exomotion_shared::project::{FrameRate, Project};
    #[test]
    fn preview_exposure_uses_imported_photo_and_decoded_video() {
        use crate::export::effect_checks::{chart_clip, fixture, render_state};
        for (kind, mut state) in [("photo", fixture(96, 96, None)), ("video", chart_clip())] {
            state.seek_frame(5);
            let options = presets(state.effect_catalog.unwrap().get("exposure").unwrap(), 0.5);
            let preset = options
                .iter()
                .find(|p| p.name == "One stop brighter")
                .unwrap();
            let cancel = AtomicBool::new(false);
            let [before, after] =
                crate::export::try_preset(snapshot(&state)(), "exposure", preset, 96, &cancel)
                    .unwrap();
            let middle = before[(48, 48)];
            assert!(middle[0].abs_diff(64) <= 6 && middle[3] == 255);
            for i in 0..3 {
                assert!(
                    after[(48, 48)][i].abs_diff(middle[i].saturating_mul(2)) <= 1,
                    "{kind}"
                );
            }
            assert_eq!(before, render_state(&mut state, 5));
            assert!(state.selected().unwrap().effects.is_empty());
            apply(&mut state, "exposure", preset);
            assert_eq!(after, render_state(&mut state, 5));
            if let Some(dir) = std::env::var_os("EXOMOTION_CACHE_CAPTURE") {
                let path = std::path::PathBuf::from(dir);
                before
                    .save(path.join(format!("{kind}-before.png")))
                    .unwrap();
                after.save(path.join(format!("{kind}-after.png"))).unwrap();
            }
        }
    }

    #[test]
    fn comparison_uses_selected_pixels_and_matches_committed_preset() {
        let mut p = Project::new(
            "test",
            "Preview",
            192,
            108,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 120;
        let mut state = EditorState::new(p, None);
        state.add_layer(
            LayerKind::Shape,
            "Rectangle",
            "Rectangle",
            Color32::from_rgb(58, 97, 161),
        );
        state.tab = InspectorTab::Browser;
        state.seek(0.4);
        let key = "brightnesscontrast";
        let preset = presets(state.effect_catalog.unwrap().get(key).unwrap(), 2.).remove(1);
        let history = state.undo_stack.len();
        let cancel = AtomicBool::new(false);
        let [before, after] =
            crate::export::try_preset(snapshot(&state)(), key, &preset, 192, &cancel).unwrap();
        assert!(state.selected().unwrap().effects.is_empty());
        assert_eq!(state.undo_stack.len(), history);
        assert_eq!(before[(96, 54)].0, [58, 97, 161, 255]);
        for i in 0..3 {
            assert!(after[(96, 54)][i] > before[(96, 54)][i]);
        }
        assert_eq!(after[(0, 0)], before[(0, 0)]);
        apply(&mut state, key, &preset);
        assert_eq!(state.undo_stack.len(), history + 1);
        state.sync_project().unwrap();
        let actual = crate::export::preview_png(state.project.clone(), (192, 108)).unwrap();
        assert_eq!(
            image::load_from_memory(&actual).unwrap().into_rgba8(),
            after
        );
        state.undo();
        assert!(state.selected().unwrap().effects.is_empty());
    }
}
