//! One decoder per active video layer. Reuse the upload texture except while
//! an immutable preview frame still references it. Undo never holds decoded frames.
#[path = "video/native.rs"]
mod device;
mod motion;
pub(crate) mod planes;
mod tracking;
pub(crate) use device::Decoder as PreviewDecoder;

use crate::state::{EditorState, Layer, LayerKind};
use eframe::egui;
use exomotion_shared::project::{MediaKind, MediaRef, TrackKind};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone)]
struct Input {
    uri: Arc<str>,
    size: [u32; 2],
    fps: f64,
    gif_playback: crate::media_actions::GifPlayback,
}

impl Input {
    fn same(&self, other: &Self) -> bool {
        self.size == other.size && self.fps == other.fps
            && self.gif_playback == other.gif_playback && Arc::ptr_eq(&self.uri, &other.uri)
    }
}

struct Request {
    motion: Vec<motion::Plan>,
    id: String,
    source: Input,
    original: [u32; 2],
    seconds: f64,
    speed: f32,
    playing: bool,
}

struct Slot {
    motion: motion::Motion,
    input: Input,
    decoder: Result<device::Decoder, String>,
    texture: Option<egui::TextureHandle>,
}

#[derive(Default)]
pub(crate) struct Videos {
    planes: planes::Pool,
    waiting_for_frame: bool,
    pub(crate) low_quality: bool,
    active: HashMap<String, Slot>,
}

// The gallery can show clips outside the playhead, and files the user has
// selected but hasn't inserted. Keep one transient decoder and only small
// textures. Never put these frames into the timeline or undo snapshots.
const POSTER_SIDE: u32 = 144;
const POSTER_LIMIT: usize = 48;

#[derive(Default)]
pub(super) struct Posters {
    ready: exomotion_health::Cache<String, Option<egui::TextureHandle>>,
    constrained: bool,
    pending: Option<PosterJob>,
}

struct PosterJob {
    request: Request,
    decoder: Option<device::Decoder>,
    started: std::time::Instant,
}

impl Posters {
    fn store(&mut self, id: String, texture: Option<egui::TextureHandle>) {
        // Cache failures too, so e.g. an unsupported codec isn't retried
        // every frame while the picker is open.
        let size = texture.as_ref().map_or(0, egui::TextureHandle::byte_size);
        let (count, bytes) = self.capacity();
        self.ready.insert(id, texture, size, count, bytes);
    }

    fn capacity(&self) -> (usize, usize) {
        if self.constrained {
            (24, 2 << 20)
        } else {
            (POSTER_LIMIT, 4 << 20)
        }
    }

    pub(super) fn lookup(
        &mut self,
        ctx: &egui::Context,
        media: &MediaRef,
        load: bool,
    ) -> Option<egui::TextureId> {
        if let Some(entry) = self.ready.get(&media.id) {
            return entry.as_ref().map(egui::TextureHandle::id);
        }
        if !load || self.pending.is_some() {
            return None;
        }
        let original = [media.width?, media.height?];
        super::validate_dimensions(original[0], original[1]).ok()?;
        let ratio = (POSTER_SIDE as f64 / f64::from(original[0].max(original[1]))).min(1.);
        let size = original.map(|side| (f64::from(side) * ratio).round().max(1.) as u32);
        let source = Input {
            uri: media.uri.clone(),
            size,
            fps: 30.,
            gif_playback: Default::default(),
        };
        let decoder = if media.kind == MediaKind::Video {
            match device::Decoder::new(&source, ctx, false) {
                Ok(d) => Some(d),
                Err(_) => {
                    self.store(media.id.clone(), None);
                    return None;
                }
            }
        } else {
            None
        };
        self.pending = Some(PosterJob {
            request: Request {
                motion: Vec::new(),
                id: media.id.clone(),
                source,
                original,
                seconds: (media.duration_ms.unwrap_or(0) as f64 / 10000.).min(0.15),
                speed: 1.,
                playing: false,
            },
            decoder,
            started: std::time::Instant::now(),
        });
        ctx.request_repaint();
        None
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context, visible: bool) {
        self.constrained = crate::playback::pressure(ctx) == exomotion_health::Pressure::High;
        let (count, bytes) = self.capacity();
        self.ready.trim(count, bytes);
        let Some(mut job) = self.pending.take() else {
            return;
        };
        if !visible {
            return;
        }
        let result = if let Some(decoder) = &mut job.decoder {
            decoder.frame(&job.request, ctx)
        } else {
            still_thumbnail(&job.request.source.uri).map(Some)
        };
        let texture = match result {
            Ok(Some(image)) => Some(ctx.load_texture(
                format!("poster-{}", job.request.id),
                image,
                egui::TextureOptions::LINEAR,
            )),
            Ok(None) if job.started.elapsed().as_secs() < 12 => {
                self.pending = Some(job);
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
                return;
            }
            _ => None,
        };
        self.store(job.request.id, texture);
    }
}

