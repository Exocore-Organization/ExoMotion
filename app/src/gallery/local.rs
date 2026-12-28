//! Seekable WebP pack. Index offsets while loading the workspace.
//! Individual tiles enter the same small LRU as the bundled artwork.
use super::*;
use image::ImageDecoder;
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom},
    path::Path,
    sync::{Arc, Mutex},
};

pub(crate) struct Pack {
    file: Mutex<File>,
    entries: HashMap<String, (u64, usize)>,
    pub(super) motion: HashMap<String, (u64, usize)>,
}

fn id() -> egui::Id {
    egui::Id::unique("local-effect-thumbnails")
}

impl Pack {
    pub(crate) fn open(dir: &Path) -> Option<Self> {
        let path = dir.join("effect-thumbnails.local");
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        Self::from_range(File::open(path).ok()?, 0, meta.len())
    }

    // Stored APK assets and desktop ZIP resources are seekable. Keep only the index and one file handle,
    // so the entire pack never needs to be extracted or held in memory.
    pub(crate) fn open_package(path: &Path) -> Option<Self> {
        let mut apk = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
        let (offset, len) = {
            let approved = "assets/exomotion/effect-thumbnails.pack";
            let name = if apk.file_names().any(|n| n == approved) {
                approved
            } else {
                "assets/exomotion/effect-thumbnails.local"
            };
            let asset = apk.by_name(name).ok()?;
            if asset.compression() != zip::CompressionMethod::Stored
                || asset.size() != asset.compressed_size()
            {
                return None;
            }
            (asset.data_start(), asset.size())
        };
        Self::from_range(apk.into_inner(), offset, len)
    }

    fn from_range(mut file: File, start: u64, len: u64) -> Option<Self> {
        let end = start.checked_add(len)?;
        if !(8..=40 << 20).contains(&len) || end > file.metadata().ok()?.len() {
            return None;
        }
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut magic = [0; 8];
        file.read_exact(&mut magic).ok()?;
        if &magic != b"EXOTILE1" {
            return None;
        }
        let mut entries = HashMap::new();
        let mut pos = start + 8;
        while pos < end {
            if end - pos < 6 {
                return None;
            }
            let mut header = [0; 6];
            file.read_exact(&mut header).ok()?;
            let n = u16::from_le_bytes(header[..2].try_into().ok()?) as usize;
            let size = u32::from_le_bytes(header[2..].try_into().ok()?) as usize;
            if !(1..=128).contains(&n)
                || !(12..=192 * 1024).contains(&size)
                || entries.len() >= 1024
                || 6 + n as u64 + size as u64 > end - pos
            {
                return None;
            }
            let mut name = vec![0; n];
            file.read_exact(&mut name).ok()?;
            let key = String::from_utf8(name).ok()?;
            pos += 6 + n as u64;
            if entries.insert(key, (pos, size)).is_some() {
                return None;
            }
            pos += size as u64;
            file.seek(SeekFrom::Start(pos)).ok()?;
        }
        let motion = entries
            .iter()
            .filter_map(|(k, &loc)| Some((k.strip_suffix("#motion")?.to_owned(), loc)))
            .collect();
        (!entries.is_empty()).then_some(Self {
            motion,
            file: Mutex::new(file),
            entries,
        })
    }

    pub(super) fn read(&self, (offset, bytes): (u64, usize)) -> Option<Vec<u8>> {
        let mut data = vec![0; bytes];
        let mut file = self.file.lock().ok()?;
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(&mut data).ok()?;
        Some(data)
    }
    fn tile(&self, key: &str, background: bool) -> Option<image::RgbaImage> {
        let (offset, bytes) = *if background {
            self.entries.get(&format!("{key}#bg"))
        } else {
            self.entries.get(key)
        }?;
        let data = self.read((offset, bytes))?;
        let decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(data)).ok()?;
        if decoder.dimensions() != (160, 160) || decoder.has_animation() {
            return None;
        }
        let tile = image::DynamicImage::from_decoder(decoder)
            .ok()?
            .into_rgba8();
        let visible = tile.pixels().any(|p| p[3] > 0);
        visible.then_some(tile)
    }

    pub(crate) fn contains(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub(crate) fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| {
            d.remove::<Tiles>(store());
            super::motion::clear(d);
            d.insert_temp(id(), Arc::new(self));
        });
    }
}

