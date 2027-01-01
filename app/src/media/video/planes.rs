//! Scene media uses the same single-frame workers and exact export decoder
//! as timeline video. The draft and the compositor own separate decoder pools.
use super::{device::Decoder, Input};
use crate::state::Layer;
use eframe::egui::{self, ColorImage};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Surface {
    #[serde(rename = "source")]
    pub uri: Arc<str>,
    pub size: [u32; 2],
    pub start: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

struct Slot {
    input: Input,
    decoder: Result<Decoder, String>,
    frame: Option<Arc<ColorImage>>,
    exact: bool,
    used: bool,
}
#[derive(Default)]
pub(crate) struct Pool {
    slots: HashMap<(String, usize), Slot>,
}
#[derive(Clone, Default)]
pub(crate) struct Pictures {
    pub frames: HashMap<usize, Arc<ColorImage>>,
}
impl Pictures {
    pub fn get(ctx: &egui::Context, layer: &Layer) -> Self {
        ctx.data(|d| d.get_temp::<Arc<HashMap<String, Self>>>(egui::Id::unique("scene-media")))
            .and_then(|m| m.get(&layer.id).cloned())
            .unwrap_or_default()
    }
}

impl Pool {
    pub fn clear(&mut self) {
        self.slots.clear()
    }
    fn begin(&mut self) {
        for s in self.slots.values_mut() {
            s.used = false;
        }
    }
    fn end(&mut self) {
        self.slots.retain(|_, s| s.used)
    }
    pub fn studio(
        &mut self,
        ctx: &egui::Context,
        model: &crate::spatial::Model,
        t: f32,
        fps: f32,
        side: usize,
    ) -> Result<(Pictures, bool), String> {
        self.begin();
        let mut batch = Batch::new(ctx, fps, if side <= 512 { 512 } else { 1024 }, false);
        let result = batch.read(self, "", model, t);
        self.end();
        result.map(|pics| (pics, batch.changed))
    }
    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        state: &crate::state::EditorState,
        side: u32,
        exact: bool,
    ) -> Result<bool, String> {
        self.begin();
        let mut batch = Batch::new(
            ctx,
            state.fps(),
            side.min(if exact { 2048 } else { 1024 }),
            exact,
        );
        let mut images = HashMap::new();
        let result = batch.layers(self, &state.layers, state.playhead_sec, &mut images);
        self.end();
        let key = egui::Id::unique("scene-media");
        ctx.data_mut(|d| {
            if images.is_empty() {
                d.remove::<Arc<HashMap<String, Pictures>>>(key)
            } else {
                d.insert_temp(key, Arc::new(images));
            }
        });
        result.map(|()| batch.waiting)
    }
}
struct Batch<'a> {
    ctx: &'a egui::Context,
    fps: f64,
    side: u32,
    exact: bool,
    waiting: bool,
    changed: bool,
    count: usize,
}
impl<'a> Batch<'a> {
    fn new(ctx: &'a egui::Context, fps: f32, side: u32, exact: bool) -> Self {
        Self {
            ctx,
            fps: f64::from(fps).clamp(1., 240.),
            side: side.max(1),
            exact,
            waiting: false,
            changed: false,
            count: 0,
        }
    }
    fn layers(
        &mut self,
        pool: &mut Pool,
        layers: &[Layer],
        t: f32,
        out: &mut HashMap<String, Pictures>,
    ) -> Result<(), String> {
        for l in layers
            .iter()
            .filter(|l| l.visible && (l.start_sec..l.end_sec).contains(&t))
        {
            if let Some(m) = &l.model {
                let pics = self.read(
                    pool,
                    &l.id,
                    m,
                    t - l.model_origin_sec.unwrap_or(l.start_sec),
                )?;
                if !pics.frames.is_empty() {
                    out.insert(l.id.clone(), pics);
                }
            }
            self.layers(pool, &l.children, t, out)?;
        }
        Ok(())
    }
    fn read(
        &mut self,
        pool: &mut Pool,
        id: &str,
        m: &crate::spatial::Model,
        t: f32,
    ) -> Result<Pictures, String> {
        let mut pics = Pictures::default();
        for (index, media) in m.visible_surfaces() {
            if t + 0.00001 < media.start {
                continue;
            }
            self.count += 1;
            if self.count > 8 {
                return Err("More than eight simultaneous 3D pictures. Hide unused media.".into());
            }
            let [w, h] = media.size;
            crate::media::validate_dimensions(w, h)?;
            let ratio = (self.side as f64 / w.max(h) as f64).min(1.);
            let size = media
                .size
                .map(|x| (x as f64 * ratio).round().max(1.) as u32);
            let input = Input {
                uri: media.uri.clone(),
                size,
                fps: self.fps,
                gif_playback: Default::default(),
            };
            let key = (id.to_owned(), index);
            if pool
                .slots
                .get(&key)
                .is_none_or(|s| s.exact != self.exact || !s.input.same(&input))
            {
                let decoder = Decoder::new(&input, self.ctx, self.exact);
                pool.slots.insert(
                    key.clone(),
                    Slot {
                        input,
                        decoder,
                        frame: None,
                        exact: self.exact,
                        used: true,
                    },
                );
                self.changed = true;
            }
            let slot = pool.slots.get_mut(&key).unwrap();
            slot.used = true;
            let animated =
                media.uri.starts_with("data:image/gif;") || crate::media::embedded(&media.uri);
            let seconds = if animated {
                let elapsed = f64::from((t - media.start).max(0.));
                // Keep the last decoded frame when the user extends a clip.
                media.duration_ms.map_or(elapsed, |ms| {
                    elapsed.min(
                        (((ms as f64 - 0.5) * self.fps / 1000.).ceil().max(1.) - 1.) / self.fps,
                    )
                })
            } else {
                0.
            };
            let decoder = slot.decoder.as_mut().map_err(|s| s.clone())?;
            match decoder.frame_at(seconds, self.fps, false, 1.) {
                Ok(Some(img)) => {
                    slot.frame = Some(Arc::new(img));
                    self.changed = true;
                }
                Ok(None) => {}
                Err(e) => {
                    slot.decoder = Err(e.clone());
                    return Err(e);
                }
            }
            self.waiting |=
                decoder.frame_index() != Some((seconds * self.fps + 0.0001).floor() as u64);
            if let Some(frame) = &slot.frame {
                pics.frames.insert(index, frame.clone());
            }
        }
        Ok(pics)
    }
}
