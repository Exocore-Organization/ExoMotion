//! Native 2D atlas-to-GIF compiler. The source artwork is never rewritten.
use crate::state::{EditorState, Layer};
use eframe::egui;
use image::{codecs::gif::{GifEncoder, Repeat}, imageops, Delay, Frame, RgbaImage};
use serde::{Deserialize, Serialize};

pub(crate) const MAX_FRAMES: usize = 256;
const MAX_SIDE: u32 = 1024;
const MAX_WORK_PIXELS: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recipe {
    /// Ordered source-pixel rectangles [x, y, width, height].
    pub frames: Vec<[u32; 4]>,
    pub fps: u32,
    pub scale: u32,
    pub color_key: Option<[u8; 3]>,
    pub tolerance: u8,
}

pub(crate) struct Encoded {
    pub bytes: Vec<u8>,
    pub dimensions: [u32; 2],
    pub period_ms: u64,
}

pub(crate) fn usable(layer: &Layer) -> bool {
    crate::portrait::usable(layer)
}

pub(crate) fn source(state: &EditorState, id: &str) -> Result<RgbaImage, String> {
    let layer = state.active_layers().iter().find(|l| l.id == id)
        .filter(|l| usable(l)).ok_or("Select a still PNG, JPEG or WebP sprite sheet")?;
    let uri = layer.source.as_ref().ok_or("Missing sprite sheet")?;
    let (_, payload) = uri.split_once(',').ok_or("Invalid embedded image")?;
    Ok(crate::media::decode_image(&crate::media::raw(payload)?)?.into_rgba8())
}

/// Validate source coordinates and memory before copying/encoding any pixels.
fn dimensions(recipe: &Recipe, source: [u32; 2]) -> Result<[u32; 2], String> {
    if recipe.frames.is_empty() || recipe.frames.len() > MAX_FRAMES {
        return Err(format!("Select 1–{MAX_FRAMES} frames"));
    }
    if !(1..=60).contains(&recipe.fps) || !(1..=8).contains(&recipe.scale) {
        return Err("Frame rate 1–60 FPS; nearest-neighbor scale 1–8×".into());
    }
    let mut size = [0, 0];
    for &[x, y, w, h] in &recipe.frames {
        if w == 0 || h == 0 || x.checked_add(w).is_none_or(|end| end > source[0])
            || y.checked_add(h).is_none_or(|end| end > source[1]) {
            return Err("Frame rectangle outside the sprite sheet".into());
        }
        size[0] = size[0].max(w);
        size[1] = size[1].max(h);
    }
    size = size.map(|d| d.checked_mul(recipe.scale).unwrap_or(u32::MAX));
    if size.iter().any(|d| *d > MAX_SIDE)
        || u64::from(size[0]) * u64::from(size[1]) * recipe.frames.len() as u64 > MAX_WORK_PIXELS {
        return Err("Animation exceeds the 1024-pixel side or 16-megapixel total-frame budget. Reduce crop size, upscale or frame count.".into());
    }
    Ok(size)
}

fn frame_pixels(source: &RgbaImage, recipe: &Recipe, index: usize, size: [u32; 2]) -> RgbaImage {
    let [x, y, w, h] = recipe.frames[index];
    let mut raw = imageops::crop_imm(source, x, y, w, h).to_image();
    for px in raw.pixels_mut() {
        let keyed = recipe.color_key.is_some_and(|key|
            (0..3).all(|i| px[i].abs_diff(key[i]) <= recipe.tolerance));
        // GIF supports binary transparency. Preserve clear silhouette and
        // threshold partial alpha explicitly rather than matting on a color.
        if keyed || px[3] < 128 {
            px.0 = [0, 0, 0, 0];
        } else {
            px[3] = 255;
        }
    }
    let scaled = if recipe.scale > 1 {
        imageops::resize(&raw, w * recipe.scale, h * recipe.scale, imageops::FilterType::Nearest)
    } else {
        raw
    };
    let mut out = RgbaImage::new(size[0], size[1]);
    // Equal output canvas and bottom-center anchor prevent jumps caused by
    // different crop sizes in an irregular sprite sheet.
    let px = (size[0] - scaled.width()) / 2;
    let py = size[1] - scaled.height();
    imageops::replace(&mut out, &scaled, i64::from(px), i64::from(py));
    out
}