fn still_thumbnail(uri: &str) -> Result<egui::ColorImage, String> {
    let data = uri
        .strip_prefix("data:image/")
        .and_then(|s| s.split_once(','))
        .ok_or("Choose an embedded image")?;
    let image = super::decode_image(&super::raw(data.1)?)?;
    let rgba = image.thumbnail(POSTER_SIDE, POSTER_SIDE).into_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

fn collect(s: &EditorState, limit: u32, solo: bool) -> Result<(Vec<Request>, bool), String> {
    fn visible<'a>(layers: &'a [Layer], id: &str, at: f32) -> Option<&'a Layer> {
        layers
            .iter()
            .filter(|l| l.visible && (l.start_sec..l.end_sec).contains(&at))
            .find_map(|l| {
                if l.id == id {
                    Some(l)
                } else if l.children.is_empty() {
                    None
                } else {
                    visible(&l.children, id, at)
                }
            })
    }
    let mut requests = Vec::new();
    let mut extra = Vec::new();
    for t in s
        .project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video)
    {
        let Some(clip) = t.clips.first() else {
            continue;
        };
        let Some(media) = s.project.media.iter().find(|m| {
            m.id == clip.media_id
                && (m.uri.starts_with("data:image/gif;")
                    || m.kind == MediaKind::Video && !m.uri.starts_with("data:image/"))
        }) else {
            continue;
        };
        let Some(layer) =
            visible(&s.layers, &t.id, s.playhead_sec).filter(|l| l.kind == LayerKind::Media)
        else {
            continue;
        };
        if solo
            && !s
                .preview_controller()
                .is_some_and(|n| s.follows_null(layer, &n.id))
        {
            continue;
        }
        let [w, h] = [media.width.unwrap_or(0), media.height.unwrap_or(0)];
        super::validate_dimensions(w, h)?;
        let ratio = (f64::from(limit) / f64::from(w.max(h))).min(1.);
        let size = [w, h].map(|side| (f64::from(side) * ratio).round().max(1.) as u32);
        let speed = layer.speed.clamp(0.25, 4.);
        let playhead = crate::motion_effects::visual_time(layer, s.playhead_sec, s.fps());
        let request = |playhead: f32, id: String| -> Result<Request, String> {
            let time = crate::audio::source_elapsed(layer, playhead);
            let start = clip.source_in_ms as f64 / 1000.;
            let end = if media.uri.starts_with("data:image/gif;") {
                start + crate::audio::source_elapsed(layer, layer.end_sec)
            } else {
                clip.source_out_ms.or(media.duration_ms).unwrap_or(0) as f64 / 1000.
            };
            if end <= start || !time.is_finite() {
                return Err("Video has an invalid source duration".into());
            }
            let position = if clip.reverse {
                end - time - 0.001
            } else {
                start + time
            };
            let seconds = position.clamp(start, (end - 0.001).max(start));
            let rate = s.project.frame_rate;
            let fps =
                (f64::from(rate.numerator) / f64::from(rate.denominator.max(1))).clamp(1., 240.);
            Ok(Request {
                motion: motion::plans(layer, start, end, (playhead - layer.start_sec) * fps as f32),
                id,
                source: Input {
                    uri: media.uri.clone(),
                    size,
                    fps,
                    gif_playback: layer.media_display.gif_playback,
                },
                original: [w, h],
                seconds,
                speed,
                playing: s.playing && !clip.reverse && position < end,
            })
        };
        requests.push(request(playhead, layer.id.clone())?);
        for (i, at) in crate::viewport::instances::media_times(layer, playhead, s.fps())
            .into_iter()
            .enumerate()
        {
            if extra.len() == 8 {
                break;
            }
            let key = crate::viewport::instances::media_key(&layer.id, i);
            if s.project.tracks.iter().any(|track| track.id == key) {
                return Err("Unexpected reserved video layer ID".into());
            }
            extra.push(request(at, key)?);
        }
    }
    if requests.len() > 8 {
        return Err("At most eight simultaneous video streams are supported".into());
    }
    // Primary tracks always have priority. Never silently export the wrong frame.
    let limited = requests.len() + extra.len() > 8;
    requests.extend(extra.into_iter().take(8 - requests.len()));
    Ok((requests, limited))
}

impl Videos {
    pub(crate) fn clear(&mut self) {
        self.planes.clear();
        self.active.clear()
    }

    pub(crate) fn update(&mut self, ctx: &egui::Context, s: &mut EditorState) -> bool {
        self.waiting_for_frame = false;
        const ANALYZING: &str = "Analyzing video motion…";
        match self.update_inner(ctx, s, None) {
            Err(error) => {
                s.status = Some(error);
                return false;
            }
            Ok(()) if self.active.values().any(|slot| slot.motion.pending()) => {
                if s.status.as_deref() != Some(ANALYZING) {
                    s.status = Some(ANALYZING.into());
                    ctx.request_repaint();
                }
            }
            Ok(()) if s.status.as_deref() == Some(ANALYZING) => {
                s.status = None;
                ctx.request_repaint();
            }
            Ok(()) => {}
        }
        !self.waiting_for_frame && !self.active.values().any(|slot| slot.motion.pending())
    }

