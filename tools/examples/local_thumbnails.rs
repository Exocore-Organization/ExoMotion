//! Prepare a per-user offline pack. No source artwork is embedded in an executable.
use image::{
    codecs::webp::{WebPDecoder, WebPEncoder},
    AnimationDecoder, ImageDecoder,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    error::Error,
    fs,
    io::{Cursor, Write},
    path::PathBuf,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// Keep the still for old readers and for low memory. Group adjacent source
// frames into at most 32 cells, preserving the duration of each group.
fn motion(bytes: &[u8], count: usize) -> Result<Vec<u8>> {
    let cells = count.min(32);
    let mut tiles = Vec::with_capacity(cells);
    let mut ends = vec![0u32; cells];
    let mut elapsed = 0u32;
    for (index, frame) in WebPDecoder::new(Cursor::new(bytes))?
        .into_frames()
        .enumerate()
    {
        let frame = frame?;
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = n / d.max(1);
        elapsed += if ms == 0 { 100 } else { ms.clamp(16, 10000) };
        let cell = index * cells / count;
        ends[cell] = elapsed;
        if cell == tiles.len() {
            tiles.push(image::imageops::thumbnail(frame.buffer(), 80, 80));
        }
    }
    if tiles.len() != cells {
        return Err("Incomplete WebP animation".into());
    }
    // Same entry size cap as EXOTILE1. The on-device renderer changes UVs
    // only, with no per-frame decode, texture uploads or unbounded caches.
    for side in [80, 64, 48, 36] {
        let mut sheet = image::RgbaImage::new(side * 4, side * cells.div_ceil(4) as u32);
        for (idx, tile) in tiles.iter().enumerate() {
            let cell =
                image::imageops::resize(tile, side, side, image::imageops::FilterType::Triangle);
            image::imageops::replace(
                &mut sheet,
                &cell,
                (idx as i64 % 4) * side as i64,
                (idx as i64 / 4) * side as i64,
            );
        }
        let mut data = vec![cells as u8];
        for ms in &ends {
            data.extend(ms.to_le_bytes());
        }
        WebPEncoder::new_lossless(&mut data).encode(
            &sheet,
            sheet.width(),
            sheet.height(),
            image::ExtendedColorType::Rgba8,
        )?;
        if data.len() <= 192 * 1024 {
            return Ok(data);
        }
    }
    Err("Animation exceeds the thumbnail budget".into())
}

fn entry(pack: &mut Vec<u8>, name: &str, data: &[u8]) -> Result<()> {
    if name.len() > 128 || !(12..=192 * 1024).contains(&data.len()) {
        return Err(format!("Invalid entry {name}").into());
    }
    pack.write_all(&(name.len() as u16).to_le_bytes())?;
    pack.write_all(&(data.len() as u32).to_le_bytes())?;
    pack.write_all(name.as_bytes())?;
    pack.write_all(data)?;
    Ok(())
}

fn thumbnail(bytes: &[u8], frame: usize) -> Result<Vec<u8>> {
    let decoder = WebPDecoder::new(Cursor::new(bytes))?;
    let (w, h) = decoder.dimensions();
    if w.max(h) > 2048 || w.min(h) == 0 {
        return Err("Unexpected WebP size".into());
    }
    let rgba = if decoder.has_animation() {
        decoder
            .into_frames()
            .nth(frame)
            .ok_or("Missing animation frame")??
            .into_buffer()
    } else {
        image::DynamicImage::from_decoder(decoder)?.into_rgba8()
    };
    let tile = image::imageops::thumbnail(&rgba, 160, 160);
    if !tile.pixels().any(|p| p[3] != 0) {
        return Err("Empty tile".into());
    }
    let mut data = Vec::new();
    WebPEncoder::new_lossless(&mut data).encode(
        &tile,
        160,
        160,
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(data)
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let src = args.next().ok_or("Expected thumb directory")?;
    let report: Value =
        serde_json::from_slice(&fs::read(args.next().ok_or("Expected binding report")?)?)?;
    let library = args.next().ok_or("Expected ExoMotion library")?;
    let registry = exomotion_shared::effects::EffectCatalog::bundled()?;
    let mut encoded = HashMap::new();
    let mut animations = HashMap::new();
    let mut pack = Vec::from(*b"EXOTILE1");
    let bindings = report["bindings"].as_object().ok_or("Invalid bindings")?;
    for (uid, b) in bindings {
        let key = b["key"].as_str().ok_or("No effect key")?;
        let def = registry.get(key).ok_or("Unknown effect")?;
        if def.raw["canonical"] != *uid {
            return Err(format!("Effect ID mismatch for {key}").into());
        }
        for (role, suffix) in [("foreground", ""), ("background", "#bg")] {
            let file = b[role].as_str().ok_or("Missing filename")?;
            if !encoded.contains_key(file) {
                let meta = &report["files"][file];
                let raw = fs::read(src.join(file))?;
                if meta["sha256"] != format!("{:x}", Sha256::digest(&raw)) {
                    return Err(format!("Changed {file}").into());
                }
                let frames = meta["frames"].as_u64().ok_or("Missing frame count")? as usize;
                let tile = thumbnail(&raw, frames / 2).map_err(|e| format!("{file}: {e}"))?;
                if frames > 1 && suffix.is_empty() {
                    animations.insert(
                        file,
                        motion(&raw, frames).map_err(|e| format!("{file}: {e}"))?,
                    );
                }
                encoded.insert(file, tile);
            }
            let name = format!("{key}{suffix}");
            entry(&mut pack, &name, &encoded[file])?;
            if let Some(data) = animations.get(file) {
                entry(&mut pack, &format!("{name}#motion"), data)?;
            }
        }
    }
    if bindings.is_empty() || pack.len() > 40 << 20 {
        return Err("Unexpected pack size".into());
    }
    fs::create_dir_all(&library)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&library)?;
    tmp.write_all(&pack)?;
    tmp.as_file().sync_all()?;
    let dst = library.join("effect-thumbnails.local");
    tmp.persist(&dst)?;
    println!(
        "{} IDs, {} WebP files, {} animations, {} bytes in {}",
        bindings.len(),
        encoded.len(),
        animations.len(),
        pack.len(),
        dst.display()
    );
    Ok(())
}
