//! Decode a sheet once off the UI thread. Playback only advances the
//! sampled cell. An absent, damaged or evicted sheet keeps its still.
use super::*;
use image::ImageDecoder;
use std::{
    io::Cursor,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

struct Sheet<T> {
    pixels: T,
    ends: Vec<u32>,
    side: u32,
}
type Decoded = Sheet<egui::ColorImage>;
type Tile = Arc<Sheet<egui::TextureHandle>>;
enum Location {
    Local(Arc<local::Pack>, (u64, usize)),
    Native(&'static [u8]),
}

fn native() -> &'static Art {
    static SHEETS: std::sync::OnceLock<Art> = std::sync::OnceLock::new();
    SHEETS.get_or_init(|| index(include_bytes!("../../assets/effect-motion.bin")))
}

fn decode(data: &[u8]) -> Option<Decoded> {
    let count = *data.first()? as usize;
    if !(2..=32).contains(&count) {
        return None;
    }
    let (header, pixels) = data[1..].split_at_checked(4 * count)?;
    let mut ends = Vec::with_capacity(count);
    for bytes in header.chunks_exact(4) {
        let ms = u32::from_le_bytes(bytes.try_into().ok()?);
        if ms <= ends.last().copied().unwrap_or_default() || ms > 600_000 {
            return None;
        }
        ends.push(ms);
    }
    let decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(pixels)).ok()?;
    let (w, h) = decoder.dimensions();
    let side = w / 4;
    if w != side * 4
        || !(16..=80).contains(&side)
        || h != count.div_ceil(4) as u32 * side
        || decoder.has_animation()
    {
        return None;
    }
    let rgba = image::DynamicImage::from_decoder(decoder)
        .ok()?
        .into_rgba8();
    Some(Sheet {
        pixels: egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw()),
        ends,
        side,
    })
}

impl<T> Sheet<T> {
    fn sample(&self, millis: u64) -> (Rect, Duration) {
        let t = (millis % u64::from(*self.ends.last().unwrap())) as u32;
        let i = self.ends.partition_point(|end| *end <= t);
        let cells = egui::vec2(4., self.ends.len().div_ceil(4) as f32);
        let start = egui::vec2((i % 4) as f32, (i / 4) as f32);
        // Half-texel inset keeps bilinear filtering inside each frame.
        let edge = egui::Vec2::splat(0.5 / self.side as f32);
        let uv = Rect::from_min_max(
            ((start + edge) / cells).to_pos2(),
            ((start + egui::Vec2::splat(1.) - edge) / cells).to_pos2(),
        );
        (uv, Duration::from_millis(u64::from(self.ends[i] - t)))
    }
}

type Job = (egui::Id, Location);
type ResultTile = (egui::Id, Option<Decoded>);
struct Player {
    jobs: mpsc::SyncSender<Job>,
    ready: mpsc::Receiver<ResultTile>,
    pending: Vec<egui::Id>,
    tiles: Cache<egui::Id, Option<Tile>>,
    frame: u64,
    visible: Vec<egui::Id>,
    reserved: usize,
}
impl Player {
    fn new() -> Self {
        let (jobs, requests) = mpsc::sync_channel::<Job>(3);
        let (send, ready) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while let Ok((id, source)) = requests.recv() {
                let sheet = match source {
                    Location::Local(pack, loc) => pack.read(loc).and_then(|bytes| decode(&bytes)),
                    Location::Native(data) => decode(data),
                };
                if send.send((id, sheet)).is_err() {
                    break;
                }
            }
        });
        Self {
            jobs,
            ready,
            pending: vec![],
            tiles: Cache::default(),
            frame: 0,
            visible: vec![],
            reserved: 0,
        }
    }

    fn tile(
        &mut self,
        ctx: &egui::Context,
        id: egui::Id,
        loc: Location,
        limit: usize,
    ) -> Option<Tile> {
        let frame = ctx.cumulative_frame_nr();
        if self.frame != frame {
            self.frame = frame;
            self.visible.clear();
            self.reserved = 0;
        }
        // Native sheets have 8 cells, private packs may have 32. Budget
        // their actual grid size rather than charging every tile for 32.
        let bytes_limit = if limit > 8 { 12 << 20 } else { 4 << 20 };
        if !self.visible.contains(&id) {
            let cost = match &loc {
                Location::Native(data) => usize::from(*data.first()?).div_ceil(4) * 4 * 80 * 80 * 4,
                Location::Local(_, _) => 32 * 80 * 80 * 4,
            };
            if self.visible.len() >= limit || self.reserved + cost > bytes_limit {
                return None;
            }
            self.reserved += cost;
            self.visible.push(id);
        }
        while let Ok((done, decoded)) = self.ready.try_recv() {
            self.pending.retain(|v| *v != done);
            let tile = decoded.map(|s| {
                Arc::new(Sheet {
                    pixels: ctx.load_texture(
                        "effect-motion",
                        s.pixels,
                        egui::TextureOptions::LINEAR,
                    ),
                    ends: s.ends,
                    side: s.side,
                })
            });
            let bytes = tile.as_ref().map_or(0, |t| t.pixels.byte_size());
            self.tiles.insert(done, tile, bytes, limit, bytes_limit);
        }
        if let Some(tile) = self.tiles.get(&id) {
            return tile.clone();
        }
        if !self.pending.contains(&id) && self.jobs.try_send((id, loc)).is_ok() {
            self.pending.push(id);
        }
        if !self.pending.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        None
    }
}

