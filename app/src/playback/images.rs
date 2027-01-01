//! One in-flight still or fill resize per editor. Keep the previous texture visible
//! until its replacement is ready. Undo and the exporter retain original sources.
use crate::state::{fill_preview_key, Layer};
use eframe::egui::{self, ColorImage, TextureHandle, TextureId};
use std::{collections::HashMap, sync::mpsc};

type Images = HashMap<String, (TextureHandle, [u32; 2])>;
struct Pending {
    key: String,
    old: TextureId,
    limit: u32,
    rx: mpsc::Receiver<Option<ColorImage>>,
}
#[derive(Default)]
pub(crate) struct Proxies {
    job: Option<Pending>,
    failed: Vec<TextureId>,
    limit: u32,
    checked: bool,
}

impl Proxies {
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        layers: &[Layer],
        images: &mut Images,
        frames: &mut crate::frame_cache::Frames,
        dirty: bool,
    ) {
        let limit = super::image_limit(ctx)
            .min(ctx.input(|i| i.max_texture_side as u32))
            .max(1);
        if limit != self.limit || dirty {
            self.checked = false;
            if limit != self.limit {
                self.failed.clear();
                self.limit = limit;
            }
        }
        if self.checked || (images.is_empty() && self.job.is_none()) {
            return;
        }
        if let Some(job) = &self.job {
            let pixels = match job.rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                value => value.ok().flatten(),
            };
            if job.limit == limit {
                if let Some((old, _)) = images.get_mut(&job.key).filter(|(t, _)| t.id() == job.old)
                {
                    if let Some(image) = pixels {
                        let image = std::sync::Arc::new(image);
                        crate::pixel_effects::forget(ctx, old.id());
                        *old =
                            ctx.load_texture(&job.key, image.clone(), egui::TextureOptions::LINEAR);
                        crate::pixel_effects::remember(ctx, old.id(), image);
                        frames.invalidate();
                    } else {
                        self.failed.push(job.old);
                    }
                }
            }
            self.job = None;
        }
        self.failed
            .retain(|id| images.values().any(|(t, _)| t.id() == *id));
        let mut all = vec![];
        crate::state::collect_layers(layers, &mut all);
        for l in all {
            for (fill, src) in [(false, &l.source), (true, &l.fill_media_source)] {
                let Some(src) = src.as_ref() else { continue };
                if src.starts_with("data:image/gif;") || src.starts_with("builtin:") {
                    continue;
                }
                let key = if fill {
                    fill_preview_key(&l.id)
                } else {
                    l.id.clone()
                };
                let Some((t, [w, h])) = images.get(&key) else {
                    continue;
                };
                if self.failed.contains(&t.id())
                    || t.resolution().into_iter().max().unwrap() as u32 == limit.min(*w.max(h))
                {
                    continue;
                }
                let (tx, rx) = mpsc::sync_channel(1);
                let source = src.clone();
                let wake = ctx.clone();
                if std::thread::Builder::new()
                    .name("exo-image-proxy".into())
                    .spawn(move || {
                        let image = decode(&source, limit).ok().map(|(im, _)| im);
                        if tx.send(image).is_ok() {
                            wake.request_repaint();
                        }
                    })
                    .is_ok()
                {
                    self.job = Some(Pending {
                        key,
                        old: t.id(),
                        limit,
                        rx,
                    });
                    return;
                }
                self.failed.push(t.id());
            }
        }
        self.checked = true;
    }
}

// Keep orientation, decode limits and alpha identical for the UI and worker.
fn decode(source: &str, limit: u32) -> Result<(ColorImage, [u32; 2]), String> {
    let im = if let Some(data) = source.strip_prefix("data:image/") {
        let (_, payload) = data.split_once(',').ok_or("Malformed image")?;
        crate::media::decode_image(&crate::media::raw(payload)?)?
    } else if source.starts_with("builtin:") {
        crate::inspector::decode_fill_source(source)?
    } else {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(source)
            .and_then(|file| file.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        crate::media::decode_image(&bytes)?
    };
    let original = [im.width(), im.height()];
    let rgba = if im.width().max(im.height()) > limit {
        im.thumbnail(limit, limit)
    } else {
        im
    }
    .into_rgba8();
    Ok((
        ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        ),
        original,
    ))
}

// Load stills only when their shot enters the preview and release them on exit.
// Video slots are managed independently by Videos.
#[derive(Default)]
pub(crate) struct Active {
    keys: Vec<String>,
}
impl Active {
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        s: &mut crate::state::EditorState,
        limit: u32,
    ) -> Result<(), String> {
        let limit = limit.min(ctx.input(|i| i.max_texture_side as u32)).max(1);
        fn visit(
            ctx: &egui::Context,
            images: &mut Images,
            keys: &mut Vec<String>,
            layers: &[Layer],
            time: f32,
            limit: u32,
        ) -> Result<(), String> {
            for l in layers {
                if !l.visible || !(l.start_sec..l.end_sec).contains(&time) {
                    continue;
                }
                visit(ctx, images, keys, &l.children, time, limit)?;
                for (fill, src) in [(false, &l.source), (true, &l.fill_media_source)] {
                    let Some(src) = src else { continue };
                    if src.starts_with("data:image/gif;") && !fill {
                        continue;
                    }
                    let key = if fill {
                        fill_preview_key(&l.id)
                    } else {
                        l.id.clone()
                    };
                    if !images.contains_key(&key) {
                        let (image, dimensions) = decode(src, limit)?;
                        let pixels = std::sync::Arc::new(image);
                        let t =
                            ctx.load_texture(&key, pixels.clone(), egui::TextureOptions::LINEAR);
                        crate::pixel_effects::remember(ctx, t.id(), pixels);
                        images.insert(key.clone(), (t, dimensions));
                    }
                    keys.push(key);
                }
            }
            Ok(())
        }
        let mut next = Vec::with_capacity(self.keys.len());
        visit(
            ctx,
            &mut s.image_previews,
            &mut next,
            &s.layers,
            s.playhead_sec,
            limit,
        )?;
        for key in &self.keys {
            if !next.contains(key) {
                if let Some((t, _)) = s.image_previews.remove(key) {
                    crate::pixel_effects::forget(ctx, t.id());
                }
            }
        }
        self.keys = next;
        Ok(())
    }
}
