//! Private reusable native story assets. Selected model and media receipts only:
//! no public gallery, network fetching, arbitrary paths, or executable content.
use super::*;
use crate::spatial::{self, bridge, Model};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Cursor, time::SystemTime};

const MODEL_NAME: &str = "asset.exomodel";
const META_NAME: &str = "asset.json";
const THUMB_NAME: &str = "thumbnail.webp";
const MEDIA_BYTES: u64 = 20 << 20;
const THUMB_BYTES: u64 = 2 << 20;
const META_BYTES: u64 = 64 << 10;
const BUNDLE_BYTES: u64 = 128 << 20;
const MAX_SOURCES: usize = 32;
const MAX_ITEMS: usize = 512;
const MODEL_BYTES: u64 = spatial::import::MODEL_BYTES as u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Character,
    Location,
}
impl Kind {
    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "character" => Ok(Self::Character),
            "location" => Ok(Self::Location),
            _ => Err("Choose character or location".into()),
        }
    }
    fn singular(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Location => "location",
        }
    }
    fn folder(self) -> &'static str {
        match self {
            Self::Character => "characters",
            Self::Location => "locations",
        }
    }
}
pub(super) fn slug(s: &str) -> bool {
    let reserved = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let alpha = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !s.is_empty()
        && s.len() <= 80
        && alpha(s.as_bytes()[0])
        && alpha(*s.as_bytes().last().unwrap())
        && s.bytes().all(|b| alpha(b) || b == b'-' || b == b'_')
        && !reserved.contains(&s)
}
fn parse_id(id: &str) -> Result<(Kind, &str), String> {
    let (kind, key) = id
        .split_once('/')
        .ok_or("Use character/name or location/name as the asset ID")?;
    if !slug(key) {
        return Err("Asset slug must use lowercase letters, digits, - or _, without paths".into());
    }
    Ok((Kind::parse(kind)?, key))
}
fn hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn text(s: &str, max: usize, optional: bool) -> bool {
    (optional || !s.trim().is_empty()) && s.len() <= max && !s.chars().any(char::is_control)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MediaSource {
    asset_id: String,
    mime: String,
    bytes: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Original {
    name: String,
    file: String,
    bytes: u64,
    sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Thumb {
    bytes: u64,
    sha256: String,
    original_asset_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    id: String,
    kind: Kind,
    name: String,
    description: String,
    author: String,
    created_at: u64,
    model_bytes: u64,
    model_sha256: String,
    sources: Vec<MediaSource>,
    authored_files: Vec<Original>,
    thumbnail: Option<Thumb>,
    source_project_id: Option<String>,
    source_layer_id: Option<String>,
    source_part: Option<usize>,
    objects: usize,
    triangles: usize,
}
fn mime_ext(mime: &str) -> Option<&'static str> {
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/bmp" | "video/mp4"
    ) {
        return None;
    }
    crate::archive::asset_type(mime).map(|(_, ext)| ext)
}
fn valid_media_id(id: &str, mime: &str) -> bool {
    id.split_once('.')
        .is_some_and(|(hash, ext)| hex(hash) && mime_ext(mime) == Some(ext))
}
fn media_id(bytes: &[u8], mime: &str) -> Result<String, String> {
    let ext = mime_ext(mime).ok_or("Story originals must be an image or MP4")?;
    Ok(format!("{:x}.{ext}", Sha256::digest(bytes)))
}
fn checked_size(total: &mut u64, bytes: u64) -> Result<(), String> {
    *total = total
        .checked_add(bytes)
        .ok_or("Story asset storage limit exceeded")?;
    if *total > BUNDLE_BYTES {
        return Err(
            "Story asset exceeds 128 MiB package limit. Save a smaller branch or fewer originals."
                .into(),
        );
    }
    Ok(())
}
impl Manifest {
    fn valid(&self) -> bool {
        let Ok((kind, _)) = parse_id(&self.id) else {
            return false;
        };
        if self.schema_version != 1
            || kind != self.kind
            || !text(&self.name, 120, false)
            || !text(&self.description, 800, true)
            || !text(&self.author, 120, true)
            || !hex(&self.model_sha256)
            || !(1..=MODEL_BYTES).contains(&self.model_bytes)
            || self.objects == 0
            || self.objects > 256
            || self.triangles > 1_000_000
            || self.sources.len() > MAX_SOURCES
            || self.authored_files.len() > 16
        {
            return false;
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut total = self.model_bytes;
        for m in &self.sources {
            if !valid_media_id(&m.asset_id, &m.mime)
                || !(1..=MEDIA_BYTES).contains(&m.bytes)
                || !ids.insert(&m.asset_id)
                || checked_size(&mut total, m.bytes).is_err()
            {
                return false;
            }
        }
        for (i, o) in self.authored_files.iter().enumerate() {
            if o.file != format!("source-{:02}", i + 1)
                || !text(&o.name, 256, false)
                || o.name.contains(['/', '\\', ':'])
                || !hex(&o.sha256)
                || !(1..=MODEL_BYTES).contains(&o.bytes)
                || checked_size(&mut total, o.bytes).is_err()
            {
                return false;
            }
        }
        if let Some(t) = &self.thumbnail {
            if !(1..=THUMB_BYTES).contains(&t.bytes)
                || !hex(&t.sha256)
                || !ids.contains(&t.original_asset_id)
                || checked_size(&mut total, t.bytes).is_err()
            {
                return false;
            }
        }
        for id in [&self.source_project_id, &self.source_layer_id]
            .into_iter()
            .flatten()
        {
            if !text(id, 256, false) {
                return false;
            }
        }
        true
    }
}
fn reason(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(super) fn real_dir(path: &Path, create: bool) -> Result<(), String> {
    if create {
        match fs::create_dir(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(reason(e)),
        }
    }
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Missing or invalid private story asset directory".into());
    }
    Ok(())
}
pub(super) fn story_root() -> Result<PathBuf, String> {
    crate::storage::story_assets_root()
}
fn category(root: &Path, kind: Kind, create: bool) -> Result<PathBuf, String> {
    let dir = root.join(kind.folder());
    real_dir(&dir, create)?;
    Ok(dir)
}
pub(super) fn target(root: &Path, id: &str, create_category: bool) -> Result<PathBuf, String> {
    let (kind, key) = parse_id(id)?;
    Ok(category(root, kind, create_category)?.join(key))
}
pub(super) fn lock(root: &Path) -> Result<fs::File, String> {
    let path = root.join(".story.lock");
    match path.symlink_metadata() {
        Ok(m) if !m.is_file() => return Err("Invalid story library lock".into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(reason(e)),
        _ => {}
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(reason)?;
    file.try_lock()
        .map_err(|_| "Story library busy. Try again shortly.")?;
    Ok(file)
}
fn file_len(path: &Path, max: u64) -> Result<u64, String> {
    let meta = path
        .symlink_metadata()
        .map_err(|_| "Story asset file missing")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > max {
        return Err("Invalid or oversized story asset file".into());
    }
    Ok(meta.len())
}
fn read(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let size = file_len(path, max)?;
    let mut out = Vec::new();
    fs::File::open(path)
        .map_err(reason)?
        .take(size + 1)
        .read_to_end(&mut out)
        .map_err(reason)?;
    if out.len() as u64 != size {
        return Err("Story asset changed while reading".into());
    }
    Ok(out)
}
fn digest_file(path: &Path, max: u64) -> Result<(u64, String), String> {
    let size = file_len(path, max)?;
    let mut hash = Sha256::new();
    let n = std::io::copy(
        &mut fs::File::open(path).map_err(reason)?.take(size + 1),
        &mut hash,
    )
    .map_err(reason)?;
    if n != size {
        return Err("Story asset changed while reading".into());
    }
    Ok((n, format!("{:x}", hash.finalize())))
}
fn manifest(root: &Path, id: &str) -> Result<(PathBuf, Manifest), String> {
    let dir = target(root, id, false)?;
    real_dir(&dir, false)?;
    let m: Manifest = serde_json::from_slice(&read(&dir.join(META_NAME), META_BYTES)?)
        .map_err(|_| "Invalid story asset metadata")?;
    if m.id != id || !m.valid() || file_len(&dir.join(MODEL_NAME), MODEL_BYTES)? != m.model_bytes {
        return Err("Invalid story asset metadata or native model".into());
    }
    Ok((dir, m))
}
fn validate_media(bytes: &[u8], mime: &str) -> Result<[u32; 2], String> {
    if bytes.is_empty() || bytes.len() as u64 > MEDIA_BYTES || mime_ext(mime).is_none() {
        return Err("Invalid story media source".into());
    }
    if mime == "video/mp4" {
        return Ok(crate::media::mp4::probe(bytes)?.size);
    }
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(reason)?;
    if reader.format().is_none_or(|f| f.to_mime_type() != mime) {
        return Err("Story image format does not match its source ID".into());
    }
    let (w, h) = reader.into_dimensions().map_err(reason)?;
    crate::media::validate_dimensions(w, h)?;
    Ok([w, h])
}
fn source_bytes(dir: &Path, m: &MediaSource) -> Result<Vec<u8>, String> {
    if !valid_media_id(&m.asset_id, &m.mime) {
        return Err("Invalid original media ID".into());
    }
    let source = dir.join("sources");
    real_dir(&source, false)?;
    let data = read(&source.join(&m.asset_id), MEDIA_BYTES)?;
    if data.len() as u64 != m.bytes || media_id(&data, &m.mime)? != m.asset_id {
        return Err("Story original media integrity check failed".into());
    }
    validate_media(&data, &m.mime)?;
    Ok(data)
}
fn model_surfaces(
    model: &Model,
    mut f: impl FnMut(&str, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    for (_, surface) in model.surfaces() {
        let (mime, payload) = crate::archive::data_url(&surface.uri)
            .ok_or("Story model media must be embedded, never an external file or URL")?;
        let bytes = crate::media::raw(payload)?;
        if validate_media(&bytes, mime)? != surface.size {
            return Err("Model surface size does not match its embedded source".into());
        }
        f(mime, &bytes)?;
    }
    Ok(())
}
fn add_source(
    stage: &Path,
    sources: &mut BTreeMap<String, MediaSource>,
    total: &mut u64,
    mime: &str,
    data: &[u8],
) -> Result<String, String> {
    let id = media_id(data, mime)?;
    if sources.contains_key(&id) {
        return Ok(id);
    }
    if sources.len() >= MAX_SOURCES {
        return Err("Too many distinct story media sources; save a smaller branch".into());
    }
    validate_media(data, mime)?;
    if mime.starts_with("image/") {
        let _ = crate::media::decode_image(data)?;
    }
    checked_size(total, data.len() as u64)?;
    let dest = stage.join("sources");
    real_dir(&dest, true)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest.join(&id))
        .map_err(reason)?;
    file.write_all(data)
        .and_then(|_| file.sync_all())
        .map_err(reason)?;
    sources.insert(
        id.clone(),
        MediaSource {
            asset_id: id.clone(),
            mime: mime.to_owned(),
            bytes: data.len() as u64,
        },
    );
    Ok(id)
}
fn add_existing(
    stage: &Path,
    sources: &mut BTreeMap<String, MediaSource>,
    total: &mut u64,
    id: &str,
) -> Result<String, String> {
    if sources.contains_key(id) {
        return Ok(id.to_owned());
    }
    let (mime, bytes) = transfer::assets::load(id)?;
    let restored = add_source(stage, sources, total, mime, &bytes)?;
    if restored != id {
        return Err("Media receipt ID mismatch".into());
    }
    Ok(restored)
}
fn make_thumb(stage: &Path, source: &MediaSource, total: &mut u64) -> Result<Thumb, String> {
    if !source.mime.starts_with("image/") {
        return Err("Thumbnail must be a saved image asset".into());
    }
    let bytes = source_bytes(stage, source)?;
    // A selected thumbnail may be a large original. Use the existing decoder
    // dimension/allocation limits, then store only a bounded 512px WebP.
    let thumb = crate::media::decode_image(&bytes)?.thumbnail(512, 512);
    let mut output = Cursor::new(Vec::new());
    thumb
        .write_to(&mut output, image::ImageFormat::WebP)
        .map_err(reason)?;
    let data = output.into_inner();
    if data.is_empty() || data.len() as u64 > THUMB_BYTES {
        return Err("Thumbnail exceeds 2 MiB".into());
    }
    checked_size(total, data.len() as u64)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(stage.join(THUMB_NAME))
        .map_err(reason)?;
    file.write_all(&data)
        .and_then(|_| file.sync_all())
        .map_err(reason)?;
    Ok(Thumb {
        bytes: data.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&data)),
        original_asset_id: source.asset_id.clone(),
    })
}
fn request_metadata(a: &Value) -> Result<(String, Kind, String, String, String), String> {
    let id = a["id"].as_str().unwrap_or("");
    let (kind, _) = parse_id(id)?;
    let name = a["name"].as_str().unwrap_or("").trim();
    let desc = a["description"].as_str().unwrap_or("").trim();
    let author = a["author"].as_str().unwrap_or("").trim();
    if !text(name, 120, false) || !text(desc, 800, true) || !text(author, 120, true) {
        return Err("Invalid story name, description or author".into());
    }
    Ok((id.into(), kind, name.into(), desc.into(), author.into()))
}
pub(super) fn save(
    a: &Value,
    model: Model,
    origin: Option<(&str, &str, Option<usize>)>,
    originals: &[PathBuf],
) -> Result<Value, String> {
    let (id, kind, name, description, author) = request_metadata(a)?;
    let root = story_root()?;
    let _guard = lock(&root)?;
    let dest = target(&root, &id, true)?;
    match dest.symlink_metadata() {
        Ok(_) => {
            return Err(
                "Story asset ID already exists. Choose a new ID; originals are never overwritten."
                    .into(),
            )
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(reason(e)),
        _ => {}
    }
    let parent = dest.parent().ok_or("Invalid asset destination")?;
    if fs::read_dir(parent)
        .map_err(reason)?
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|m| m.is_dir()) && e.file_name().to_str().is_some_and(slug)
        })
        .take(MAX_ITEMS)
        .count()
        >= MAX_ITEMS
    {
        return Err("Story category has reached its 512-asset storage catalog limit".into());
    }
    let stage = tempfile::Builder::new()
        .prefix(".story-stage-")
        .tempdir_in(parent)
        .map_err(reason)?;
    let dir = stage.path();
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(MODEL_NAME))
        .map_err(reason)?;
    spatial::encode(&model, &mut file)?;
    file.sync_all().map_err(reason)?;
    drop(file);
    drop(model);
    // Reopen the exact bytes with the native import validator before commit.
    let (_, validated) = spatial::import::load_with(&[dir.join(MODEL_NAME)], true)?;
    let (model_bytes, model_sha256) = digest_file(&dir.join(MODEL_NAME), MODEL_BYTES)?;
    let mut total = model_bytes;
    let mut sources = BTreeMap::new();
    model_surfaces(&validated, |mime, data| {
        add_source(dir, &mut sources, &mut total, mime, data).map(|_| ())
    })?;
    let stats = bridge::stats(&validated);
    drop(validated);
    for v in a["source_asset_ids"].as_array().into_iter().flatten() {
        add_existing(
            dir,
            &mut sources,
            &mut total,
            v.as_str().ok_or("Expected media asset IDs")?,
        )?;
    }
    // A picture-based import carries its original asset ID even if the native
    // model normalizes the media MIME or encodes a different representation.
    if let Some(media) = a["asset_id"].as_str() {
        add_existing(dir, &mut sources, &mut total, media)?;
    }
    let chosen = if let Some(id) = a["thumbnail_asset_id"].as_str() {
        Some(add_existing(dir, &mut sources, &mut total, id)?)
    } else {
        a["asset_id"]
            .as_str()
            .and_then(|id| sources.get(id))
            .filter(|s| s.mime.starts_with("image/"))
            .or_else(|| sources.values().find(|s| s.mime.starts_with("image/")))
            .map(|s| s.asset_id.clone())
    };
    let thumbnail = chosen
        .as_ref()
        .map(|id| {
            make_thumb(
                dir,
                sources.get(id).ok_or("Missing thumbnail source")?,
                &mut total,
            )
        })
        .transpose()?;
    let mut authored_files = Vec::new();
    for (i, path) in originals.iter().enumerate() {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid authored filename")?;
        if !text(name, 256, false) || name.contains(['/', '\\', ':']) {
            return Err("Invalid authored filename".into());
        }
        let (bytes, sha256) = digest_file(path, MODEL_BYTES)?;
        checked_size(&mut total, bytes)?;
        let authored = dir.join("authored");
        real_dir(&authored, true)?;
        let file = format!("source-{:02}", i + 1);
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(authored.join(&file))
            .map_err(reason)?;
        let n = std::io::copy(
            &mut fs::File::open(path).map_err(reason)?.take(bytes + 1),
            &mut out,
        )
        .map_err(reason)?;
        out.sync_all().map_err(reason)?;
        if n != bytes || digest_file(&authored.join(&file), MODEL_BYTES)? != (bytes, sha256.clone())
        {
            return Err("Authored model source changed during copy".into());
        }
        authored_files.push(Original {
            name: name.into(),
            file,
            bytes,
            sha256,
        });
    }
    let m = Manifest {
        schema_version: 1,
        id,
        kind,
        name,
        description,
        author,
        created_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        model_bytes,
        model_sha256,
        sources: sources.into_values().collect(),
        authored_files,
        thumbnail,
        source_project_id: origin.map(|o| o.0.to_owned()),
        source_layer_id: origin.map(|o| o.1.to_owned()),
        source_part: origin.and_then(|o| o.2),
        objects: stats["objects"].as_u64().unwrap_or(0) as usize,
        triangles: stats["triangles"].as_u64().unwrap_or(0) as usize,
    };
    if !m.valid() {
        return Err("Invalid native story metadata".into());
    }
    let raw = serde_json::to_vec_pretty(&m).map_err(reason)?;
    if raw.len() as u64 > META_BYTES {
        return Err("Story metadata exceeds its limit".into());
    }
    exomotion_shared::storage::atomic_write(&dir.join(META_NAME), &raw).map_err(reason)?;
    // Only publish a complete validated asset. The per-library lock protects
    // both Android processes against racing writes to the same immutable ID.
    fs::rename(dir, &dest).map_err(reason)?;
    #[cfg(unix)]
    let _ = fs::File::open(parent).and_then(|f| f.sync_all());
    Ok(json!({"saved":true,"asset":m}))
}
pub(super) fn load(id: &str) -> Result<(String, Model), String> {
    let root = story_root()?;
    let (dir, m) = manifest(&root, id)?;
    if digest_file(&dir.join(MODEL_NAME), MODEL_BYTES)? != (m.model_bytes, m.model_sha256) {
        return Err("Stored story model integrity check failed".into());
    }
    let (_, model) = spatial::import::load_with(&[dir.join(MODEL_NAME)], true)?;
    model_surfaces(&model, |_, _| Ok(()))?;
    Ok((m.name, model))
}
fn list(a: &Value) -> Result<Value, String> {
    let root = story_root()?;
    let filter = a["kind"].as_str().map(Kind::parse).transpose()?;
    let q = a["query"].as_str().unwrap_or("").to_lowercase();
    if q.len() > 256 {
        return Err("Search query is too long".into());
    }
    let mut rows = Vec::new();
    let mut invalid = 0usize;
    for kind in [Kind::Character, Kind::Location] {
        if filter.is_some_and(|k| k != kind) {
            continue;
        }
        let cat = category(&root, kind, true)?;
        for item in fs::read_dir(cat)
            .map_err(reason)?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|m| m.is_dir()))
            .take(MAX_ITEMS * 2)
        {
            let key = item.file_name();
            let Some(key) = key.to_str().filter(|s| slug(s)) else {
                continue;
            };
            let id = format!("{}/{}", kind.singular(), key);
            // An independent portable 2D rig/reference may live in a character
            // folder without a 3D story asset. Discover it with exojoint_list.
            if kind == Kind::Character
                && !item.path().join(META_NAME).exists()
                && item
                    .path()
                    .join(format!("{key}.exojoint"))
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file())
            {
                continue;
            }
            match manifest(&root, &id) {
                Ok((_, m))
                    if q.is_empty()
                        || format!("{} {} {}", m.id, m.name, m.description)
                            .to_lowercase()
                            .contains(&q) =>
                {
                    rows.push(m)
                }
                Ok(_) => {}
                Err(_) => invalid += 1,
            }
        }
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let count = rows.len();
    let offset = a["offset"].as_u64().unwrap_or(0).min(count as u64) as usize;
    let limit = a["limit"].as_u64().unwrap_or(64).clamp(1, 256) as usize;
    let selected = rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    Ok(
        json!({"assets":selected,"count":count,"offset":offset,"returned":selected.len(),"invalid":invalid}),
    )
}
pub(super) fn import(a: &Value) -> Result<Value, String> {
    request_metadata(a)?;
    match (a["asset_id"].as_str(), a["upload_ids"].as_array()) {
        (Some(id), None) => {
            let (mime, data) = transfer::assets::load(id)?;
            validate_media(&data, mime)?;
            let asset = crate::media::Asset::read(a["name"].as_str().unwrap_or("Story art"), data)?;
            save(a, Model::picture(asset, 0.), None, &[])
        }
        (None, Some(ids)) => {
            let stage = tempfile::tempdir().map_err(reason)?;
            let paths = transfer::stage_model_files(ids, stage.path())?;
            let (_, model) = spatial::import::load_with(&paths, true)?;
            save(a, model, None, &paths)
        }
        _ => Err("Choose exactly one existing asset_id or completed model upload_ids".into()),
    }
}
pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    if name.starts_with("story_series_") {
        return series_call(name, a);
    }
    let id = a["id"].as_str().unwrap_or("");
    match name {
        "story_asset_list" => list(a),
        "story_asset_get" => {
            let (_, m) = manifest(&story_root()?, id)?;
            Ok(json!({"asset":m}))
        }
        "story_asset_thumbnail" => {
            let (dir, m) = manifest(&story_root()?, id)?;
            let t = m
                .thumbnail
                .ok_or("No thumbnail was supplied for this model")?;
            let data = read(&dir.join(THUMB_NAME), THUMB_BYTES)?;
            if data.len() as u64 != t.bytes
                || format!("{:x}", Sha256::digest(&data)) != t.sha256
                || image::guess_format(&data).ok() != Some(image::ImageFormat::WebP)
            {
                return Err("Story thumbnail integrity check failed".into());
            }
            Ok(
                json!({"id":id,"data_url":format!("data:image/webp;base64,{}",STANDARD.encode(data))}),
            )
        }
        "story_asset_restore_sources" => {
            let root = story_root()?;
            let _guard = lock(&root)?;
            let (dir, m) = manifest(&root, id)?;
            for s in &m.sources {
                let data = source_bytes(&dir, s)?;
                if transfer::assets::save(&data, &s.mime)? != s.asset_id {
                    return Err("Restored media ID mismatch".into());
                }
            }
            Ok(json!({"id":id,"restored":m.sources}))
        }
        _ => Err("Unknown story asset action".into()),
    }
}