pub(crate) fn installed(ctx: &egui::Context) -> Option<Arc<Pack>> {
    ctx.data(|d| d.get_temp::<Arc<Pack>>(id()))
}

pub(super) fn source(ctx: &egui::Context, key: &str) -> Option<Arc<Pack>> {
    installed(ctx).filter(|pack| pack.contains(key))
}

pub(super) fn tile(ctx: &egui::Context, key: &str, background: bool) -> Option<image::RgbaImage> {
    ctx.data(|d| d.get_temp::<Arc<Pack>>(id()))?
        .tile(key, background)
}

#[cfg(test)]
pub(crate) fn test_pack() -> Pack {
    if let Some(apk) = std::env::var_os("EXOMOTION_TEST_APK") {
        // A loose pack must never mask a packaging failure.
        Pack::open_package(Path::new(&apk)).expect("missing or invalid APK artwork")
    } else {
        crate::server::thumbnail_pack().expect("missing personal effect pack")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apk_artwork_is_seekable_and_confined_to_one_stored_asset() {
        use std::io::Write;
        use zip::{write::FileOptions, CompressionMethod, ZipWriter};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preview.apk");
        let write_apk = |method, size, suffix: &str| {
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            let options = FileOptions::default().compression_method(method);
            zip.start_file("classes.dex", options).unwrap();
            zip.write_all(&[42; 512]).unwrap();
            zip.start_file(
                format!("assets/exomotion/effect-thumbnails.{suffix}"),
                options,
            )
            .unwrap();
            zip.write_all(b"EXOTILE1\x07\x00\x0c\x00\x00\x00boxblur")
                .unwrap();
            zip.write_all(&vec![73; size]).unwrap();
            zip.start_file("other", options).unwrap();
            zip.write_all(&[99; 128]).unwrap();
            zip.finish().unwrap();
        };
        for suffix in ["local", "pack"] {
            write_apk(CompressionMethod::Stored, 12, suffix);
            let pack = Pack::open_package(&path).unwrap();
            assert_eq!(pack.read(pack.entries["boxblur"]).unwrap(), [73; 12]);
            drop(pack);
        }
        write_apk(CompressionMethod::Stored, 11, "pack");
        assert!(Pack::open_package(&path).is_none());
        write_apk(CompressionMethod::Deflated, 12, "pack");
        assert!(Pack::open_package(&path).is_none());
    }

    #[test]
    fn malformed_and_missing_art_use_bundled_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("effect-thumbnails.local");
        assert!(Pack::open(dir.path()).is_none());
        let mut bytes = b"EXOTILE1\x07\x00\x0c\x00\x00\x00boxblur".to_vec();
        std::fs::write(&path, &bytes).unwrap();
        assert!(Pack::open(dir.path()).is_none());
        bytes.extend([0; 12]);
        std::fs::write(&path, bytes).unwrap();
        let ctx = egui::Context::default();
        Pack::open(dir.path()).unwrap().install(&ctx);
        assert!(tile(&ctx, "boxblur", false).is_none());
        assert!(tile(&ctx, "blur", true).is_none());
        assert!(super::super::load_tile(&ctx, "boxblur", false).is_some());
    }
    #[test]
    #[ignore = "needs the user's private WebP pack"]
    fn local_pack_matches_each_effect() {
        let pack = test_pack();
        let catalog = exomotion_shared::effects::EffectCatalog::bundled().unwrap();
        let ctx = egui::Context::default();
        pack.install(&ctx);
        let mut local = 0;
        for def in catalog.definitions {
            if def.raw["canonical"].is_string() {
                for bg in [false, true] {
                    assert!(tile(&ctx, &def.key, bg).is_some(), "{} {bg}", def.key);
                }
                local += 1;
            }
            assert!(
                super::super::load_tile(&ctx, &def.key, false).is_some(),
                "{}",
                def.key
            );
        }
        assert_eq!(local, 196);
    }
}
