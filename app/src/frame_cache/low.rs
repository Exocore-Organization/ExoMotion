//! Heavy low-resolution playback. Only the latest requested time is kept.
//! The worker owns its decoder, font atlas and reusable transparent canvas.
//! Editing, stopping, changing the view or changing quality drops its receiver.
use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc, Arc,
};

static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}
struct Worker {
    latest: Arc<AtomicU32>,
    wake: mpsc::SyncSender<()>,
    frames: mpsc::Receiver<Result<(f32, egui::ColorImage, f32), String>>,
    last: Option<TextureHandle>,
}
#[derive(Default)]
pub(super) struct Playback {
    worker: Option<Worker>,
    failed: bool,
}
fn expensive(layers: &[Layer]) -> bool {
    layers.iter().any(|l| {
        l.visible
            && (l.model.is_some()
                || l.effects.iter().any(|e| e.enabled && e.strength > 0.)
                || expensive(&l.children))
    })
}
impl Worker {
    fn start(
        ctx: &egui::Context,
        s: &EditorState,
        size: [u32; 2],
        budget: crate::playback::Budget,
    ) -> Option<Self> {
        BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        let guard = Permit;
        let copy = crate::playback::snapshot(s);
        let (wake, rx) = mpsc::sync_channel(1);
        let (done, frames) = mpsc::sync_channel(1);
        let latest = Arc::new(AtomicU32::new(0));
        let request = latest.clone();
        let ui = ctx.clone();
        let preview_3d = crate::spatial::Preview3d::current(ctx);
        std::thread::Builder::new()
            .name("exo-low-preview".into())
            .spawn(move || {
                let _guard = guard;
                let mut renderer =
                    match crate::export::Renderer::for_playback(copy(), size, budget, preview_3d) {
                        Ok(r) => r,
                        Err(e) => {
                            let _ = done.send(Err(e));
                            ui.request_repaint();
                            return;
                        }
                    };
                let mut target = image::RgbaImage::new(size[0], size[1]);
                let mut last = None;
                while rx.recv().is_ok() {
                    if Arc::strong_count(&request) == 1 {
                        break;
                    }
                    let time = f32::from_bits(request.load(Ordering::Acquire));
                    if last == Some(time) {
                        continue;
                    }
                    last = Some(time);
                    let start = std::time::Instant::now();
                    let result = renderer
                        .playback_frame(time, &mut target)
                        .map(|image| (time, image, start.elapsed().as_secs_f32()));
                    let failed = result.is_err();
                    if done.send(result).is_err() {
                        break;
                    }
                    ui.request_repaint();
                    if failed {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            latest,
            wake,
            frames,
            last: None,
        })
    }
}
pub(super) fn paint(
    p: &Painter,
    stage: Rect,
    s: &mut EditorState,
    videos: &mut crate::media::Videos,
) -> bool {
    let ctx = p.ctx();
    let Some(size) = crate::playback::resolution(ctx) else {
        return false;
    };
    let Some(budget) = crate::playback::Budget::for_context(ctx) else {
        return false;
    };
    if s.preview_frames.low.failed
        || size[0] > s.project.width.div_ceil(2)
        || u64::from(size[0]) * u64::from(size[1]) > 1_048_576
    {
        return false;
    }
    if s.preview_frames.low.worker.is_none() {
        if !expensive(&s.layers) {
            return false;
        }
        let Some(worker) = Worker::start(ctx, s, size, budget) else {
            return false;
        };
        videos.clear();
        s.preview_frames.low.worker = Some(worker);
    }
    let worker = s.preview_frames.low.worker.as_mut().unwrap();
    worker
        .latest
        .store(s.playhead_sec.to_bits(), Ordering::Release);
    let _ = worker.wake.try_send(());
    let next = match worker.frames.try_recv() {
        Ok(Ok(next)) => Some(next),
        Err(mpsc::TryRecvError::Empty) => None,
        failure => {
            s.preview_frames.low.worker = None;
            s.preview_frames.low.failed = true;
            if let Ok(Err(message)) = failure {
                s.status = Some(message);
            }
            return false;
        }
    };
    let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
    if let Some((time, image, latency)) = next {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("composition-latency"), latency));
        let t = ctx.load_texture("low-composition", image, egui::TextureOptions::LINEAR);
        let mut mesh = egui::Mesh::with_texture(t.id());
        mesh.add_rect_with_uv(stage, uv, Color32::WHITE);
        let frame = Frame {
            bytes: t.byte_size() + 512,
            shapes: vec![ClippedShape::new(p.clip_rect(), Shape::mesh(mesh))],
            textures: vec![t.clone()],
            // Restore the direct still render when playback pauses.
            detail: 0.,
        };
        worker.last = Some(t);
        let index = s.frame(time);
        s.preview_frames.insert(index, frame);
    }
    if let Some(t) = s
        .preview_frames
        .low
        .worker
        .as_ref()
        .and_then(|w| w.last.as_ref())
    {
        p.image(t.id(), stage, uv, Color32::WHITE);
    } else if let Some(prev) = s
        .preview_frames
        .recent
        .front()
        .and_then(|i| s.preview_frames.frames.get(i))
    {
        prev.draw(p);
    } else {
        p.text(
            stage.center(),
            egui::Align2::CENTER_CENTER,
            "Preparing preview…",
            egui::FontId::proportional(13.),
            crate::theme::palette().text_muted,
        );
    }
    true
}
