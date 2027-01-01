//! Portable declarative 2D character cutouts. No scripts, external paths or
//! arbitrary execution. The compiler creates ordinary native editable media
//! layers and binds them through the existing rigid 2D rig implementation.
use super::*;
use crate::state::{self, EditorState, Layer, LayerKind};
use base64::engine::general_purpose::STANDARD;
use exomotion_shared::project::{Clip, MediaKind, MediaRef, Rational, Track, TrackKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Seek, SeekFrom},
};

const MAX_ZIP: u64 = 32 << 20;
const MAX_UNPACKED: u64 = 32 << 20;
const MAX_PART: u64 = 8 << 20;
const MAX_MANIFEST: u64 = 256 << 10;
const MAX_THUMB: u64 = 2 << 20;
const MAX_PARTS: usize = 64;
const MAX_ENTRIES: usize = MAX_PARTS + 2;
const MAX_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_KEYS: usize = 128;
const PROJECT_BYTES: u64 = 64 << 20;
const MANIFEST: &str = "manifest.json";
const MAX_SAVED: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Rig2d,
    ReferenceOnly,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

fn require_parent<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(d)
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Part {
    id: String,
    #[serde(deserialize_with = "require_parent")]
    parent: Option<String>,
    z_order: u32,
    file: String,
    source_rect: [u32; 4],
    pivot: [f64; 2],
    sha256: String,
}
impl Part {
    fn dimensions(&self) -> [u32; 2] {
        [
            self.source_rect[2] - self.source_rect[0],
            self.source_rect[3] - self.source_rect[1],
        ]
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Thumbnail {
    file: String,
    size: [u32; 2],
    sha256: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JointPose {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rotation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offset_px: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scale: Option<[f64; 2]>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PoseKey {
    frame: u32,
    #[serde(default)]
    easing: Easing,
    joints: Vec<JointPose>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    kind: Kind,
    id: String,
    name: String,
    source_size: [u32; 2],
    parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thumbnail: Option<Thumbnail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pose_fps: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    poses: Vec<PoseKey>,
}
fn slug(id: &str) -> Result<&str, String> {
    let key = id
        .strip_prefix("character/")
        .ok_or("Use a character/<slug> package ID")?;
    if !story_assets::slug(key) {
        return Err("Invalid package character slug".into());
    }
    Ok(key)
}
fn hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn name(s: &str) -> bool {
    !s.trim().is_empty()
        && s.trim() == s
        && s.chars().count() <= 80
        && !s.chars().any(char::is_control)
}
fn bounds(x: f64, lo: f64, hi: f64) -> bool {
    x.is_finite() && (lo..=hi).contains(&x)
}
fn file_for(id: &str, path: &str) -> bool {
    path == format!("parts/{id}.webp") || path == format!("parts/{id}.png")
}
fn pixels(d: [u32; 2]) -> u64 {
    u64::from(d[0]) * u64::from(d[1])
}
impl Manifest {
    fn check(&self) -> Result<String, String> {
        slug(&self.id)?;
        if self.schema_version != 1
            || !name(&self.name)
            || self.source_size.iter().any(|n| *n == 0 || *n > 8192)
            || pixels(self.source_size) > MAX_PIXELS
        {
            return Err("Invalid schema version, character name or source canvas".into());
        }
        let n = self.parts.len();
        if n == 0 || n > MAX_PARTS || (self.kind == Kind::Rig2d && n < 2) {
            return Err("A real cutout rig requires 2–64 separate joints".into());
        }
        if self.kind == Kind::ReferenceOnly && n != 1 {
            return Err("Reference-only requires one original reference part".into());
        }
        let mut parts = BTreeMap::new();
        let mut order = BTreeSet::new();
        let mut total = 0u64;
        for p in &self.parts {
            if !story_assets::slug(&p.id)
                || !file_for(&p.id, &p.file)
                || !hex(&p.sha256)
                || parts.insert(p.id.as_str(), p).is_some()
                || p.z_order >= n as u32
                || !order.insert(p.z_order)
            {
                return Err("Invalid/duplicate part ID, ZIP path, hash or zOrder".into());
            }
            let [x, y, r, b] = p.source_rect;
            if r <= x
                || b <= y
                || r > self.source_size[0]
                || b > self.source_size[1]
                || !bounds(p.pivot[0], x as f64, r as f64)
                || !bounds(p.pivot[1], y as f64, b as f64)
            {
                return Err(format!("Invalid source rectangle or pivot for {}", p.id));
            }
            let d = p.dimensions();
            if d.iter().any(|n| *n > 4096) || pixels(d) > 16 * 1024 * 1024 {
                return Err("A cutout exceeds 4096px or 16 megapixels".into());
            }
            total = total
                .checked_add(pixels(d))
                .ok_or("Part pixel budget exceeded")?;
        }
        if total > MAX_PIXELS {
            return Err("Total part pixels exceed 32 megapixels".into());
        }
        let roots = self
            .parts
            .iter()
            .filter(|p| p.parent.is_none())
            .collect::<Vec<_>>();
        if roots.len() != 1 {
            return Err("Exactly one root joint is required".into());
        }
        let root = roots[0].id.clone();
        for p in &self.parts {
            let mut seen = BTreeSet::new();
            let mut joint = p;
            while let Some(parent) = joint.parent.as_deref() {
                if !seen.insert(joint.id.as_str()) {
                    return Err("Cutout joint parent cycle".into());
                }
                joint = parts.get(parent).ok_or("Unknown parent joint")?;
            }
            if joint.id != root {
                return Err("Disconnected joint hierarchy".into());
            }
        }
        if let Some(t) = &self.thumbnail {
            if !matches!(t.file.as_str(), "thumbnail.webp" | "thumbnail.png")
                || !hex(&t.sha256)
                || t.size.iter().any(|n| *n == 0 || *n > 2048)
                || pixels(t.size) > 4 * 1024 * 1024
            {
                return Err("Invalid thumbnail file, size or hash".into());
            }
        }
        if self.kind == Kind::ReferenceOnly {
            let p = &self.parts[0];
            if p.id != "reference"
                || p.parent.is_some()
                || p.z_order != 0
                || p.source_rect != [0, 0, self.source_size[0], self.source_size[1]]
                || self.pose_fps.is_some()
                || !self.poses.is_empty()
            {
                return Err(
                    "Reference-only must store one full original reference with no motion keys"
                        .into(),
                );
            }
        }
        if self.poses.is_empty() {
            if self.pose_fps.is_some() {
                return Err("poseFps is only valid with pose keys".into());
            }
        } else {
            let fps = self
                .pose_fps
                .filter(|f| (1..=240).contains(f))
                .ok_or("poseFps must be 1–240")?;
            if self.poses.len() > MAX_KEYS || self.poses[0].frame != 0 {
                return Err(
                    "Pose keys must start at frame zero and contain at most 128 frame entries"
                        .into(),
                );
            }
            let mut last = None;
            let mut baselines = BTreeSet::new();
            let mut changes = 0usize;
            for k in &self.poses {
                if last.is_some_and(|f| k.frame <= f)
                    || u64::from(k.frame) > u64::from(fps) * 3600
                    || k.joints.is_empty()
                    || k.joints.len() > MAX_PARTS
                {
                    return Err(
                        "Pose frames must increase and remain within one hour, with 1–64 joints"
                            .into(),
                    );
                }
                last = Some(k.frame);
                let mut seen = BTreeSet::new();
                for j in &k.joints {
                    if !parts.contains_key(j.id.as_str())
                        || !seen.insert(&j.id)
                        || (j.rotation.is_none() && j.offset_px.is_none() && j.scale.is_none())
                        || j.rotation.is_some_and(|v| !bounds(v, -3600., 3600.))
                        || j.offset_px
                            .is_some_and(|v| v.iter().any(|n| !bounds(*n, -16384., 16384.)))
                        || j.scale
                            .is_some_and(|v| v.iter().any(|n| !bounds(*n, 0.01, 20.)))
                    {
                        return Err("Invalid, unknown or duplicate pose joint transform".into());
                    }
                    changes += 1;
                    if changes > 4096 {
                        return Err("Too many joint transforms in pose keys".into());
                    }
                    for (channel, present) in [
                        (0, j.rotation.is_some()),
                        (1, j.offset_px.is_some()),
                        (2, j.scale.is_some()),
                    ] {
                        if present {
                            let key = (j.id.as_str(), channel);
                            if k.frame == 0 {
                                baselines.insert(key);
                            } else if !baselines.contains(&key) {
                                return Err(
                                    "Every animated joint channel needs a frame-zero baseline"
                                        .into(),
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(root)
    }
}

fn reason(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn file_size(file: &fs::File) -> Result<u64, String> {
    let meta = file.metadata().map_err(reason)?;
    if !meta.is_file() || !(22..=MAX_ZIP).contains(&meta.len()) {
        return Err("Invalid or oversized .exojoint ZIP (32 MiB maximum)".into());
    }
    Ok(meta.len())
}
fn sha_file(file: &mut fs::File, size: u64) -> Result<String, String> {
    file.rewind().map_err(reason)?;
    let mut digest = Sha256::new();
    let n = std::io::copy(&mut (&mut *file).take(size + 1), &mut digest).map_err(reason)?;
    if n != size {
        return Err("Package changed while reading".into());
    }
    file.rewind().map_err(reason)?;
    Ok(format!("{:x}", digest.finalize()))
}
fn preflight(file: &mut fs::File, size: u64) -> Result<usize, String> {
    // Reject excessive central-directory entries *before* zip allocates their
    // metadata. V1 deliberately uses ordinary single-disk non-ZIP64 archives.
    let mut header = [0u8; 4];
    file.rewind().map_err(reason)?;
    file.read_exact(&mut header).map_err(reason)?;
    if header != *b"PK\x03\x04" {
        return Err("Expected an ordinary .exojoint ZIP".into());
    }
    let tail_len = size.min(65557) as usize;
    let mut tail = vec![0u8; tail_len];
    file.seek(SeekFrom::End(-(tail_len as i64)))
        .map_err(reason)?;
    file.read_exact(&mut tail).map_err(reason)?;
    let get16 = |buf: &[u8], at: usize| u16::from_le_bytes(buf[at..at + 2].try_into().unwrap());
    let get32 = |buf: &[u8], at: usize| u32::from_le_bytes(buf[at..at + 4].try_into().unwrap());
    let offset = (0..=tail.len() - 22)
        .rev()
        .find(|i| {
            tail[*i..*i + 4] == *b"PK\x05\x06"
                && *i + 22 + get16(&tail, *i + 20) as usize == tail.len()
        })
        .ok_or("Missing ZIP central directory")?;
    let e = &tail[offset..];
    let count = get16(e, 10) as usize;
    let cd_size = get32(e, 12) as u64;
    let cd_pos = get32(e, 16) as u64;
    if get16(e, 4) != 0
        || get16(e, 6) != 0
        || get16(e, 8) as usize != count
        || count == 0
        || count > MAX_ENTRIES
        || cd_size == 0
        || cd_size > 512 * 1024
        || cd_pos == u32::MAX as u64
        || cd_pos + cd_size != size - tail_len as u64 + offset as u64
    {
        return Err("Invalid/excessive ZIP central directory; ZIP64 and multi-disk packages are not supported".into());
    }
    file.rewind().map_err(reason)?;
    Ok(count)
}
fn member_name(path: &str) -> bool {
    if matches!(path, MANIFEST | "thumbnail.webp" | "thumbnail.png") {
        return true;
    }
    path.strip_prefix("parts/")
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(id, ext)| story_assets::slug(id) && matches!(ext, "png" | "webp"))
}
fn index(
    archive: &mut zip::ZipArchive<fs::File>,
    count: usize,
) -> Result<BTreeMap<String, u64>, String> {
    if archive.len() != count || count > MAX_ENTRIES {
        return Err("ZIP entry count mismatch".into());
    }
    let mut entries = BTreeMap::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let z = archive
            .by_index(i)
            .map_err(|_| "Invalid or encrypted ZIP member")?;
        let path = z.name().to_owned();
        let limit = if path == MANIFEST {
            MAX_MANIFEST
        } else if path.starts_with("thumbnail.") {
            MAX_THUMB
        } else {
            MAX_PART
        };
        if !member_name(&path)
            || z.is_dir()
            || z.unix_mode()
                .is_some_and(|mode| mode & 0o170000 != 0 && mode & 0o170000 != 0o100000)
            || !matches!(
                z.compression(),
                zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
            )
            || !(1..=limit).contains(&z.size())
            || entries.insert(path, z.size()).is_some()
        {
            return Err("Unsafe, duplicate, unexpected or oversized .exojoint ZIP member".into());
        }
        total = total
            .checked_add(z.size())
            .ok_or("ZIP expanded size overflow")?;
        if total > MAX_UNPACKED {
            return Err("ZIP expanded content exceeds 32 MiB".into());
        }
    }
    Ok(entries)
}
fn read_member(
    archive: &mut zip::ZipArchive<fs::File>,
    entries: &BTreeMap<String, u64>,
    name: &str,
) -> Result<Vec<u8>, String> {
    let size = *entries.get(name).ok_or("Missing declared ZIP member")?;
    let mut item = archive.by_name(name).map_err(reason)?;
    if item.size() != size {
        return Err("ZIP member size mismatch".into());
    }
    let mut data = Vec::new();
    item.by_ref()
        .take(size + 1)
        .read_to_end(&mut data)
        .map_err(reason)?;
    if data.len() as u64 != size {
        return Err("ZIP member truncated or oversized".into());
    }
    Ok(data)
}
fn validate_image(data: &[u8], path: &str, size: [u32; 2], hash: &str) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(data)) != hash {
        return Err(format!("SHA-256 mismatch for {path}"));
    }
    let format = if path.ends_with(".webp") {
        image::ImageFormat::WebP
    } else {
        image::ImageFormat::Png
    };
    if image::guess_format(data).ok() != Some(format) {
        return Err(format!("Image encoding mismatch for {path}"));
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits.clone());
    let actual = reader
        .into_dimensions()
        .map_err(|_| "Invalid cutout image dimensions")?;
    if actual != (size[0], size[1]) {
        return Err(format!(
            "Image dimensions do not match declared crop for {path}"
        ));
    }
    if format == image::ImageFormat::WebP {
        if image::codecs::webp::WebPDecoder::new(Cursor::new(data))
            .map_err(reason)?
            .has_animation()
        {
            return Err("Animated WebP is not a static cutout part".into());
        }
    } else if image::codecs::png::PngDecoder::new(Cursor::new(data))
        .map_err(reason)?
        .is_apng()
        .map_err(reason)?
    {
        return Err("Animated PNG is not a static cutout part".into());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(data), format);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|_| "Cutout image failed native decoder limits")?;
    if (img.width(), img.height()) != actual {
        return Err("Decoded image dimensions changed".into());
    }
    Ok(())
}
struct Package {
    archive: zip::ZipArchive<fs::File>,
    entries: BTreeMap<String, u64>,
    manifest: Manifest,
    root: String,
    bytes: u64,
    sha256: String,
}
impl Package {
    fn read(mut file: fs::File, contents: bool) -> Result<Self, String> {
        let bytes = file_size(&file)?;
        let count = preflight(&mut file, bytes)?;
        let sha256 = if contents {
            sha_file(&mut file, bytes)?
        } else {
            String::new()
        };
        let mut archive = zip::ZipArchive::new(file).map_err(|_| "Invalid .exojoint ZIP")?;
        let entries = index(&mut archive, count)?;
        let manifest: Manifest =
            serde_json::from_slice(&read_member(&mut archive, &entries, MANIFEST)?)
                .map_err(|e| format!("Invalid .exojoint manifest: {e}"))?;
        let root = manifest.check()?;
        let expected: BTreeSet<&str> = std::iter::once(MANIFEST)
            .chain(manifest.parts.iter().map(|p| p.file.as_str()))
            .chain(manifest.thumbnail.iter().map(|t| t.file.as_str()))
            .collect();
        if expected != entries.keys().map(String::as_str).collect() {
            return Err("ZIP contents do not match the manifest exactly".into());
        }
        if contents {
            // Decode one real image at a time; do not retain every raster.
            for p in &manifest.parts {
                let data = read_member(&mut archive, &entries, &p.file)?;
                validate_image(&data, &p.file, p.dimensions(), &p.sha256)?;
            }
            if let Some(t) = &manifest.thumbnail {
                let data = read_member(&mut archive, &entries, &t.file)?;
                validate_image(&data, &t.file, t.size, &t.sha256)?;
            }
        }
        Ok(Self {
            archive,
            entries,
            manifest,
            root,
            bytes,
            sha256,
        })
    }
    fn metadata(&self, validated: bool) -> Value {
        let yes = self.manifest.kind == Kind::Rig2d;
        json!({"valid":validated,"packageBytes":self.bytes,"sha256":if validated{json!(self.sha256)}else{Value::Null},
            "manifest":self.manifest,"rootJoint":self.root,"partCount":self.manifest.parts.len(),"poseCount":self.manifest.poses.len(),
            "compileSupported":yes,"reason":if yes{"Rigid cutout hierarchy; native independent layers and parent transforms, not skinning or IK."}else{"Reference-only artwork. Segment real body parts and declare at least two connected joint layers before compiling."}})
    }
}
fn saved_path(id: &str, create: bool) -> Result<PathBuf, String> {
    let key = slug(id)?;
    let root = story_assets::story_root()?;
    let dir = story_assets::target(&root, id, create)?;
    story_assets::real_dir(&dir, false)?;
    Ok(dir.join(format!("{key}.exojoint")))
}
fn snapshot_saved(id: &str) -> Result<fs::File, String> {
    let path = saved_path(id, false)?;
    let meta = path
        .symlink_metadata()
        .map_err(|_| "Saved .exojoint not found")?;
    if !meta.is_file() || meta.len() > MAX_ZIP {
        return Err("Invalid saved .exojoint file".into());
    }
    let mut input = fs::File::open(path).map_err(reason)?;
    let n = file_size(&input)?;
    let mut out = tempfile::tempfile().map_err(reason)?;
    let got = std::io::copy(&mut (&mut input).take(n + 1), &mut out).map_err(reason)?;
    if got != n {
        return Err("Saved package changed during reading".into());
    }
    out.rewind().map_err(reason)?;
    Ok(out)
}
fn open(a: &Value) -> Result<Package, String> {
    let count = ["upload_id", "data_base64", "saved_id"]
        .iter()
        .filter(|k| a.get(**k).is_some())
        .count();
    if count != 1 {
        return Err("Choose exactly one upload_id, data_base64 or saved_id".into());
    }
    let file = if let Some(id) = a["upload_id"].as_str() {
        transfer::exojoint_upload(id, MAX_ZIP)?
    } else if let Some(id) = a["saved_id"].as_str() {
        snapshot_saved(id)?
    } else {
        let text = a["data_base64"]
            .as_str()
            .ok_or("Expected bounded base64 .exojoint bytes")?;
        if text.is_empty() || text.len() as u64 > MAX_ZIP.div_ceil(3) * 4 {
            return Err("Inline .exojoint exceeds 32 MiB".into());
        }
        let mut output = tempfile::tempfile().map_err(reason)?;
        let mut decoder = base64::read::DecoderReader::new(text.as_bytes(), &STANDARD);
        let count = std::io::copy(&mut decoder.by_ref().take(MAX_ZIP + 1), &mut output)
            .map_err(|_| "Invalid .exojoint base64")?;
        if !(22..=MAX_ZIP).contains(&count) {
            return Err("Invalid inline package size".into());
        }
        output.rewind().map_err(reason)?;
        output
    };
    let p = Package::read(file, true)?;
    if a["saved_id"].as_str().is_some_and(|id| id != p.manifest.id) {
        return Err("Saved .exojoint ID does not match its manifest".into());
    }
    Ok(p)
}
fn stage_copy(
    mut input: fs::File,
    dir: &Path,
    bytes: u64,
    hash: &str,
) -> Result<tempfile::NamedTempFile, String> {
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(reason)?;
    input.rewind().map_err(reason)?;
    let count = std::io::copy(&mut input.take(bytes + 1), temp.as_file_mut()).map_err(reason)?;
    if count != bytes || sha_file(temp.as_file_mut(), bytes)? != hash {
        return Err("Package changed during save".into());
    }
    temp.as_file().sync_all().map_err(reason)?;
    Ok(temp)
}
fn copy_package(
    input: fs::File,
    dir: &Path,
    filename: &str,
    bytes: u64,
    hash: &str,
) -> Result<(), String> {
    stage_copy(input, dir, bytes, hash)?
        .persist_noclobber(dir.join(filename))
        .map_err(|_| "A saved package already exists at this ID")?;
    #[cfg(unix)]
    let _ = fs::File::open(dir).and_then(|f| f.sync_all());
    Ok(())
}
fn exact_file(path: &Path, bytes: u64, hash: &str) -> Result<bool, String> {
    let m = path.symlink_metadata().map_err(reason)?;
    if !m.is_file() {
        return Err("Invalid existing .exojoint file".into());
    }
    Ok(m.len() == bytes && sha_file(&mut fs::File::open(path).map_err(reason)?, bytes)? == hash)
}
fn upgrade_reference(
    p: Package,
    id: &str,
    key: &str,
    dir: &Path,
    target: &Path,
    expected: &str,
) -> Result<Value, String> {
    if !hex(expected) || p.manifest.kind != Kind::Rig2d {
        return Err("Only an explicit reference-only to real rig2d upgrade with exact old SHA-256 is allowed".into());
    }
    // Caller holds the same private story lock as all other package writers.
    let old = Package::read(snapshot_saved(id)?, true)?;
    if old.manifest.id != id || old.manifest.kind != Kind::ReferenceOnly || old.sha256 != expected {
        return Err("Reference upgrade rejected: exact existing reference ID/SHA required; articulated rigs cannot be overwritten".into());
    }
    let backup = format!(".reference-{}.exojoint", old.sha256);
    let old_bytes = old.bytes;
    let backup_path = dir.join(&backup);
    match backup_path.symlink_metadata() {
        Ok(_) => {
            if !exact_file(&backup_path, old_bytes, expected)? {
                return Err("Existing reference backup does not match; original retained".into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            copy_package(old.archive.into_inner(), dir, &backup, old_bytes, expected)?
        }
        Err(e) => return Err(reason(e)),
    }
    let pending = stage_copy(p.archive.into_inner(), dir, p.bytes, &p.sha256)?;
    if !exact_file(target, old_bytes, expected)? {
        return Err("Reference changed during upgrade; original backup preserved".into());
    }
    pending
        .persist(target)
        .map_err(|_| "Could not atomically upgrade reference; original retained")?;
    #[cfg(unix)]
    let _ = fs::File::open(dir).and_then(|f| f.sync_all());
    Ok(
        json!({"id":id,"saved":true,"alreadySaved":false,"upgraded":true,"file":format!("characters/{key}/{key}.exojoint"),"sha256":p.sha256,"kind":p.manifest.kind,"previousSha256":expected,
        "referenceBackup":format!("characters/{key}/{backup}")}),
    )
}
fn save(a: &Value, p: Package) -> Result<Value, String> {
    if a["expected_id"] != p.manifest.id {
        return Err("Confirm the exact validated package ID before saving".into());
    }
    let id = p.manifest.id.clone();
    let key = slug(&id)?;
    let filename = format!("{key}.exojoint");
    let root = story_assets::story_root()?;
    let _lock = story_assets::lock(&root)?;
    let dir = story_assets::target(&root, &id, true)?;
    let target = dir.join(&filename);
    match dir.symlink_metadata() {
        Ok(meta) => {
            if !meta.is_dir() {
                return Err("Invalid private character folder".into());
            }
            match target.symlink_metadata() {
                Ok(_) => {
                    if exact_file(&target, p.bytes, &p.sha256)? {
                        return Ok(
                            json!({"id":id,"saved":true,"alreadySaved":true,"upgraded":false,"file":format!("characters/{key}/{filename}"),"sha256":p.sha256,"kind":p.manifest.kind}),
                        );
                    }
                    if let Some(expected) = a["replace_reference_sha256"].as_str() {
                        return upgrade_reference(p, &id, key, &dir, &target, expected);
                    }
                    return Err("A different .exojoint already uses this ID. To upgrade a saved reference-only package, validate it and explicitly supply replace_reference_sha256; otherwise choose a new ID.".into());
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if a.get("replace_reference_sha256").is_some() {
                        return Err("No saved reference exists to upgrade".into());
                    }
                }
                Err(e) => return Err(reason(e)),
            }
            copy_package(p.archive.into_inner(), &dir, &filename, p.bytes, &p.sha256)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if a.get("replace_reference_sha256").is_some() {
                return Err("No saved reference exists to upgrade".into());
            }
            let parent = dir
                .parent()
                .ok_or("Invalid private character destination")?;
            if fs::read_dir(parent)
                .map_err(reason)?
                .flatten()
                .filter(|e| {
                    e.file_type().is_ok_and(|t| t.is_dir())
                        && e.file_name().to_str().is_some_and(story_assets::slug)
                })
                .take(MAX_SAVED)
                .count()
                >= MAX_SAVED
            {
                return Err("Private character catalog limit reached".into());
            }
            let stage = tempfile::Builder::new()
                .prefix(".exojoint-stage-")
                .tempdir_in(parent)
                .map_err(reason)?;
            copy_package(
                p.archive.into_inner(),
                stage.path(),
                &filename,
                p.bytes,
                &p.sha256,
            )?;
            fs::rename(stage.path(), &dir).map_err(reason)?;
            #[cfg(unix)]
            let _ = fs::File::open(parent).and_then(|f| f.sync_all());
        }
        Err(e) => return Err(reason(e)),
    }
    Ok(
        json!({"id":id,"saved":true,"alreadySaved":false,"upgraded":false,"file":format!("characters/{key}/{filename}"),"sha256":p.sha256,"kind":p.manifest.kind}),
    )
}
fn list(a: &Value) -> Result<Value, String> {
    let root = story_assets::story_root()?;
    let cat = root.join("characters");
    story_assets::real_dir(&cat, true)?;
    let q = a["query"].as_str().unwrap_or("").to_lowercase();
    if q.len() > 256 {
        return Err("Search query too long".into());
    }
    let mut rows = Vec::new();
    let mut invalid = 0;
    for item in fs::read_dir(cat)
        .map_err(reason)?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .take(MAX_SAVED * 2)
    {
        let key = item.file_name();
        let Some(key) = key.to_str().filter(|s| story_assets::slug(s)) else {
            continue;
        };
        let path = item.path().join(format!("{key}.exojoint"));
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_ZIP)
        {
            continue;
        }
        match fs::File::open(path)
            .map_err(reason)
            .and_then(|file| Package::read(file, false))
        {
            Ok(p) if p.manifest.id == format!("character/{key}") => {
                if !q.is_empty()
                    && !format!("{} {}", p.manifest.id, p.manifest.name)
                        .to_lowercase()
                        .contains(&q)
                {
                    continue;
                }
                rows.push(json!({"id":p.manifest.id,"name":p.manifest.name,"kind":p.manifest.kind,"sourceSize":p.manifest.source_size,
                    "partCount":p.manifest.parts.len(),"poseCount":p.manifest.poses.len(),"bytes":p.bytes,
                    "compileSupported":p.manifest.kind==Kind::Rig2d,"contentVerified":false,"thumbnail":p.manifest.thumbnail.is_some()}));
            }
            _ => invalid += 1,
        }
    }
    rows.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let count = rows.len();
    let offset = a["offset"].as_u64().unwrap_or(0).min(count as u64) as usize;
    let selected = rows
        .into_iter()
        .skip(offset)
        .take(a["limit"].as_u64().unwrap_or(64).clamp(1, 256) as usize)
        .collect::<Vec<_>>();
    Ok(
        json!({"packages":selected,"count":count,"offset":offset,"returned":selected.len(),"invalid":invalid,"guidance":"Metadata discovery only. exojoint_validate verifies selected image hashes and pixels before compilation."}),
    )
}

#[derive(Clone, Copy)]
struct Placement {
    position: [f32; 2],
    scale: [f32; 2],
    pivot_px: [f32; 2],
}
fn placement(
    m: &Manifest,
    p: &Part,
    canvas: [u32; 2],
    center: [f64; 2],
    fit: f64,
) -> Result<Placement, String> {
    let [x, y, r, b] = p.source_rect.map(f64::from);
    let [w, h] = canvas.map(f64::from);
    let x = (x + r) / 2.;
    let y = (y + b) / 2.;
    let [sw, sh] = m.source_size.map(f64::from);
    let d = p.dimensions().map(f64::from);
    let position = [
        center[0] + (x - sw / 2.) * fit / w,
        center[1] + (y - sh / 2.) * fit / h,
    ];
    let scale = [d[0] * fit / w, d[1] * fit / h];
    let pivot_px = [(p.pivot[0] - x) * fit, (p.pivot[1] - y) * fit];
    if !position.iter().all(|v| bounds(*v, -8., 8.))
        || !scale.iter().all(|v| bounds(*v, 0.001, 50.))
        || !pivot_px.iter().all(|v| bounds(*v, -16384., 16384.))
    {
        return Err("Cutout placement exceeds native layer size or pivot limits; adjust compilation scale/canvas".into());
    }
    Ok(Placement {
        position: position.map(|v| v as f32),
        scale: scale.map(|v| v as f32),
        pivot_px: pivot_px.map(|v| v as f32),
    })
}
fn add_layer(
    s: &mut EditorState,
    p: &Part,
    data: Vec<u8>,
    placement: Placement,
    start: u64,
    end: u64,
) -> Result<String, String> {
    // Use the same native media type and source decoder as ordinary imports,
    // but avoid creating temporary preview textures/undo snapshots per part.
    let asset = crate::media::Asset::read(&p.id, data)?;
    if asset.duration_ms.is_some() || [asset.width, asset.height] != p.dimensions() {
        return Err("Native asset dimensions changed".into());
    }
    let start_sec = start as f32 / s.fps();
    let end_sec = end as f32 / s.fps();
    let mut layer = Layer::new(
        p.id.clone(),
        LayerKind::Media,
        "media",
        LayerKind::Media.timeline_color(),
        start_sec,
        end_sec,
    );
    layer.start_sec = start_sec;
    layer.end_sec = end_sec;
    layer.position = placement.position;
    layer.scale = placement.scale;
    let id = layer.id.clone();
    let media = s
        .project
        .media
        .iter()
        .find(|m| m.kind == MediaKind::Image && m.uri == asset.uri)
        .cloned()
        .unwrap_or_else(|| {
            let media = MediaRef {
                id: state::unique_id("media"),
                uri: asset.uri.clone(),
                kind: MediaKind::Image,
                duration_ms: None,
                width: Some(asset.width),
                height: Some(asset.height),
                checksum_sha256: None,
            };
            s.project.media.push(media.clone());
            media
        });
    layer.source = Some(media.uri.clone());
    s.project.tracks.push(Track {
        id: id.clone(),
        name: p.id.clone(),
        kind: TrackKind::Video,
        muted: false,
        hidden: false,
        clips: vec![Clip {
            id: state::unique_id("clip"),
            media_id: media.id,
            start_frame: start,
            duration_frames: end - start,
            source_in_ms: 0,
            source_out_ms: None,
            playback_speed: Rational::ONE,
            reverse: false,
            effects: vec![],
            keyframes: Default::default(),
        }],
    });
    s.layers.insert(0, layer);
    Ok(id)
}
fn target_frame(frame: u32, pose_fps: u32, fps: FrameRate) -> Result<u64, String> {
    let den = u128::from(pose_fps) * u128::from(fps.denominator);
    if den == 0 {
        return Err("Invalid target frame rate".into());
    }
    let num = u128::from(frame) * u128::from(fps.numerator);
    u64::try_from((num + den / 2) / den).map_err(|_| "Pose timing overflow".into())
}
fn key_pose(j: &JointPose, p: Placement, fit: f64, canvas: [u32; 2]) -> Result<Value, String> {
    let mut out = json!({"joint":j.id});
    if let Some(rotation) = j.rotation {
        out["rotation"] = json!(rotation);
    }
    if let Some(offset) = j.offset_px {
        let pos = [
            f64::from(p.position[0]) + offset[0] * fit / f64::from(canvas[0]),
            f64::from(p.position[1]) + offset[1] * fit / f64::from(canvas[1]),
        ];
        if !pos.iter().all(|v| bounds(*v, -8., 8.)) {
            return Err("Pose translation exceeds native normalized position limits".into());
        }
        out["position"] = json!(pos);
    }
    if let Some(factor) = j.scale {
        let scale = [
            f64::from(p.scale[0]) * factor[0],
            f64::from(p.scale[1]) * factor[1],
        ];
        if !scale.iter().all(|v| bounds(*v, 0.001, 50.)) {
            return Err("Pose scale exceeds native layer limits".into());
        }
        out["scale"] = json!(scale);
    }
    Ok(out)
}
fn check_project(s: &mut EditorState, duration: u64) -> Result<(), String> {
    s.sync_project()?;
    if s.project.duration_frames != duration {
        // Source clips and keyframes are expressly bounded to the original
        // project interval; avoid a float-derived extra frame on sync.
        s.project.duration_frames = duration;
    }
    s.project
        .validate()
        .map_err(|e| format!("Invalid compiled project: {e:?}"))?;
    struct Count(u64);
    impl Write for Count {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0 = self
                .0
                .checked_add(data.len() as u64)
                .ok_or_else(|| std::io::Error::other("Project too large"))?;
            if self.0 > PROJECT_BYTES {
                return Err(std::io::Error::other(
                    "Compiled project exceeds 64 MiB editable project limit",
                ));
            }
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer_pretty(Count(0), &s.project).map_err(reason)
}
fn assemble(s: &mut EditorState, a: &Value, mut p: Package) -> Result<Value, String> {
    if p.manifest.kind == Kind::ReferenceOnly {
        return Err("Reference-only .exojoint cannot compile into an articulated rig. Segment true body parts and provide a connected rig2d manifest; use the original portrait as a normal media layer until then.".into());
    }
    let duration = s.project.duration_frames;
    let canvas = [s.project.width, s.project.height];
    let start = a["start_frame"]
        .as_u64()
        .unwrap_or_else(|| s.frame(s.playhead_sec).max(0) as u64);
    let end = a["end_frame"].as_u64().unwrap_or(duration);
    if start >= end || end > duration {
        return Err("Require start_frame < end_frame <= exact project duration".into());
    }
    let center: [f64; 2] = a
        .get("center")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "Invalid assembly center")?
        .unwrap_or([0.5, 0.5]);
    let multiplier = a["scale"].as_f64().unwrap_or(1.);
    if !center.iter().all(|v| bounds(*v, -8., 8.)) || !bounds(multiplier, 0.05, 4.) {
        return Err("Invalid assembly center or fit scale".into());
    }
    let fit = (f64::from(canvas[0]) / f64::from(p.manifest.source_size[0]))
        .min(f64::from(canvas[1]) / f64::from(p.manifest.source_size[1]))
        * multiplier;
    let mut placements = BTreeMap::new();
    for part in &p.manifest.parts {
        placements.insert(
            part.id.clone(),
            placement(&p.manifest, part, canvas, center, fit)?,
        );
    }
    let mut pose_frames = Vec::new();
    if let Some(fps) = p.manifest.pose_fps {
        let mut last = None;
        for key in &p.manifest.poses {
            let at = start
                .checked_add(target_frame(key.frame, fps, s.project.frame_rate)?)
                .ok_or("Pose frame overflow")?;
            if at >= end || last.is_some_and(|f| at <= f) {
                return Err("Package keys overlap or fall outside target frame span; adjust FPS or timeline duration".into());
            }
            let mut joints = Vec::new();
            for j in &key.joints {
                joints.push(key_pose(j, placements[&j.id], fit, canvas)?);
            }
            pose_frames.push((at, key.easing, joints));
            last = Some(at);
        }
    }
    // New ordinary media layers are all siblings at the top of the timeline.
    // Adding bottom-to-top preserves the manifest draw order exactly.
    s.set_group_path(vec![]);
    let mut parts = p.manifest.parts.clone();
    parts.sort_by_key(|part| part.z_order);
    let mut ids = BTreeMap::new();
    for part in &parts {
        let data = read_member(&mut p.archive, &p.entries, &part.file)?;
        let id = add_layer(s, part, data, placements[&part.id], start, end)?;
        ids.insert(part.id.clone(), id);
    }
    let root = ids.get(&p.root).ok_or("Missing root layer")?.clone();
    let joints=parts.iter().filter_map(|part|part.parent.as_ref().map(|parent|{
        json!({"joint":part.id,"layer_id":ids[&part.id],"parent":parent,"pivot_px":placements[&part.id].pivot_px})
    })).collect::<Vec<_>>();
    rig2d::create(
        s,
        &json!({"name":p.manifest.name,"root_layer_id":root,"root_joint":p.root,"root_pivot_px":placements[&p.root].pivot_px,"joints":joints}),
    )?;
    for (frame, easing, joints) in pose_frames {
        rig2d::pose(
            s,
            &json!({"rig_id":root,"frame":frame,"easing":easing,"joints":joints}),
        )?;
    }
    check_project(s, duration)?;
    let mut out = rig2d::describe(s, &root, Some(start))?;
    out["package_id"] = json!(p.manifest.id);
    out["package_sha256"] = json!(p.sha256);
    out["part_count"] = json!(parts.len());
    out["pose_count"] = json!(p.manifest.poses.len());
    out["start_frame"] = json!(start);
    out["end_frame"] = json!(end);
    Ok(out)
}

/// Validated package selected through the private template shelf. Temporary
/// anonymous archive; the worker verifies the manifest, image hashes, and
/// decoded dimensions without touching the open editor.
pub(crate) struct PreparedRig(Package);
pub(crate) fn prepare_rig(file: fs::File) -> Result<PreparedRig, String> {
    let package = Package::read(file, true)?;
    if package.manifest.kind == Kind::ReferenceOnly {
        return Err("This package contains only a reference image, not an editable rig".into());
    }
    Ok(PreparedRig(package))
}
pub(crate) fn add_prepared_rig(s: &mut EditorState, prepared: PreparedRig) -> Result<String, String> {
    if s.studio.is_some() {
        return Err("Add a 2D rig on the main timeline, not inside a 3D scene".into());
    }
    // Match the MCP compiler's byte/timing limits, preserving the current
    // editor and undo stack if any part or pose fails validation.
    s.sync_project()?;
    workspace::embedded_only(&s.project)?;
    let mut temp = workspace::editor(s.project.clone())?;
    let frame = (s.frame(s.playhead_sec).max(0) as u64).min(temp.project.duration_frames.saturating_sub(1));
    let out = assemble(&mut temp, &json!({"start_frame":frame,"scale":0.6}), prepared.0)?;
    let rig = out["rig_id"].as_str().ok_or("Missing compiled rig")?.to_owned();
    s.record_history();
    s.project = temp.project;
    s.layers = temp.layers;
    s.set_group_path(vec![]);
    s.select_layer(Some(rig.clone()));
    Ok(rig)
}
fn compile(a: &Value, p: Package) -> Result<Value, String> {
    // Package validation is off the document lock; only compare-and-commit
    // touches the shared project. A guarded request cannot create a project.
    let (project, revision) = snapshot(|| checked_active_project(a))?;
    if a["revision"].as_str().is_some_and(|r| r != revision) {
        return Err("Active project changed. Refresh project ID and revision".into());
    }
    workspace::embedded_only(&project)?;
    let mut s = workspace::editor(project)?;
    let mut out = assemble(&mut s, a, p)?;
    let committed = a["validate_only"] != true;
    out["committed"] = json!(committed);
    out["revision"] = json!(revision);
    if committed {
        let _guard = session_lock()?;
        if live::document() != revision {
            return Err(
                "Active project changed during .exojoint compilation; no layers were saved".into(),
            );
        }
        workspace::save(s)?;
        out["revision"] = json!(live::document());
    }
    Ok(out)
}
pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        "exojoint_schema_get"
            | "exojoint_validate"
            | "exojoint_compile"
            | "exojoint_save"
            | "exojoint_list"
    )
}
pub(super) fn tools() -> Vec<Value> {
    use catalog::tool;
    let text = json!({"type":"string","minLength":1});
    let source = json!({"upload_id":text,"data_base64":text,"saved_id":text});
    let mut compile = source.clone();
    compile["project_id"] = text.clone();
    compile["revision"] = text.clone();
    compile["start_frame"] = json!({"type":"integer","minimum":0,"maximum":2147483647});
    compile["end_frame"] = json!({"type":"integer","minimum":1,"maximum":2147483647});
    compile["center"] = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":-8,"maximum":8}});
    compile["scale"] = json!({"type":"number","minimum":0.05,"maximum":4});
    compile["validate_only"] = json!({"type":"boolean"});
    let save = json!({"expected_id":text,"upload_id":text,"data_base64":text,"replace_reference_sha256":{"type":"string","minLength":64,"maxLength":64}});
    vec![
        tool("exojoint_schema_get","Read the exact portable version-one .exojoint ZIP manifest schema, limits and native compiler workflow. No executable code or flattened fake rigs.",&[],json!({})),
        tool("exojoint_validate","Validate one completed .exojoint upload_id, inline data_base64 or private saved_id, including all hashes, static image pixels, crop bounds, pivots and joint hierarchy. A reference-only file is valid data but not compilable.",&[],source),
        tool("exojoint_compile","Compile one validated declarative .exojoint into real independent native 2D image layers and rigid named joints in the exact existing project. Optional validate_only performs the full temporary native assembly without saving. Rejects reference-only files. No network or project creation.",&["project_id"],compile),
        tool("exojoint_save","Save one validated selected .exojoint package immutably to the private character folder. Confirm expected_id from validation; exact same bytes are idempotent. Explicit replace_reference_sha256 upgrades only an exact existing reference-only package to a real rig2d package of the same ID, preserving the original reference ZIP. Existing rigs are immutable.",&["expected_id"],save),
        tool("exojoint_list","List metadata of private saved .exojoint packages, including honest reference-only status. Metadata discovery does not decode every image; validate/compile checks selected package.",&[],json!({"query":{"type":"string"},"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":256}})),
    ]
}
pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    match name {
        "exojoint_schema_get" => Ok(
            json!({"format":"ExoJoint","extension":".exojoint","mime":"application/vnd.exomotion.exojoint+zip","schema":serde_json::from_str::<Value>(include_str!("../../../docs/exojoint.schema.json")).map_err(reason)?,
            "limits":{"zipBytes":MAX_ZIP,"expandedBytes":MAX_UNPACKED,"partBytes":MAX_PART,"manifestBytes":MAX_MANIFEST,"thumbnailBytes":MAX_THUMB,"parts":MAX_PARTS,"partSide":4096,"totalPartPixels":MAX_PIXELS,"poseFrames":MAX_KEYS},
            "guidance":"Read skill_read exojoint. Use real segmented part WebPs/PNGs; reference-only portraits cannot compile. Upload selected package via media_upload, validate, then compile into exact project. Save by expected_id for future reuse."}),
        ),
        "exojoint_validate" => Ok(open(a)?.metadata(true)),
        "exojoint_compile" => compile(a, open(a)?),
        "exojoint_save" => save(a, open(a)?),
        "exojoint_list" => list(a),
        _ => Err("Unknown .exojoint action".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    fn png(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
        let mut c = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(w, h, image::Rgba(color)))
            .write_to(&mut c, image::ImageFormat::Png)
            .unwrap();
        c.into_inner()
    }
    fn part(
        id: &str,
        parent: Option<&str>,
        z: u32,
        rect: [u32; 4],
        pivot: [f64; 2],
        data: &[u8],
    ) -> Part {
        Part {
            id: id.into(),
            parent: parent.map(str::to_owned),
            z_order: z,
            file: format!("parts/{id}.png"),
            source_rect: rect,
            pivot,
            sha256: format!("{:x}", Sha256::digest(data)),
        }
    }
    fn fixture() -> (Manifest, BTreeMap<String, Vec<u8>>) {
        let torso = png(30, 70, [60, 140, 180, 255]);
        let upper = png(34, 21, [190, 110, 80, 255]);
        let hand = png(21, 17, [220, 170, 100, 255]);
        let parts = vec![
            part("torso", None, 0, [45, 30, 75, 100], [60., 80.], &torso),
            part(
                "arm",
                Some("torso"),
                1,
                [66, 38, 100, 59],
                [70., 48.],
                &upper,
            ),
            part("hand", Some("arm"), 2, [90, 39, 111, 56], [95., 48.], &hand),
        ];
        let files = BTreeMap::from([
            ("parts/torso.png".into(), torso),
            ("parts/arm.png".into(), upper),
            ("parts/hand.png".into(), hand),
        ]);
        let manifest = Manifest {
            schema_version: 1,
            kind: Kind::Rig2d,
            id: "character/test-rig".into(),
            name: "Test rig".into(),
            source_size: [120, 160],
            parts,
            thumbnail: None,
            pose_fps: Some(24),
            poses: vec![
                PoseKey {
                    frame: 0,
                    easing: Easing::Linear,
                    joints: vec![JointPose {
                        id: "arm".into(),
                        rotation: Some(0.),
                        offset_px: None,
                        scale: None,
                    }],
                },
                PoseKey {
                    frame: 24,
                    easing: Easing::EaseInOut,
                    joints: vec![JointPose {
                        id: "arm".into(),
                        rotation: Some(-40.),
                        offset_px: None,
                        scale: None,
                    }],
                },
            ],
        };
        (manifest, files)
    }
    fn reference() -> (Manifest, BTreeMap<String, Vec<u8>>) {
        let data = png(80, 120, [80, 140, 180, 255]);
        let m = Manifest {
            schema_version: 1,
            kind: Kind::ReferenceOnly,
            id: "character/reference-test".into(),
            name: "Reference portrait".into(),
            source_size: [80, 120],
            parts: vec![part(
                "reference",
                None,
                0,
                [0, 0, 80, 120],
                [40., 60.],
                &data,
            )],
            thumbnail: None,
            pose_fps: None,
            poses: vec![],
        };
        (m, BTreeMap::from([("parts/reference.png".into(), data)]))
    }
    fn zip(m: &Manifest, files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(&serde_json::to_vec(m).unwrap()).unwrap();
        for (name, data) in files {
            zip.start_file(name, options).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    fn parse(bytes: &[u8]) -> Result<Package, String> {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(bytes).unwrap();
        f.rewind().unwrap();
        Package::read(f, true)
    }
    fn result(n: &str, a: Value) -> Value {
        crate::server::test_mcp(n, a)
    }
    fn call(n: &str, a: Value) -> Value {
        let r = result(n, a);
        assert_eq!(r["isError"], false, "{n}: {r}");
        r["structuredContent"].clone()
    }
    fn fail(n: &str, a: Value) -> String {
        let r = result(n, a);
        assert_eq!(r["isError"], true, "{n}: {r}");
        r["content"][0]["text"].as_str().unwrap_or("").into()
    }
    fn preview(p: &Value, frame: u64) -> Vec<u8> {
        let r = result(
            "project_preview",
            json!({"project_id":p,"frame":frame,"max_size":720}),
        );
        assert_eq!(r["isError"], false, "{r}");
        STANDARD
            .decode(
                r["content"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|x| x["type"] == "image")
                    .unwrap()["data"]
                    .as_str()
                    .unwrap(),
            )
            .unwrap()
    }
    fn upload(name: &str, bytes: &[u8]) -> String {
        let mut id = String::new();
        let mut offset = 0;
        for chunk in bytes.chunks(transfer::CHUNK) {
            let a = if offset == 0 {
                json!({"name":name,"mime":"application/vnd.exomotion.exojoint+zip","bytes":bytes.len(),"offset":0,"data_base64":STANDARD.encode(chunk)})
            } else {
                json!({"upload_id":id,"offset":offset,"data_base64":STANDARD.encode(chunk)})
            };
            let r = call("media_upload", a);
            id = r["upload_id"].as_str().unwrap().to_owned();
            offset += chunk.len();
            assert_eq!(r["next_offset"], offset);
        }
        id
    }
    #[test]
    fn package_rejects_bad_paths_hashes_crops_cycles_and_limits() {
        let (m, files) = fixture();
        assert!(parse(&zip(&m, &files)).is_ok());
        let mut bad = m.clone();
        bad.parts[1].sha256 = "f".repeat(64);
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut bad = m.clone();
        bad.parts[1].source_rect[2] -= 1;
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut bad = m.clone();
        bad.parts[1].parent = Some("hand".into());
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut bad = m.clone();
        bad.parts[1].z_order = 0;
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut bad = m.clone();
        bad.parts[1].id = "torso".into();
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut bad = m.clone();
        bad.parts[1].pivot = [110., 0.];
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut bad = m.clone();
        bad.parts[1].file = "../arm.png".into();
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut more = files.clone();
        more.insert("../escaped.png".into(), png(1, 1, [0, 0, 0, 255]));
        assert!(parse(&zip(&m, &more)).is_err());
        let mut more = files.clone();
        more.insert("parts/extra.png".into(), png(1, 1, [0, 0, 0, 255]));
        assert!(parse(&zip(&m, &more)).is_err());
        let mut more = files.clone();
        more.insert("parts/extra.png".into(), vec![0; MAX_PART as usize + 1]);
        assert!(parse(&zip(&m, &more)).is_err());
        let mut bad = m.clone();
        bad.poses[0].joints[0].rotation = None;
        bad.poses[0].joints[0].scale = Some([1., 1.]);
        assert!(parse(&zip(&bad, &files)).is_err());
        let mut too_many = zip(&m, &files);
        let end = too_many.len() - 22;
        too_many[end + 8..end + 12].fill(255);
        assert!(parse(&too_many).is_err());
        let (r, f) = reference();
        assert_eq!(
            parse(&zip(&r, &f)).unwrap().manifest.kind,
            Kind::ReferenceOnly
        );
        let mut bad = r.clone();
        bad.parts[0].source_rect[2] -= 1;
        assert!(parse(&zip(&bad, &f)).is_err());
    }
    #[test]
    fn native_shelf_rig_inserts_as_one_undoable_operation() {
        let (m, files) = fixture();
        let mut project = Project::new("shelf-rig","Rig shelf",240,320,FrameRate { numerator:24, denominator:1 });
        project.duration_frames = 72;
        let mut state = workspace::editor(project).unwrap();
        let before = state.layers.len();
        let rig = add_prepared_rig(&mut state, PreparedRig(parse(&zip(&m,&files)).unwrap())).unwrap();
        assert_eq!(state.layers.len(), before + 3);
        assert_eq!(rig2d::describe(&state,&rig,Some(0)).unwrap()["joint_count"],3);
        assert_eq!(state.selected_layer.as_deref(), Some(rig.as_str()));
        state.undo();
        assert_eq!(state.layers.len(),before);
        state.redo();
        assert_eq!(state.layers.len(),before+3);
        let mut short=workspace::editor(Project::new("short-rig","Too short",240,320,FrameRate{numerator:24,denominator:1})).unwrap();
        short.duration_sec=0.25;
        let before=short.layers.len();
        assert!(add_prepared_rig(&mut short,PreparedRig(parse(&zip(&m,&files)).unwrap())).is_err());
        assert_eq!(short.layers.len(),before);
    }

    #[test]
    fn native_compiler_validates_saves_reuses_and_rejects_reference_only() {
        crate::server::with_temporary_library(|| {
            let (m, files) = fixture();
            let bytes = zip(&m, &files);
            let id = "character/test-rig";
            let p = call(
                "project_create",
                json!({"title":"Rig compile","width":240,"height":320,"fps":24}),
            )["id"]
                .clone();
            let before = fs::read(project_path()).unwrap();
            let upload = upload("test-rig.exojoint", &bytes);
            let valid = call("exojoint_validate", json!({"upload_id":upload}));
            assert_eq!(valid["partCount"], 3);
            assert_eq!(valid["compileSupported"], true);
            let trial = call(
                "exojoint_compile",
                json!({"project_id":p,"upload_id":upload,"start_frame":0,"end_frame":48,"validate_only":true}),
            );
            assert_eq!(trial["committed"], false);
            assert_eq!(trial["joint_count"], 3);
            assert_eq!(fs::read(project_path()).unwrap(), before);
            fail(
                "exojoint_compile",
                json!({"project_id":"other","upload_id":upload,"start_frame":0,"end_frame":48}),
            );
            fail(
                "exojoint_compile",
                json!({"project_id":p,"upload_id":upload,"revision":"stale","start_frame":0,"end_frame":48}),
            );
            fail(
                "exojoint_compile",
                json!({"project_id":p,"upload_id":upload,"start_frame":0,"end_frame":12}),
            );
            assert_eq!(fs::read(project_path()).unwrap(), before);
            fail(
                "exojoint_save",
                json!({"expected_id":"character/other","upload_id":upload}),
            );
            let media = call(
                "media_import",
                json!({"name":"Existing story art","data_url":format!("data:image/png;base64,{}",STANDARD.encode(&files["parts/torso.png"]))}),
            );
            let old = call(
                "story_asset_import",
                json!({"id":id,"name":"Prior story art","asset_id":media["asset_id"]}),
            );
            assert_eq!(old["saved"], true);
            let root = story_assets::story_root().unwrap();
            let folder = root.join("characters/test-rig");
            let old_model = fs::read(folder.join("asset.exomodel")).unwrap();
            let stored = call(
                "exojoint_save",
                json!({"expected_id":id,"upload_id":upload}),
            );
            assert_eq!(stored["saved"], true);
            assert_eq!(stored["alreadySaved"], false);
            assert_eq!(fs::read(folder.join("test-rig.exojoint")).unwrap(), bytes);
            assert_eq!(fs::read(folder.join("asset.exomodel")).unwrap(), old_model);
            assert_eq!(
                call(
                    "exojoint_save",
                    json!({"expected_id":id,"upload_id":upload})
                )["alreadySaved"],
                true
            );
            let mut other = m.clone();
            other.name = "Other".into();
            fail(
                "exojoint_save",
                json!({"expected_id":id,"data_base64":STANDARD.encode(zip(&other,&files))}),
            );
            let done = call(
                "exojoint_compile",
                json!({"project_id":p,"saved_id":id,"start_frame":0,"end_frame":48}),
            );
            assert_eq!(done["committed"], true);
            assert_eq!(done["part_count"], 3);
            let rig = done["rig_id"].clone();
            let actual = call("rig2d_get", json!({"project_id":p,"rig_id":rig,"frame":24}));
            assert_eq!(actual["joint_count"], 3);
            assert!(actual["joints"]
                .as_array()
                .unwrap()
                .iter()
                .any(|j| j["joint"] == "arm" && j["rotation"] == -40.));
            let rest = preview(&p, 0);
            let pose = preview(&p, 24);
            assert_ne!(rest, pose, "Native pose must change rendered output");
            let element = call(
                "rig2d_save",
                json!({"project_id":p,"rig_id":rig,"name":"Reusable cutout"}),
            )["id"]
                .clone();
            let p2 = call(
                "project_create",
                json!({"title":"Reuse","width":240,"height":320,"fps":24}),
            )["id"]
                .clone();
            let used = call("rig2d_add", json!({"project_id":p2,"element_id":element}));
            assert_ne!(used["rig_id"], rig);
            assert_eq!(preview(&p2, 24), pose);
            call("project_resume", json!({"project_id":p}));
            let package =
                crate::archive::zip(&checked_active_project(&json!({"project_id":p})).unwrap())
                    .unwrap();
            let reopened=call("project_archive_import",json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(package))}))["id"].clone();
            assert_eq!(
                call("rig2d_list", json!({"project_id":reopened}))["rigs"][0]["joint_count"],
                3
            );
            assert_eq!(preview(&reopened, 24), pose);
            let (r, f) = reference();
            let rb = STANDARD.encode(zip(&r, &f));
            let report = call("exojoint_validate", json!({"data_base64":rb}));
            assert_eq!(report["compileSupported"], false);
            let old = fs::read(project_path()).unwrap();
            assert!(fail(
                "exojoint_compile",
                json!({"project_id":reopened,"data_base64":rb,"validate_only":true})
            )
            .contains("Reference-only"));
            assert_eq!(fs::read(project_path()).unwrap(), old);
            assert_eq!(
                call(
                    "exojoint_save",
                    json!({"expected_id":"character/reference-test","data_base64":rb})
                )["saved"],
                true
            );
            assert_eq!(call("exojoint_list", json!({}))["count"], 2);
            let old_ref = zip(&r, &f);
            let old_hash = format!("{:x}", Sha256::digest(&old_ref));
            let mut upgraded = m.clone();
            upgraded.id = "character/reference-test".into();
            let upgraded_raw = STANDARD.encode(zip(&upgraded, &files));
            fail(
                "exojoint_save",
                json!({"expected_id":"character/reference-test","data_base64":upgraded_raw}),
            );
            fail(
                "exojoint_save",
                json!({"expected_id":"character/reference-test","data_base64":upgraded_raw,"replace_reference_sha256":"f".repeat(64)}),
            );
            let update = call(
                "exojoint_save",
                json!({"expected_id":"character/reference-test","data_base64":upgraded_raw,"replace_reference_sha256":old_hash}),
            );
            assert_eq!(update["upgraded"], true);
            assert_eq!(
                fs::read(root.join(update["referenceBackup"].as_str().unwrap())).unwrap(),
                old_ref
            );
            assert_eq!(
                call(
                    "exojoint_validate",
                    json!({"saved_id":"character/reference-test"})
                )["compileSupported"],
                true
            );
            let new_hash = update["sha256"].as_str().unwrap();
            upgraded.name = "Unexpected replacement".into();
            fail(
                "exojoint_save",
                json!({"expected_id":"character/reference-test","data_base64":STANDARD.encode(zip(&upgraded,&files)),"replace_reference_sha256":new_hash}),
            );
            let stories = call("story_asset_list", json!({}));
            assert_eq!(stories["count"], 1);
            assert_eq!(stories["invalid"], 0);
        });
    }
    #[test]
    #[ignore = "Use EXOMOTION_EXOJOINT_PACK_ROOT to test authorized real segmented Lolo and selected reference package files"]
    fn actual_character_pack_validate_compile_reopen_and_reuse() {
        let root =
            PathBuf::from(std::env::var_os("EXOMOTION_EXOJOINT_PACK_ROOT").expect("pack root"));
        let proof = PathBuf::from(
            std::env::var_os("EXOMOTION_EXOJOINT_PROOF_DIR").expect("proof output dir"),
        );
        fs::create_dir_all(&proof).unwrap();
        crate::server::with_temporary_library(|| {
            let p=call("project_create",json!({"title":"Lolo Isidro actual native cutout","width":720,"height":1080,"fps":24}))["id"].clone();
            let lolo = fs::read(root.join("lolo-isidro/lolo-isidro.exojoint")).unwrap();
            let upload = upload("lolo-isidro.exojoint", &lolo);
            let report = call("exojoint_validate", json!({"upload_id":upload}));
            assert_eq!(report["partCount"], 15);
            assert_eq!(report["poseCount"], 7);
            assert_eq!(report["compileSupported"], true);
            let before = fs::read(project_path()).unwrap();
            let check = call(
                "exojoint_compile",
                json!({"project_id":p,"upload_id":upload,"start_frame":0,"end_frame":96,"scale":0.94,"validate_only":true}),
            );
            assert_eq!(check["joint_count"], 15);
            assert_eq!(check["committed"], false);
            assert_eq!(fs::read(project_path()).unwrap(), before);
            call(
                "exojoint_save",
                json!({"expected_id":"character/lolo-isidro","upload_id":upload}),
            );
            let done = call(
                "exojoint_compile",
                json!({"project_id":p,"saved_id":"character/lolo-isidro","start_frame":0,"end_frame":96,"scale":0.94}),
            );
            assert_eq!(done["committed"], true);
            assert_eq!(done["joint_count"], 15);
            let rig = done["rig_id"].clone();
            let rest = preview(&p, 0);
            let motion = preview(&p, 35);
            let later = preview(&p, 71);
            assert_ne!(rest, motion);
            fs::write(proof.join("lolo-exojoint-rest.png"), &rest).unwrap();
            fs::write(proof.join("lolo-exojoint-motion.png"), &motion).unwrap();
            fs::write(proof.join("lolo-exojoint-end.png"), &later).unwrap();
            let native =
                crate::archive::zip(&checked_active_project(&json!({"project_id":p})).unwrap())
                    .unwrap();
            fs::write(proof.join("lolo-exojoint-native.zip"), &native).unwrap();
            let copy=call("project_archive_import",json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(native))}))["id"].clone();
            assert_eq!(preview(&copy, 35), motion);
            assert_eq!(
                call("rig2d_list", json!({"project_id":copy}))["rigs"][0]["joint_count"],
                15
            );
            fs::write(proof.join("lolo-exojoint-reopen.png"), preview(&copy, 35)).unwrap();
            call("project_resume", json!({"project_id":p}));
            let el = call(
                "rig2d_save",
                json!({"project_id":p,"rig_id":rig,"name":"Lolo reusable native rig"}),
            )["id"]
                .clone();
            let target = call(
                "project_create",
                json!({"title":"Lolo native reusable element","width":720,"height":1080,"fps":24}),
            )["id"]
                .clone();
            let reused = call("rig2d_add", json!({"project_id":target,"element_id":el}));
            assert_eq!(reused["joint_count"], 15);
            assert_eq!(preview(&target, 35), motion);
            let before = fs::read(project_path()).unwrap();
            let mut references = 0;
            for entry in fs::read_dir(&root).unwrap().flatten() {
                if !entry.file_type().unwrap().is_dir() || entry.file_name() == "lolo-isidro" {
                    continue;
                }
                let key = entry.file_name().to_string_lossy().into_owned();
                let selected = entry.path().join(format!("{key}.exojoint"));
                if !selected.is_file() {
                    continue;
                }
                let raw = STANDARD.encode(fs::read(selected).unwrap());
                let v = call("exojoint_validate", json!({"data_base64":raw}));
                if v["compileSupported"] == false {
                    assert!(fail(
                        "exojoint_compile",
                        json!({"project_id":target,"data_base64":raw,"validate_only":true})
                    )
                    .contains("Reference-only"));
                    references += 1;
                }
            }
            assert_eq!(references, 59);
            assert_eq!(fs::read(project_path()).unwrap(), before);
            let qa = json!({"valid_reference_packages":references,"real_joint_count":done["joint_count"],"pose_frames":done["pose_count"],"rest_sha256":format!("{:x}",Sha256::digest(&rest)),
                "motion_sha256":format!("{:x}",Sha256::digest(&motion)),"reopen_pixel_identical":true,"reuse_pixel_identical":true,
                "package_sha256":format!("{:x}",Sha256::digest(&lolo)),"compiler_receipt":done});
            fs::write(
                proof.join("verification.json"),
                serde_json::to_vec_pretty(&qa).unwrap(),
            )
            .unwrap();
            println!("Real .exojoint QA: {}", serde_json::to_string(&qa).unwrap());
        });
    }
}
