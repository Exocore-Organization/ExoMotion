//! Offline artwork with optional animated effect sheets.
pub(crate) mod local;
mod motion;
use eframe::egui::{self, Color32, Pos2, Rect};
use exomotion_health::{Cache, Pressure};
use std::collections::HashMap;

type Tiles = Cache<egui::Id, egui::TextureHandle>;
fn store() -> egui::Id {
    egui::Id::unique("offline-effect-thumbnails")
}

fn capacity(pressure: Pressure) -> (usize, usize) {
    match pressure {
        Pressure::Normal => (48, 12 << 20),
        Pressure::Elevated => (36, 8 << 20),
        Pressure::High => (24, 4 << 20),
    }
}

pub(crate) fn trim(ctx: &egui::Context, pressure: Pressure) {
    motion::trim(ctx, pressure);
    let (count, bytes) = capacity(pressure);
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Tiles>(store())
            .trim(count, bytes)
    });
}

type Art = HashMap<&'static str, &'static [u8]>;

fn index(mut bytes: &'static [u8]) -> Art {
    let mut map = HashMap::new();
    while !bytes.is_empty() {
        let n = u16::from_le_bytes(bytes[..2].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize;
        let (name, rest) = bytes[6..].split_at(n);
        let (image, rest) = rest.split_at(size);
        map.insert(std::str::from_utf8(name).unwrap(), image);
        bytes = rest;
    }
    map
}

fn artwork() -> &'static Art {
    static ART: std::sync::OnceLock<Art> = std::sync::OnceLock::new();
    ART.get_or_init(|| {
        let mut map = index(include_bytes!("../assets/effect-art.bin"));
        map.insert(
            "magnetic-illit",
            include_bytes!("../assets/magnetic.jpg").as_slice(),
        );
        map
    })
}

pub(crate) fn has_art(key: &str) -> bool {
    artwork().contains_key(key)
}

fn load_tile(ctx: &egui::Context, key: &str, background: bool) -> Option<image::RgbaImage> {
    local::tile(ctx, key, background).or_else(|| {
        Some(
            image::load_from_memory(artwork().get(key)?)
                .ok()?
                .into_rgba8(),
        )
    })
}

pub fn tile(ui: &egui::Ui, rect: Rect, key: &str, category: &str, banner: bool) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let key = if banner {
        match category {
            "color" => "brightnesscontrast",
            "drawing" => "electricedges",
            "blur" => "directionalblur",
            "distort" => "wavewarp",
            "procedural" => "starfield",
            "3d" => "cube",
            "move" => "swing",
            "repeat" => "radialrepeat",
            "key" => "chromakey",
            "opacity" => "dissolve",
            "text" => "texttransform",
            _ => "echo",
        }
    } else {
        key
    };
    // Reuse the same sheet for the featured card and its category.
    // Home artwork retains its separate reduced-motion preference.
    if !ui.is_enabled() || category.is_empty() || !motion::paint(ui, rect, key) {
        paint_tile(ui, rect, key, banner);
    }
    if banner {
        ui.painter()
            .rect_filled(rect, 5., Color32::from_black_alpha(132));
    }
}

pub(crate) fn detail(ui: &egui::Ui, rect: Rect, key: &str) {
    if ui.is_rect_visible(rect) && (!ui.is_enabled() || !motion::paint(ui, rect, key)) {
        paint_tile(ui, rect, key, true);
    }
}

pub(crate) fn paint_tile(ui: &egui::Ui, rect: Rect, key: &str, background: bool) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let id = egui::Id::unique(("effect-art", key, background));
    let tex = ui
        .ctx()
        .data_mut(|d| {
            d.get_temp_mut_or_default::<Tiles>(store())
                .get(&id)
                .cloned()
        })
        .or_else(|| {
            let image = load_tile(ui.ctx(), key, background)?;
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            let texture = ui
                .ctx()
                .load_texture(key, image, egui::TextureOptions::LINEAR);
            let (count, bytes) = capacity(crate::playback::pressure(ui.ctx()));
            let size = texture.byte_size();
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Tiles>(store()).insert(
                    id,
                    texture.clone(),
                    size,
                    count,
                    bytes,
                );
            });
            Some(texture)
        });
    let Some(tex) = tex else { return };
    let half = (rect.height() / rect.width().max(1.)).min(1.) * 0.5;
    let uv = Rect::from_min_max(Pos2::new(0., 0.5 - half), Pos2::new(1., 0.5 + half));
    ui.painter()
        .add(egui::epaint::RectShape::filled(rect, 5., Color32::WHITE).with_texture(tex.id(), uv));
}

#[test]
fn every_effect_has_decodable_offline_art() {
    let catalog = exomotion_shared::effects::EffectCatalog::bundled().unwrap();
    for def in catalog.definitions {
        let img = image::load_from_memory(artwork()[def.key.as_str()])
            .unwrap_or_else(|e| panic!("{}: {e}", def.key));
        assert!(img.width() > 8 && img.height() > 8, "{}", def.key);
    }
}
