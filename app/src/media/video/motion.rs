//! Analyze source-space clips once for each active decoder. UI work is
//! coalesced onto one cancellable worker, export waits for exact samples.
use super::{
    tracking::{self, Config, Track},
    Layer,
};
use crate::motion_effects as fx;
use eframe::egui;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Plan {
    start: f64,
    end: f64,
    target: Option<[f32; 2]>,
    config: Config,
    gain: f32,
}

pub(super) fn plans(layer: &Layer, start: f64, end: f64, frame: f32) -> Vec<Plan> {
    layer
        .effects
        .iter()
        .filter_map(|e| {
            if !e.enabled || e.strength <= 0. {
                return None;
            }
            let v = |id, d| fx::value(e, id, frame, d);
            let (target, level) = match fx::key(e) {
                "stabilizer" => {
                    let level = v("stabilization", 0.).round().clamp(0., 3.) as u8;
                    if level == 0 {
                        return None;
                    }
                    (None, level)
                }
                "facetrack" => (Some(fx::pair(e, "target", 0., [0.5; 2])), 0),
                _ => return None,
            };
            Some(Plan {
                start,
                end,
                target,
                gain: e.strength.min(1.),
                config: Config {
                    level,
                    zoom: v("zoom", 1.),
                    position: fx::pair(e, "position", frame, [0.5; 2]),
                    smoothing: v("smoothing", 0.3),
                },
            })
        })
        .collect()
}

type Answer = Result<Track, String>;
struct Worker {
    rx: mpsc::Receiver<Answer>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Motion {
    // Coordinates are cached only for the active source and selected patch.
    entries: Vec<(Plan, Option<Answer>)>,
    worker: Option<Worker>,
    original: Option<egui::ColorImage>,
    displayed: Option<(Vec<Plan>, u64)>,
}
impl Motion {
    pub(super) fn process(
        &mut self,
        req: &super::Request,
        input: Option<egui::ColorImage>,
        frame: u64,
        exact: bool,
        ctx: &egui::Context,
    ) -> Result<Option<egui::ColorImage>, String> {
        let plans = &req.motion;
        if plans.is_empty() {
            if self.entries.is_empty() {
                return Ok(input);
            }
            let restore = self.original.take();
            *self = Self::default();
            return Ok(input.or(restore));
        }
        if let Some(img) = input {
            self.original = Some(img);
            self.displayed = None;
        }
        let changed = self.entries.len() != plans.len()
            || plans
                .iter()
                .zip(&self.entries)
                .any(|(p, (q, _))| p.start != q.start || p.end != q.end || p.target != q.target);
        if changed {
            self.entries = plans.iter().map(|p| (*p, None)).collect();
            self.worker = None;
            self.displayed = None;
        }
        for (plan, result) in &mut self.entries {
            if result.is_some() {
                continue;
            }
            if exact {
                *result = Some(tracking::analyze(
                    &req.source,
                    plan.start,
                    plan.end,
                    plan.target,
                    &AtomicBool::new(false),
                ));
            } else if let Some(w) = &self.worker {
                match w.rx.try_recv() {
                    Ok(track) => {
                        *result = Some(track);
                        self.worker = None;
                        self.displayed = None;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *result = Some(Err("Motion analysis stopped".into()));
                        self.worker = None;
                        self.displayed = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            } else {
                static BUSY: AtomicBool = AtomicBool::new(false);
                if BUSY.swap(true, Ordering::AcqRel) {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                    break;
                }
                let src = req.source.clone();
                let p = *plan;
                let wake = ctx.clone();
                let cancel = Arc::new(AtomicBool::new(false));
                let flag = cancel.clone();
                let (tx, rx) = mpsc::sync_channel(1);
                if let Err(e) = std::thread::Builder::new()
                    .name("motion-analysis".into())
                    .spawn(move || {
                        struct Release;
                        impl Drop for Release {
                            fn drop(&mut self) {
                                BUSY.store(false, Ordering::Release)
                            }
                        }
                        let _guard = Release;
                        let _ = tx.send(tracking::analyze(&src, p.start, p.end, p.target, &flag));
                        wake.request_repaint();
                    })
                {
                    BUSY.store(false, Ordering::Release);
                    return Err(e.to_string());
                }
                self.worker = Some(Worker { rx, cancel });
                break;
            }
        }
        let Some(raw) = &self.original else {
            return Ok(None);
        };
        if self
            .displayed
            .as_ref()
            .is_some_and(|(p, n)| p == plans && *n == frame)
        {
            return Ok(None);
        }
        let mut output = raw.clone();
        for (p, (_, result)) in plans.iter().zip(&self.entries) {
            let Some(track) = result else { break };
            let track = track.as_ref().map_err(Clone::clone)?;
            let before = (p.gain < 1.).then(|| output.clone());
            track.apply(&mut output, frame as f64 / req.source.fps, p.config);
            if let Some(before) = before {
                for (a, b) in output.pixels_mut().iter_mut().zip(before.pixels()) {
                    let [r, g, b, a1] = std::array::from_fn(|i| {
                        egui::lerp(b[i] as f32..=a[i] as f32, p.gain).round() as u8
                    });
                    *a = egui::Color32::from_rgba_premultiplied(r, g, b, a1);
                }
            }
        }
        self.displayed = Some((plans.clone(), frame));
        Ok(Some(output))
    }
    pub(super) fn needs_source(&self) -> bool {
        self.original.is_none()
    }
    pub(super) fn pending(&self) -> bool {
        self.entries.iter().any(|(_, result)| result.is_none())
    }
}