// A small append-only continuity index lets the next editor locate the exact
// prior project and the original character/location IDs without guessing.
const MAX_EPISODES: usize = 128;
const SERIES_BYTES: u64 = 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Episode {
    part: usize,
    project_id: String,
    project_title: String,
    summary: String,
    last_scene: String,
    asset_ids: Vec<String>,
    next_hook: String,
    saved_at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Series {
    schema_version: u32,
    id: String,
    title: String,
    revision: usize,
    episodes: Vec<Episode>,
}
impl Series {
    fn valid(&self) -> bool {
        let mut projects = std::collections::BTreeSet::new();
        self.schema_version == 1
            && slug(&self.id)
            && text(&self.title, 120, false)
            && !self.episodes.is_empty()
            && self.episodes.len() <= MAX_EPISODES
            && self.revision == self.episodes.len()
            && self.episodes.iter().enumerate().all(|(i, e)| {
                let mut assets = std::collections::BTreeSet::new();
                e.part == i + 1
                    && text(&e.project_id, 256, false)
                    && text(&e.project_title, 512, false)
                    && projects.insert(&e.project_id)
                    && text(&e.summary, 1600, false)
                    && text(&e.last_scene, 1000, false)
                    && text(&e.next_hook, 1000, true)
                    && e.asset_ids.len() <= 64
                    && e.asset_ids
                        .iter()
                        .all(|id| parse_id(id).is_ok() && assets.insert(id))
            })
    }
}
fn series_path(root: &Path, id: &str, create: bool) -> Result<PathBuf, String> {
    if !slug(id) {
        return Err("Use a safe lowercase series slug, not a path".into());
    }
    let dir = root.join("series");
    real_dir(&dir, create)?;
    Ok(dir.join(id))
}
fn read_series(root: &Path, id: &str) -> Result<(PathBuf, Series), String> {
    let dir = series_path(root, id, false)?;
    real_dir(&dir, false)?;
    let s: Series = serde_json::from_slice(&read(&dir.join("series.json"), SERIES_BYTES)?)
        .map_err(|_| "Invalid series manifest")?;
    if s.id != id || !s.valid() {
        return Err("Invalid series continuity manifest".into());
    }
    Ok((dir, s))
}
fn series_reply(s: &Series) -> Value {
    let last = s.episodes.last().unwrap();
    json!({"series":s,"resume_project_id":last.project_id,"guidance":"To continue an existing part, use its exact episode project_id with project_resume, then inspect all layers. Do not create a new project unless the user explicitly requests the next part."})
}
fn series_call(name: &str, a: &Value) -> Result<Value, String> {
    let root = story_root()?;
    let id = a["id"].as_str().unwrap_or("");
    match name {
        "story_series_get" => {
            let (_, s) = read_series(&root, id)?;
            Ok(series_reply(&s))
        }
        "story_series_list" => {
            let q = a["query"].as_str().unwrap_or("").to_lowercase();
            if q.len() > 256 {
                return Err("Series search query too long".into());
            }
            let dir = root.join("series");
            real_dir(&dir, true)?;
            let mut rows = Vec::new();
            for item in fs::read_dir(&dir)
                .map_err(reason)?
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|m| m.is_dir()))
                .take(MAX_ITEMS * 2)
            {
                let key = item.file_name();
                let Some(key) = key.to_str().filter(|s| slug(s)) else {
                    continue;
                };
                if let Ok((_, s)) = read_series(&root, key) {
                    if !q.is_empty() && !format!("{} {}", s.id, s.title).to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let last = s.episodes.last().unwrap();
                    rows.push(json!({"id":s.id,"title":s.title,"revision":s.revision,"last_part":last.part,"last_project_id":last.project_id,"next_hook":last.next_hook}));
                }
            }
            rows.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
            let count = rows.len();
            let offset = a["offset"].as_u64().unwrap_or(0).min(count as u64) as usize;
            let limit = a["limit"].as_u64().unwrap_or(64).clamp(1, 256) as usize;
            let rows = rows
                .into_iter()
                .skip(offset)
                .take(limit)
                .collect::<Vec<_>>();
            Ok(json!({"series":rows,"count":count,"offset":offset,"returned":rows.len()}))
        }
        "story_series_save" => {
            if !slug(id) {
                return Err("Use a safe lowercase series slug".into());
            }
            let title = a["title"].as_str().unwrap_or("").trim();
            let summary = a["summary"].as_str().unwrap_or("").trim();
            let last_scene = a["last_scene"].as_str().unwrap_or("").trim();
            let next_hook = a["next_hook"].as_str().unwrap_or("").trim();
            if !text(title, 120, false)
                || !text(summary, 1600, false)
                || !text(last_scene, 1000, false)
                || !text(next_hook, 1000, true)
            {
                return Err("Invalid series title or continuity text".into());
            }
            let part = a["part"]
                .as_u64()
                .filter(|p| (1..=MAX_EPISODES as u64).contains(p))
                .ok_or("Invalid series part number")? as usize;
            let project_id = a["project_id"]
                .as_str()
                .ok_or("Provide the exact saved project ID")?;
            let project_title = {
                let _session = session_lock()?;
                let project = workspace::existing_project(project_id)?;
                project.title
            };
            let _lock = lock(&root)?;
            let dest = series_path(&root, id, true)?;
            let exists = match dest.symlink_metadata() {
                Ok(_) => true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => return Err(reason(e)),
            };
            let mut series = if exists {
                let (_, s) = read_series(&root, id)?;
                if a["revision"].as_u64() != Some(s.revision as u64) {
                    return Err(
                        "Series revision changed. Read story_series_get before appending".into(),
                    );
                }
                if s.title != title {
                    return Err("Existing series title is immutable".into());
                }
                s
            } else {
                if a.get("revision").is_some() {
                    return Err("Omit revision for a new series".into());
                }
                if fs::read_dir(dest.parent().unwrap())
                    .map_err(reason)?
                    .flatten()
                    .filter(|e| {
                        e.file_type().is_ok_and(|m| m.is_dir())
                            && e.file_name().to_str().is_some_and(slug)
                    })
                    .take(MAX_ITEMS)
                    .count()
                    >= MAX_ITEMS
                {
                    return Err("Series catalog limit reached".into());
                }
                Series {
                    schema_version: 1,
                    id: id.into(),
                    title: title.into(),
                    revision: 0,
                    episodes: Vec::new(),
                }
            };
            if part != series.revision + 1
                || series.episodes.iter().any(|e| e.project_id == project_id)
            {
                return Err("Append only the next new part with its own saved project ID; resume an existing episode instead of overwriting it".into());
            }
            let mut assets = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            for v in a["asset_ids"]
                .as_array()
                .ok_or("Provide asset_ids, or an empty list")?
            {
                let id = v.as_str().ok_or("Invalid story asset ID")?;
                if !seen.insert(id) || assets.len() >= 64 {
                    return Err("Duplicate or excessive continuity asset IDs".into());
                }
                manifest(&root, id)?;
                assets.push(id.to_owned());
            }
            series.episodes.push(Episode {
                part,
                project_id: project_id.into(),
                project_title,
                summary: summary.into(),
                last_scene: last_scene.into(),
                asset_ids: assets,
                next_hook: next_hook.into(),
                saved_at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            });
            series.revision += 1;
            if !series.valid() {
                return Err("Invalid series continuity record".into());
            }
            let data = serde_json::to_vec_pretty(&series).map_err(reason)?;
            if data.len() as u64 > SERIES_BYTES {
                return Err("Series continuity record exceeds 1 MiB".into());
            }
            if exists {
                exomotion_shared::storage::atomic_write(&dest.join("series.json"), &data)
                    .map_err(reason)?;
            } else {
                let parent = dest.parent().unwrap();
                let stage = tempfile::Builder::new()
                    .prefix(".series-stage-")
                    .tempdir_in(parent)
                    .map_err(reason)?;
                exomotion_shared::storage::atomic_write(&stage.path().join("series.json"), &data)
                    .map_err(reason)?;
                fs::rename(stage.path(), &dest).map_err(reason)?;
                #[cfg(unix)]
                let _ = fs::File::open(parent).and_then(|f| f.sync_all());
            }
            Ok(series_reply(&series))
        }
        _ => Err("Unknown story series action".into()),
    }
}