    pub(crate) fn render(
        &mut self,
        ctx: &egui::Context,
        s: &mut EditorState,
        edge: u32,
    ) -> Result<(), String> {
        self.update_inner(ctx, s, Some(edge))
    }

    fn update_inner(
        &mut self,
        ctx: &egui::Context,
        s: &mut EditorState,
        export_edge: Option<u32>,
    ) -> Result<(), String> {
        let plane_side = export_edge
            .unwrap_or_else(|| crate::playback::resolution(ctx).map_or(1024, |[w, h]| w.max(h)));
        self.waiting_for_frame = self
            .planes
            .update(ctx, s, plane_side, export_edge.is_some())?;
        if self.active.is_empty()
            && !s
                .project
                .media
                .iter()
                .any(|m| m.kind == MediaKind::Video || m.uri.starts_with("data:image/gif;"))
        {
            return Ok(());
        }
        let exact = export_edge.is_some();
        let limit = if let Some(edge) = export_edge {
            edge
        } else if let Some([w, h]) = crate::playback::resolution(ctx) {
            w.max(h).min(if self.low_quality { 1280 } else { 4096 })
        } else if self.low_quality {
            512
        } else {
            1024
        };
        let limit = limit.min(ctx.input(|i| i.max_texture_side as u32));
        let (requests, limited) = collect(s, limit, !exact && s.null_preview && s.null_solo)?;
        const LIMIT: &str =
            "Video repeats need more than eight simultaneous frames. Reduce the count or delay.";
        if limited && exact {
            return Err(LIMIT.into());
        }
        self.active.retain(|id, slot| {
            let keep = requests
                .iter()
                .any(|req| req.id == *id && slot.input.same(&req.source));
            if !keep {
                if let Some(t) = &slot.texture {
                    crate::pixel_effects::forget(ctx, t.id());
                }
            }
            if !keep
                && s.image_previews.get(id).is_some_and(|(t, _)| {
                    slot.texture
                        .as_ref()
                        .is_some_and(|prev| prev.id() == t.id())
                })
            {
                s.image_previews.remove(id);
            }
            keep
        });
        let mut failure = limited.then(|| LIMIT.to_string());
        for req in requests {
            let slot = self.active.entry(req.id.clone()).or_insert_with(|| Slot {
                motion: Default::default(),
                decoder: device::Decoder::new(&req.source, ctx, exact),
                input: req.source.clone(),
                texture: None,
            });
            let decoder = match &mut slot.decoder {
                Ok(decoder) => decoder,
                Err(msg) => {
                    if exact {
                        return Err(msg.clone());
                    }
                    failure = Some(msg.clone());
                    continue;
                }
            };
            if !req.motion.is_empty() && slot.motion.needs_source() {
                decoder.refresh();
            }
            let decoded = match decoder.frame(&req, ctx) {
                Ok(image) => image,
                Err(e) => {
                    if exact {
                        return Err(e);
                    }
                    slot.decoder = Err(e.clone());
                    failure = Some(e);
                    continue;
                }
            };
            // Poll even when paused. An analysis may complete or get disabled
            // while the decoder has no new frame to upload.
            let wanted = (req.seconds * req.source.fps + 0.0001).floor() as u64;
            self.waiting_for_frame |= decoder.frame_index() != Some(wanted);
            let frame = decoder.frame_index().unwrap_or_default();
            match slot.motion.process(&req, decoded, frame, exact, ctx) {
                Ok(Some(image)) => {
                    let pixels = Arc::new(image);
                    let image = pixels.clone();
                    if !exact
                        && slot
                            .texture
                            .as_ref()
                            .is_some_and(|t| s.preview_frames.holds(t.id()))
                    {
                        if let Some(prev) = slot.texture.take() {
                            crate::pixel_effects::forget(ctx, prev.id());
                        }
                    }
                    if let Some(t) = &mut slot.texture {
                        t.set(image, egui::TextureOptions::LINEAR);
                    } else {
                        slot.texture = Some(ctx.load_texture(
                            format!("frame-{}", req.id),
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    if let Some(tex) = &slot.texture {
                        crate::pixel_effects::remember(ctx, tex.id(), pixels);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if exact {
                        return Err(e);
                    }
                    failure = Some(e);
                    continue;
                }
            }
            self.waiting_for_frame |= slot.texture.is_none();
            if let Some(texture) = &slot.texture {
                s.image_previews
                    .insert(req.id, (texture.clone(), req.original));
            }
        }
        failure.map_or(Ok(()), Err)
    }
}