// GIF stores integer centiseconds. Rounding cumulative ticks instead of
// each frame independently keeps e.g. 12/24/30 fps cycles correctly paced.
fn tick(index: usize, fps: u32) -> u64 {
    (index as u64 * 100 + u64::from(fps) / 2) / u64::from(fps)
}

pub(crate) fn encode(source: &RgbaImage, recipe: &Recipe) -> Result<Encoded, String> {
    let size = dimensions(recipe, [source.width(), source.height()])?;
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        for i in 0..recipe.frames.len() {
            let delay = (tick(i + 1, recipe.fps) - tick(i, recipe.fps)).max(1) as u32 * 10;
            let pixels = frame_pixels(source, recipe, i, size);
            encoder.encode_frame(Frame::from_parts(pixels, 0, 0, Delay::from_numer_denom_ms(delay, 1)))
                .map_err(|e| format!("Encode sprite frame {}: {e}", i + 1))?;
        }
    }
    if bytes.len() > crate::media::LIMIT {
        return Err("Generated GIF exceeds the native 20 MiB media limit".into());
    }
    Ok(Encoded { bytes, dimensions: size, period_ms: tick(recipe.frames.len(), recipe.fps) * 10 })
}

/// Use the existing actual media insertion path (timeline, source archive,
/// playback, preview and undo). Keep the sheet, optionally hidden.
pub(crate) fn insert(
    ctx: &egui::Context,
    state: &mut EditorState,
    source_id: &str,
    name: &str,
    encoded: Encoded,
    hide_sheet: bool,
) -> Result<String, String> {
    if !state.active_layers().iter().any(|l| l.id == source_id && usable(l)) {
        return Err("Sprite sheet changed or was removed".into());
    }
    let asset = crate::media::Asset::read(name, encoded.bytes)?;
    let id = asset.insert(ctx, state)?;
    if hide_sheet {
        if let Some(layer) = state.active_layers_mut().iter_mut().find(|l| l.id == source_id) {
            layer.visible = false;
        }
    }
    state.status = Some("Sprite animation added · loops for the whole layer. Use Speed to retime.".into());
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{AnimationDecoder, codecs::gif::GifDecoder, Rgba};
    use std::io::Cursor;

    #[test]
    fn sprite_sequence_compiles_real_order_delays_key_and_anchor() {
        let key = Rgba([0, 255, 0, 255]);
        let mut source = RgbaImage::from_pixel(6, 2, key);
        source.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        source.put_pixel(3, 0, Rgba([0, 0, 255, 255]));
        let recipe = Recipe { frames: vec![[2,0,2,1],[0,0,2,2],[2,0,2,1]], fps: 24,
            scale: 2, color_key: Some([0,255,0]), tolerance: 0 };
        let output = encode(&source, &recipe).unwrap();
        assert_eq!(output.dimensions, [4,4]);
        assert_eq!(output.period_ms, 130);
        let frames = GifDecoder::new(Cursor::new(output.bytes)).unwrap()
            .into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 3);
        let colors = [
            ([0,0,255,255], [2,2], [0,0]),
            ([255,0,0,255], [0,0], [2,2]),
            ([0,0,255,255], [2,2], [0,0]),
        ];
        for (f, (color, solid, clear)) in frames.iter().zip(colors) {
            assert_eq!(f.buffer().get_pixel(solid[0], solid[1]).0, color);
            assert_eq!(f.buffer().get_pixel(clear[0], clear[1])[3], 0);
        }
        let delay: u32 = frames.iter().map(|f| { let (n,d)=f.delay().numer_denom_ms(); n/d }).sum();
        assert_eq!(delay, 130);
    }

    #[test]
    fn sprite_sequence_rejects_invalid_and_excessive_work() {
        let mut recipe = Recipe { frames: vec![[0,0,64,64]], fps: 12, scale: 1,
            color_key: None, tolerance: 0 };
        assert_eq!(dimensions(&recipe,[64,64]).unwrap(), [64,64]);
        recipe.frames = vec![[u32::MAX,0,1,1]];
        assert!(dimensions(&recipe,[64,64]).is_err());
        recipe.frames = vec![[0,0,0,1]];
        assert!(dimensions(&recipe,[64,64]).is_err());
        recipe.frames = vec![[0,0,1024,1024]; 17];
        assert!(dimensions(&recipe,[1024,1024]).is_err());
        recipe.frames = vec![[0,0,1,1]];
        recipe.fps = 0;
        assert!(dimensions(&recipe,[64,64]).is_err());
    }
}