#[cfg(test)]
pub(super) fn handles(name: &str) -> bool {
    name.starts_with("story_asset_") || name.starts_with("story_series_")
}
pub(super) fn tools() -> Vec<Value> {
    use catalog::tool;
    let text = json!({"type":"string","minLength":1});
    let id = json!({"type":"string","minLength":3,"maxLength":90});
    let ids = json!({"type":"array","minItems":1,"maxItems":32,"uniqueItems":true,"items":text});
    let mut common = json!({"id":id,"name":text,"description":{"type":"string","maxLength":800},"author":{"type":"string","maxLength":120},"source_asset_ids":ids,"thumbnail_asset_id":text});
    let mut save = common.clone();
    for (k, v) in [
        ("project_id", text.clone()),
        ("layer_id", text.clone()),
        ("revision", text.clone()),
        ("part", json!({"type":"integer","minimum":0,"maximum":255})),
    ] {
        save[k] = v;
    }
    common["asset_id"] = text.clone();
    common["upload_ids"] =
        json!({"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,"items":text});
    let one = json!({"id":id});
    let open = json!({"id":id,"project_id":text,"revision":text,"layer_id":text,"name":text,"start_frame":{"type":"integer","minimum":0,"maximum":u32::MAX},"end_frame":{"type":"integer","minimum":1,"maximum":u32::MAX}});
    vec![
        tool("story_asset_list","List private durable character/location assets for reuse across stories; optional kind, query, offset, limit. No public gallery or network.",&[],json!({"kind":{"type":"string","enum":["character","location"]},"query":{"type":"string"},"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":256}})),
        tool("story_asset_get","Read metadata, preserved media asset IDs, authored filenames, model integrity and thumbnail availability for one stable story asset ID.",&["id"],one.clone()),
        tool("story_asset_import","Register one existing uploaded image/video asset_id as an editable 3D media plane, or completed 3D model upload_ids, without opening/editing a project. Preserve original media IDs/bytes and 3D source files. ID character/slug or location/slug; no overwrite.",&["id","name"],common),
        tool("story_asset_save","Preserve a native scene or part with descendants, original embedded image/video sources, editable geometry and keyframes under a reusable immutable character/location ID. Optional source_asset_ids and thumbnail_asset_id are existing media receipts.",&["id","name","project_id","layer_id"],save),
        tool("story_asset_open","Open the selected durable story asset as an independent native 3D layer, or append to an existing scene by layer_id; verify project_id, revision and part indices. The saved asset remains unchanged.",&["id","project_id"],open),
        tool("story_asset_restore_sources","Restore original saved image/video asset IDs and exact bytes to Media for media3d_import/media_layer_add in a later story, without uploading originals again.",&["id"],one.clone()),
        tool("story_asset_thumbnail","Read one bounded WebP thumbnail for the selected character/location as a data URL. Pure 3D assets may have no supplied thumbnail.",&["id"],one),
        tool("story_series_list","List private saved series, latest part, exact last project ID, revision and next hook. Use story_series_get before resuming the user's prior part.",&[],json!({"query":{"type":"string"},"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":256}})),
        tool("story_series_get","Read immutable prior episodes and their exact saved project IDs. Use project_resume to continue an existing part; do not create a replacement.",&["id"],json!({"id":text})),
        tool("story_series_save","Record a completed part of a private story series, referencing its exact existing saved project and persistent character/location IDs. First part=1 without revision; append subsequent parts consecutively using the current revision. No overwriting earlier parts; no project edits or creation.",&["id","title","part","project_id","summary","last_scene","asset_ids","next_hook"],json!({"id":text,"title":text,"part":{"type":"integer","minimum":1,"maximum":128},"revision":{"type":"integer","minimum":1,"maximum":128},"project_id":text,"summary":text,"last_scene":text,"next_hook":{"type":"string"},"asset_ids":{"type":"array","uniqueItems":true,"maxItems":64,"items":text}})),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webp() -> Vec<u8> {
        let mut image = image::RgbaImage::new(64, 64);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgba([((x * 3) % 255) as u8, ((y * 3) % 255) as u8, 120, 255]);
        }
        let mut cursor = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut cursor, image::ImageFormat::WebP)
            .unwrap();
        cursor.into_inner()
    }
    fn call(name: &str, a: Value) -> Value {
        let r = crate::server::test_mcp(name, a);
        assert_eq!(r["isError"], false, "{name}: {r}");
        r["structuredContent"].clone()
    }
    fn fail(name: &str, a: Value) {
        let r = crate::server::test_mcp(name, a);
        assert_eq!(r["isError"], true, "{name}: {r}");
    }
    fn project(title: &str) -> Value {
        call(
            "project_create",
            json!({"title":title,"width":320,"height":240,"fps":24}),
        )["id"]
            .clone()
    }
    #[test]
    fn stories_preserve_originals_reopen_native_assets_and_append_series() {
        crate::server::with_temporary_library(|| {
            let p1 = project("Episode one");
            let bytes = webp();
            let media = call(
                "media_import",
                json!({"name":"Tala.webp","data_url":format!("data:image/webp;base64,{}",STANDARD.encode(&bytes))}),
            );
            let media_id = media["asset_id"].as_str().unwrap();
            let imported = call(
                "story_asset_import",
                json!({"id":"character/tala","name":"Tala","asset_id":media_id,"description":"Original anime art"}),
            );
            assert_eq!(imported["asset"]["sources"][0]["assetId"], media_id);
            assert_eq!(imported["asset"]["thumbnail"]["originalAssetId"], media_id);
            let root = story_root().unwrap();
            let folder = root.join("characters/tala");
            assert_eq!(
                fs::read(folder.join("sources").join(media_id)).unwrap(),
                bytes
            );
            assert!(folder.join("asset.exomodel").is_file());
            assert!(folder.join("asset.json").is_file());
            let info = call("story_asset_get", json!({"id":"character/tala"}));
            assert_eq!(info["asset"]["kind"], "character");
            let thumb = call("story_asset_thumbnail", json!({"id":"character/tala"}));
            assert!(thumb["data_url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/webp;base64,"));
            fail(
                "story_asset_import",
                json!({"id":"character/tala","name":"Overwrite","asset_id":media_id}),
            );
            fail(
                "story_asset_import",
                json!({"id":"character/../escape","name":"Escape","asset_id":media_id}),
            );
            fail("story_asset_get", json!({"id":"location/CON"}));
            assert!(!root.join("escape").exists());
            let opened = call(
                "story_asset_open",
                json!({"id":"character/tala","project_id":p1,"start_frame":0}),
            );
            assert_eq!(opened["story_asset_id"], "character/tala");
            assert_eq!(opened["import"]["media"], 1);
            let scenes = call("scene3d_list", json!({"project_id":p1}));
            assert_eq!(scenes["scenes"].as_array().unwrap().len(), 1);
            let model = call(
                "scene3d_build",
                json!({"preset":"courtyard","project_id":p1,"start_frame":0,"end_frame":24}),
            );
            let layer = model["layer_id"].clone();
            assert!(layer.is_string(), "{model}");
            let saved = call(
                "story_asset_save",
                json!({"id":"location/park","name":"Park","project_id":p1,"layer_id":layer}),
            );
            assert!(saved["asset"]["triangles"].as_u64().unwrap() > 0);
            let model_bytes = fs::read(folder.join(MODEL_NAME)).unwrap();
            let obj = b"v -0.1 0 0\nv 0.1 0 0\nv 0 0.1 0\nf 1 2 3\n";
            let upload = call(
                "media_upload",
                json!({"name":"prop.obj","mime":"model/obj","bytes":obj.len(),"offset":0,"data_base64":STANDARD.encode(obj)}),
            );
            let raw_import = call(
                "story_asset_import",
                json!({"id":"location/prop","name":"Prop","upload_ids":[upload["upload_id"]]}),
            );
            assert_eq!(raw_import["asset"]["authoredFiles"][0]["name"], "prop.obj");
            assert_eq!(
                fs::read(root.join("locations/prop/authored/source-01")).unwrap(),
                obj
            );
            let listing = call("story_asset_list", json!({}));
            assert_eq!(listing["count"], 3);
            assert_eq!(
                call("story_asset_list", json!({"kind":"character"}))["count"],
                1
            );
            let first = call(
                "story_series_save",
                json!({"id":"tala-stories","title":"Tala Stories","part":1,"project_id":p1,"summary":"Tala visits the park.","last_scene":"Tala crosses a bridge.","asset_ids":["character/tala","location/park"],"next_hook":"A new friend arrives."}),
            );
            assert_eq!(first["series"]["revision"], 1);
            assert_eq!(first["resume_project_id"], p1);
            let p2 = project("Episode two");
            // Remove the test's original Media receipt, then restore its exact
            // bytes from private storage without uploading again.
            fs::remove_file(projects_dir().join("Media").join(media_id)).unwrap();
            assert!(transfer::assets::load(media_id).is_err());
            let restore = call(
                "story_asset_restore_sources",
                json!({"id":"character/tala"}),
            );
            assert_eq!(restore["restored"][0]["assetId"], media_id);
            assert_eq!(transfer::assets::load(media_id).unwrap().1, bytes);
            let place = call(
                "story_asset_open",
                json!({"id":"location/park","project_id":p2,"start_frame":0,"end_frame":24}),
            );
            let layer2 = place["layer_id"].clone();
            assert!(layer2.is_string(), "{place}");
            let appended = call(
                "story_asset_open",
                json!({"id":"character/tala","project_id":p2,"layer_id":layer2}),
            );
            assert_eq!(appended["import"]["media"], 1);
            assert_eq!(fs::read(folder.join(MODEL_NAME)).unwrap(), model_bytes);
            let preview = call(
                "project_preview",
                json!({"project_id":p2,"frame":0,"max_size":128}),
            );
            assert_eq!(preview["project_id"], p2);
            let bad = json!({"id":"tala-stories","title":"Tala Stories","part":2,"project_id":p2,"summary":"New episode","last_scene":"New ending","asset_ids":["character/tala"],"next_hook":"Next"});
            fail("story_series_save", bad.clone());
            let mut good = bad.clone();
            good["revision"] = json!(1);
            let second = call("story_series_save", good.clone());
            assert_eq!(second["series"]["revision"], 2);
            assert_eq!(
                second["series"]["episodes"][0],
                first["series"]["episodes"][0]
            );
            assert_eq!(second["resume_project_id"], p2);
            fail("story_series_save", good);
            assert_eq!(
                call("story_series_get", json!({"id":"tala-stories"}))["series"]["episodes"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            assert_eq!(
                call("story_series_list", json!({}))["series"][0]["last_project_id"],
                p2
            );
            let resumed = call("project_resume", json!({"project_id":p1}));
            assert_eq!(resumed["project"]["id"], p1);
            assert_eq!(call("story_asset_list", json!({}))["count"], 3);
            // Tampering cannot create a blank replacement on open.
            fs::write(folder.join(MODEL_NAME), b"corrupt").unwrap();
            fail(
                "story_asset_open",
                json!({"id":"character/tala","project_id":p1}),
            );
            assert_eq!(call("editor_get", json!({}))["project"]["id"], p1);
        });
    }
    #[cfg(unix)]
    #[test]
    fn rejects_symlink_story_directories_and_malformed_ids() {
        crate::server::with_temporary_library(|| {
            let p = project("Safe project");
            let root = story_root().unwrap();
            let cat = category(&root, Kind::Character, true).unwrap();
            let outside = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(outside.path(), cat.join("linked")).unwrap();
            assert!(manifest(&root, "character/linked").is_err());
            let data = webp();
            let media = call(
                "media_import",
                json!({"name":"test.webp","data_url":format!("data:image/webp;base64,{}",STANDARD.encode(data))}),
            );
            fail(
                "story_asset_import",
                json!({"id":"character/linked","name":"Link","asset_id":media["asset_id"]}),
            );
            assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
            for id in [
                "character/a/b",
                "character/..",
                "/character/a",
                "location/%2e",
                "character/com1",
                "character/a.",
                "character/-a",
                "Character/ren",
            ] {
                assert!(parse_id(id).is_err(), "{id}");
            }
            fail(
                "story_series_save",
                json!({"id":"../escape","title":"X","part":1,"project_id":p,"summary":"Story","last_scene":"End","asset_ids":[],"next_hook":""}),
            );
        });
    }
}