type Store = Arc<Mutex<Player>>;
fn store_id() -> egui::Id {
    egui::Id::unique("animated-effect-sheets")
}
pub(super) fn clear(data: &mut egui::util::IdTypeMap) {
    data.remove::<Store>(store_id());
}

pub(super) fn trim(ctx: &egui::Context, pressure: Pressure) {
    if pressure == Pressure::High {
        ctx.data_mut(clear);
    } else if pressure == Pressure::Elevated {
        if let Some(player) = ctx.data(|d| d.get_temp::<Store>(store_id())) {
            if let Ok(mut p) = player.lock() {
                p.tiles.trim(8, 4 << 20);
            }
        }
    }
}

pub(super) fn paint(ui: &egui::Ui, rect: Rect, key: &str) -> bool {
    let ctx = ui.ctx();
    let limit = match crate::playback::pressure(ctx) {
        Pressure::Normal => 24,
        Pressure::Elevated => 8,
        Pressure::High => return false,
    };
    // Never swap a private still for an unrelated bundled animation.
    let loc = if let Some(pack) = local::source(ctx, key) {
        let Some(&loc) = pack.motion.get(key) else {
            return false;
        };
        Location::Local(pack, loc)
    } else if let Some(data) = native().get(key) {
        Location::Native(data)
    } else {
        return false;
    };
    let player = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with::<Store>(store_id(), || Arc::new(Mutex::new(Player::new())))
            .clone()
    });
    let Some(tile) = player
        .lock()
        .ok()
        .and_then(|mut p| p.tile(ctx, egui::Id::unique(key), loc, limit))
    else {
        return false;
    };
    let (mut uv, delay) = tile.sample(ctx.input(|i| (i.time * 1000.) as u64));
    // Crop wide banners to the central strip of the current cell only.
    let h = (rect.height() / rect.width().max(1.)).min(1.);
    uv = Rect::from_center_size(uv.center(), egui::vec2(uv.width(), uv.height() * h));
    ui.painter().add(
        egui::epaint::RectShape::filled(rect, 5., Color32::WHITE)
            .with_texture(tile.pixels.id(), uv),
    );
    ctx.request_repaint_after(delay.max(Duration::from_millis(33)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the local personal animated WebP pack"]
    fn private_sheets_decode_and_play() {
        let ctx = egui::Context::default();
        local::test_pack().install(&ctx);
        let mut animated = std::collections::HashSet::new();
        for def in exomotion_shared::effects::EffectCatalog::bundled()
            .unwrap()
            .definitions
        {
            let Some(pack) = local::source(&ctx, &def.key) else {
                continue;
            };
            let Some(&loc) = pack.motion.get(&def.key) else {
                continue;
            };
            if !animated.insert(loc) {
                continue;
            }
            let sheet =
                decode(&pack.read(loc).unwrap()).unwrap_or_else(|| panic!("bad sheet {}", def.key));
            let end = *sheet.ends.last().unwrap();
            assert_eq!(sheet.sample(0), sheet.sample(end as u64));
            assert_ne!(sheet.sample(0).0, sheet.sample(end as u64 - 1).0);
        }
        // The binding report maps 134 source files to 145 effect IDs.
        assert_eq!(animated.len(), 145);
    }
    #[test]
    fn native_sheets_cover_the_catalog() {
        let catalog = exomotion_shared::effects::EffectCatalog::bundled().unwrap();
        for def in catalog.definitions {
            let sheet = decode(native()[def.key.as_str()]).unwrap();
            assert_eq!(sheet.ends.len(), 8);
            let w = sheet.side as usize;
            let rgba = sheet.pixels.pixels();
            let changed = (0..w).any(|y| {
                let a = y * 4 * w;
                let b = a + 4 * w * w;
                rgba[a..a + w] != rgba[b..b + w]
            });
            assert!(changed, "unchanged preview for {}", def.key);
        }
    }

    #[test]
    fn browser_moves_uvs_without_loading_a_second_texture() {
        let ctx = egui::Context::default();
        let frame = |time| {
            let output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    let rect = Rect::from_min_size(Pos2::new(15., 15.), egui::Vec2::splat(70.));
                    super::super::tile(ui, rect, "boxblur", "blur", false);
                },
            );
            let brush = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Rect(r) => r.brush.clone(),
                _ => None,
            });
            output.drop_without_applying_deltas();
            brush
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        let first = loop {
            if let Some(b) = frame(0.) {
                if b.uv.width() < 0.3 {
                    break b;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "preview worker stalled"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        let later = frame(1.).unwrap();
        assert_eq!(first.fill_texture_id, later.fill_texture_id);
        assert_ne!(first.uv, later.uv);
        trim(&ctx, Pressure::High);
        assert!(ctx.data(|d| d.get_temp::<Store>(store_id())).is_none());
    }

    #[test]
    fn timed_cells_loop_and_reject_damaged_entries() {
        let sheet = Sheet {
            pixels: (),
            ends: vec![110, 170, 300, 510, 610],
            side: 80,
        };
        assert_eq!(sheet.sample(0), sheet.sample(610));
        assert_eq!(sheet.sample(109).1, Duration::from_millis(1));
        assert!(sheet.sample(110).0.left() > sheet.sample(0).0.right());
        assert!(sheet.sample(510).0.top() > sheet.sample(0).0.bottom());
        for bytes in [&[][..], &[3, 1], &[2, 1, 0, 0, 0, 1, 0, 0, 0], &[255; 20]] {
            assert!(decode(bytes).is_none());
        }
    }
}
