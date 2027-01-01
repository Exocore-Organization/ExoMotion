//! One output per editor and one decoded buffer per media item, shared across edits and splits.
use super::{blips, cues, Cue, EditorState, Pcm, MAX_SAMPLES};
use std::{collections::HashMap, sync::Arc};
#[path = "native.rs"]
mod device;

struct Buffer {
    uri: Arc<str>,
    audio: device::Buffer,
    duration: f32,
    size: usize,
}
struct Playing {
    source: device::Voice,
    key: String,
    speed: f32,
    source_in_ms: u64,
    start_sec: f32,
    behind_ticks: u8,
}
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, OnceLock,
};
type Decoded = Result<Option<Pcm>, String>;
struct Request {
    media: exomotion_shared::project::MediaRef,
    room: usize,
    cancel: Arc<AtomicBool>,
    reply: mpsc::SyncSender<Decoded>,
}
struct Pending {
    id: String,
    uri: Arc<str>,
    rx: mpsc::Receiver<Decoded>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn decoder() -> &'static mpsc::SyncSender<Request> {
    static WORKER: OnceLock<mpsc::SyncSender<Request>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Request>(2);
        // If the OS refuses a thread, dropping the captured receiver makes
        // try_send report Disconnected instead of panicking in the editor.
        let _worker = std::thread::Builder::new()
            .name("audio-decode".into())
            .spawn(move || {
                while let Ok(req) = rx.recv() {
                    let cancelled = || req.cancel.load(Ordering::Relaxed);
                    if cancelled() {
                        continue;
                    }
                    let audio = req.media.kind == exomotion_shared::project::MediaKind::Audio;
                    let data = if audio {
                        super::bytes(&req.media.uri)
                    } else {
                        crate::media::bytes(&req.media.uri)
                    };
                    let result = match data
                        .and_then(|data| super::decode_until(data, req.room, cancelled))
                    {
                        Err(msg) if !audio && msg == "No AAC or MP3 audio stream" => Ok(None),
                        other => other.map(Some),
                    };
                    let _ = req.reply.try_send(result);
                }
            });
        tx
    })
}
#[derive(Default)]
pub struct Playback {
    pending: Option<Pending>,
    project: String,
    voices: HashMap<String, Playing>,
    clips: HashMap<String, Buffer>,
    output: Option<device::Output>,
    opening: Option<(
        std::time::Instant,
        mpsc::Receiver<Result<device::Output, String>>,
    )>,
    output_failed: bool,
    unavailable: HashMap<String, Arc<str>>,
    blips_key: Option<u64>,
    blips: Option<(device::Voice, f32)>,
    last: Option<f32>,
    predicted: Option<f32>,
    remainder: f64,
    rebase: bool,
    waiting: bool,
}
impl Playback {
    pub(crate) fn loading(&self) -> bool {
        self.pending.is_some() || self.opening.is_some() || self.waiting
    }
    /// Only release decoded buffers without a live voice. Never truncate a clip.
    pub(crate) fn trim_inactive(&mut self) {
        self.clips
            .retain(|id, _| self.voices.values().any(|v| &v.key == id));
    }
    pub(crate) fn subframe(&self) -> f32 {
        self.remainder as f32
    }
    // The native mixer cursor is the position of samples *requested* by the
    // device, not the audible hardware position. Android may pull an entire
    // buffer at once when starting a stream. Let the editor's elapsed clock
    // advance the timeline; using that prefetch cursor as the presentation
    // clock makes the very first displayed frames leap ahead of the user.
    pub fn advance(&mut self, s: &EditorState, dt: f32) -> f32 {
        let loading = self.loading() && self.voices.is_empty() && self.blips.is_none();
        // Play may be toggled before this pass (keyboard/MCP), so dt can be
        // the time since an idle render, not time since Play was pressed.
        // Likewise a seek or async device/decode completion starts a fresh
        // clock interval instead of charging that waiting time to the clip.
        let previous = self.predicted.or(self.last);
        let relocated = previous != Some(s.playhead_sec)
            || (!self.project.is_empty() && self.project != s.project.id);
        // A silent composition is an elapsed-time clock. Its first tick must
        // advance even when there has not been a mixer update (e.g. renderer
        // tests or headless preview). Only an actual audible cue needs to
        // wait for the audio device/decoder to start at the requested frame.
        let starting_audio = relocated
            && (cues(s).any(|cue| {
                !self.unavailable.contains_key(&cue.media.id)
                    && cue.offset(s.playhead_sec).is_some()
                    && (!s.null_preview
                        || !s.null_solo
                        || s.preview_controller()
                            .is_some_and(|n| s.follows_null(cue.layer, &n.id)))
            }) || blips::signature(s).is_some());
        if relocated {
            self.remainder = 0.;
        }
        if starting_audio || loading || self.rebase {
            self.remainder = 0.;
            self.predicted = if relocated { None } else { Some(s.playhead_sec) };
            self.rebase = loading;
            return s.playhead_sec;
        }
        // Preserve subframe time on displays faster than the composition.
        let elapsed = self.remainder + if dt.is_finite() { dt.max(0.) as f64 } else { 0. };
        let fps = s.fps() as f64;
        let frames = (elapsed * fps + 1e-7).floor();
        self.remainder = (elapsed - frames / fps).max(0.);
        let next = (s.frame(s.playhead_sec) as f64 + frames) as f32 / s.fps();
        self.predicted = Some(next);
        next
    }
    pub fn update(&mut self, s: Option<&mut EditorState>) {
        let Some(s) = s else {
            if !self.project.is_empty() {
                *self = Self::default()
            }
            return;
        };
        if self.project != s.project.id {
            *self = Self {
                project: s.project.id.clone(),
                ..Self::default()
            };
        }
        // A structural MCP edit reparses all data URLs. Compare a replaced
        // Arc only once so unchanged media keep their original decoded buffer.
        let current = |id: &String, uri: &mut Arc<str>| {
            let Some(m) = s.project.media.iter().find(|m| m.id == *id) else {
                return false;
            };
            if !Arc::ptr_eq(&m.uri, uri) {
                if m.uri != *uri {
                    return false;
                }
                *uri = m.uri.clone();
            }
            true
        };
        self.clips.retain(|id, buf| current(id, &mut buf.uri));
        self.unavailable.retain(current);
        if let Some((id, mut uri, pcm)) = s.warm_audio.take() {
            let size = pcm.samples.len();
            if current(&id, &mut uri)
                && self.pending.is_none()
                && size + self.clips.values().map(|b| b.size).sum::<usize>() <= MAX_SAMPLES
            {
                self.clips.insert(
                    id,
                    Buffer {
                        uri,
                        size,
                        duration: pcm.seconds() as f32,
                        audio: Arc::new(pcm),
                    },
                );
            }
        }
        if !s.playing {
            self.output_failed = false;
            self.opening = None;
            self.pending = None;
            self.voices.clear();
            self.blips = None;
            self.blips_key = None;
            self.last = None;
            self.predicted = None;
            self.remainder = 0.;
            self.rebase = false;
            self.waiting = false;
            self.unavailable.clear();
            return;
        }
        let playhead = s.playhead_sec;
        let first = self.last.is_none();
        // A real seek (including a loop restart) is different from an
        // ordinary clock tick. Always reschedule at the exact requested
        // source offset, even when it is closer than the drift tolerance.
        let seek = self
            .predicted
            .take()
            .or(self.last)
            .is_some_and(|at| at != playhead);
        self.last = Some(playhead);
        self.waiting = false;
        if seek {
            self.remainder = 0.;
        }
        // Do not leave stale voices sounding when a clip is hidden, muted, removed or trimmed.
        let active: Vec<_> = cues(s)
            .filter(|cue| {
                !s.null_preview
                    || !s.null_solo
                    || s.preview_controller()
                        .is_some_and(|n| s.follows_null(cue.layer, &n.id))
            })
            .filter_map(|cue| {
                if self.unavailable.contains_key(&cue.media.id) {
                    return None;
                }
                let offset = cue.offset(playhead)?;
                Some((cue, offset))
            })
            .collect();
        let has_audio = !active.is_empty() || blips::signature(s).is_some();
        if (first || seek) && has_audio {
            self.rebase = true;
        }
        if self.pending.as_ref().is_some_and(|job| {
            !active
                .iter()
                .any(|(c, _)| c.media.id == job.id && Arc::ptr_eq(&job.uri, &c.media.uri))
        }) {
            self.pending = None;
        }
        self.voices.retain(|id, v| {
            self.clips.contains_key(&v.key)
                && active
                    .iter()
                    .any(|(cue, _)| cue.layer.id == *id && v.key == cue.media.id)
        });
        if self.output.is_none() && has_audio {
            if self.output_failed {
                return;
            }
            let result = if let Some((start, wait)) = &self.opening {
                match wait.try_recv() {
                    Ok(result) => result,
                    Err(mpsc::TryRecvError::Empty) if start.elapsed().as_secs() < 5 => return,
                    Err(mpsc::TryRecvError::Empty) => {
                        Err("Audio device timed out. Retry playback.".into())
                    }
                    Err(_) => Err("Audio device worker stopped".into()),
                }
            } else {
                match device::Output::open() {
                    Ok(wait) => {
                        self.opening = Some((std::time::Instant::now(), wait));
                        return;
                    }
                    Err(e) => Err(e),
                }
            };
            self.opening = None;
            match result {
                Ok(output) => self.output = Some(output),
                Err(e) => {
                    s.status = Some(e);
                    self.output_failed = true;
                    return;
                }
            }
        } else {
            self.opening = None;
        }
        let mut error = self.update_blips(s, seek).err();
        for (cue, offset) in active {
            if let Err(msg) = self.update_voice(&cue, offset, seek) {
                // An unsupported video soundtrack must not silence other clips
                // or force the decoder to retry on every preview frame.
                self.unavailable
                    .insert(cue.media.id.clone(), cue.media.uri.clone());
                error = Some(format!("Cannot play {}. {msg}", cue.layer.name));
            }
        }
        if error.is_some() {
            s.status = error;
        }
    }
    fn update_blips(&mut self, s: &EditorState, seek: bool) -> Result<(), String> {
        let key = blips::signature(s);
        let now = s.playhead_sec;
        let drift = self.blips.as_ref().is_some_and(|(source, end)| {
            now < *end
                && source
                    .position()
                    .is_some_and(|time| time < now - 0.12)
        });
        if self.blips_key == key && !drift && !seek {
            return Ok(());
        }
        self.blips = None;
        self.blips_key = key;
        if key.is_some() {
            let track = blips::Track::build(s)?;
            let end = track.end() as f32;
            if now < end {
                let voice = self.output.as_ref().unwrap().play_blips(track, now);
                self.blips = Some((voice, end));
            }
        }
        Ok(())
    }
    fn update_voice(&mut self, c: &Cue<'_>, offset: f32, seek: bool) -> Result<(), String> {
        let id = &c.layer.id;
        let speed = c.layer.speed.clamp(0.25, 4.);
        let gain = (c.layer.volume / 100.).clamp(0., 2.);
        if let Some(v) = self.voices.get_mut(id) {
            // Positive lead is expected while the OS fills its audio buffer.
            // Recreating the voice for every prefetch would repeatedly cut
            // and replay sound. Recover only from a persistent lag, or a
            // genuine seek/trim (exact source offset then takes precedence).
            let behind = v
                .source
                .position()
                .is_some_and(|p| p < offset - 0.12 * speed.max(1.));
            v.behind_ticks = if behind { v.behind_ticks.saturating_add(1) } else { 0 };
            if !seek
                && v.source_in_ms == c.clip.source_in_ms
                && v.start_sec == c.layer.start_sec
                && v.behind_ticks < 4
            {
                if speed != v.speed {
                    v.source.speed(speed);
                    v.speed = speed;
                }
                v.source.volume(gain);
                return Ok(());
            }
        }
        self.voices.remove(id);
        let key = &c.media.id;
        if !self.clips.contains_key(key) {
            // Release inactive buffers before starting another full decode.
            self.clips
                .retain(|k, _| self.voices.values().any(|v| v.key == *k));
            let Some(job) = self.pending.as_ref() else {
                let room =
                    MAX_SAMPLES.saturating_sub(self.clips.values().map(|b| b.size).sum::<usize>());
                let (reply, rx) = mpsc::sync_channel(1);
                let cancel = Arc::new(AtomicBool::new(false));
                let request = Request {
                    media: c.media.clone(),
                    room,
                    reply,
                    cancel: cancel.clone(),
                };
                match decoder().try_send(request) {
                    Ok(()) => {
                        self.pending = Some(Pending {
                            id: key.clone(),
                            uri: c.media.uri.clone(),
                            rx,
                            cancel,
                        })
                    }
                    Err(mpsc::TrySendError::Full(_)) => self.waiting = true,
                    Err(_) => return Err("Audio worker unavailable".into()),
                }
                return Ok(());
            };
            if &job.id != key {
                return Ok(());
            }
            let result = match job.rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(_) => Err("Audio worker interrupted".into()),
                Ok(decoded) => decoded,
            };
            self.pending = None;
            let Some(pcm) = result? else {
                self.unavailable.insert(key.clone(), c.media.uri.clone());
                return Ok(());
            };
            let size = pcm.samples.len();
            let duration = pcm.seconds() as f32;
            let audio = self.output.as_ref().unwrap().buffer(pcm)?;
            self.clips.insert(
                key.clone(),
                Buffer {
                    uri: c.media.uri.clone(),
                    audio,
                    size,
                    duration,
                },
            );
        }
        let clip = &self.clips[key];
        if offset >= clip.duration {
            return Ok(());
        }
        let source = self
            .output
            .as_ref()
            .unwrap()
            .play(&clip.audio, offset, speed, gain)?;
        self.voices.insert(
            id.clone(),
            Playing {
                source,
                key: key.clone(),
                speed,
                source_in_ms: c.clip.source_in_ms,
                start_sec: c.layer.start_sec,
                behind_ticks: 0,
            },
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
