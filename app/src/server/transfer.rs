//! Bounded, opaque MCP transfers. No client-provided paths or HTTP fetches.
pub(super) mod assets;
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::io::{Seek, SeekFrom};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub(super) const CHUNK: usize = 384 * 1024;
const MAX: usize = crate::audio::LIMIT;
const TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
    "video/mp4",
    "audio/mp4",
    "audio/mpeg",
    "font/ttf",
    "font/otf",
    "model/gltf-binary",
    "model/gltf+json",
    "model/obj",
    "model/mtl",
    "application/octet-stream",
    "application/zip",
    "application/vnd.exomotion.exojoint+zip",
    "application/x-blender",
    "application/vnd.autodesk.fbx",
];

static TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    use catalog::tool;
    let text = json!({"type":"string","minLength":1});
    let offset = json!({"type":"integer","minimum":0});
    let asset = json!({"name":text,"data_url":text,"upload_id":text,"asset_id":text,"frame":offset,"project_id":text});
    let audio = "Insert MP3 or M4A, or extract the original AAC directly from a video MP4 without adding its picture. Use asset_id, upload_id or name plus data_url. For video already on the timeline use audio_extract.";
    let ticket = json!({"id":text});
    let chroma = if cfg!(target_os = "android") {
        json!(["420"])
    } else {
        json!(["420", "444"])
    };
    vec![
        tool("media_list","Check before editing. Reports has_audio on originals, clip timing, mute flags, layer sources and fonts. For originals use project_export with format zip and this project_id.",&[],json!({"project_id":text})),
        tool("media_import","Upload a base64 data URL. Completed media are saved in Media and report asset_id and has_audio. Insert separately. Fonts are staged temporarily. Use media_upload for larger files.", &["name","data_url"],json!({"name":text,"data_url":text})),
        tool("media_upload","Stage a chunk up to 384 KiB, independently encoded in base64. First chunk requires name, mime and total bytes. Continue with upload_id at next_offset. Media returns asset_id. For models and companions use an original filename and model MIME or application/octet-stream. Keep temporary upload_id for model_preflight and model_import. For a .exojoint package use application/vnd.exomotion.exojoint+zip or application/zip, then exojoint_validate/compile/save.",&["data_base64","offset"],json!({"name":text,"mime":{"type":"string","enum":TYPES},"bytes":{"type":"integer","minimum":1,"maximum":crate::spatial::import::MODEL_BYTES},"data_base64":text,"offset":offset,"upload_id":text})),
        tool("media_layer_add","Insert an uploaded image, MP4 or soundtrack into the active project at frame or the playhead. Use asset_id, upload_id or name plus data_url.",&[],asset.clone()),
        tool("audio_track_add",audio,&[],asset.clone()),
        tool("audio_clip_add",audio,&[],asset),
        tool("font_upload","Apply an uploaded TTF or OTF to a text layer. Use upload_id or name plus data_url.",&["layer_id"],json!({"name":text,"data_url":text,"upload_id":text,"layer_id":text,"project_id":text})),
        tool("project_export","Render a temporary MP4 with project audio, GIF or editable ZIP containing project.xml, embedded originals and fonts. Optional video width keeps aspect ratio. Desktop defaults to 444 on visible visual effects for color detail, otherwise 420. Request 420 for wider player support. Android uses 420. Poll export_status, then export_download. Replaces the previous MCP preview.",&["format"],json!({"format":{"type":"string","enum":["mp4","gif","zip"]},"chroma":{"type":"string","enum":chroma},"width":{"type":"integer","minimum":1,"maximum":8192},"project_id":text})),
        tool("export_status","Poll a temporary project_export handle until progress reaches 100.",&["id"],ticket.clone()),
        tool("export_download","Read one base64 chunk of a completed render. Start at byte 0. Decode data_base64 and continue at next_offset until eof. ZIP chunks must be read in order and the final chunk releases the ZIP.",&["id"],json!({"id":text,"offset":offset,"length":{"type":"integer","minimum":1,"maximum":CHUNK}})),
        tool("export_discard","Cancel a running review render or release a completed temporary download.",&["id"],ticket),
    ]
});

pub(super) fn handles(name: &str) -> bool {
    TOOLS.iter().any(|t| t["name"] == name)
}
pub(super) fn tools() -> Vec<Value> {
    TOOLS.clone()
}

pub(super) fn handle() -> Result<String, String> {
    let mut key = [0; 24];
    getrandom::fill(&mut key).map_err(|_| "Cannot allocate a transfer ID")?;
    Ok(URL_SAFE_NO_PAD.encode(key))
}

struct Upload {
    id: String,
    name: String,
    mime: String,
    total: usize,
    received: usize,
    file: fs::File,
    stored: Option<String>,
    touched: Instant,
}
static UPLOADS: Mutex<Vec<Upload>> = Mutex::new(Vec::new());

fn uploads() -> Result<std::sync::MutexGuard<'static, Vec<Upload>>, String> {
    let mut store = UPLOADS.lock().map_err(|_| "Uploads unavailable")?;
    store.retain(|u| u.touched.elapsed() < Duration::from_secs(900));
    Ok(store)
}

fn name(a: &Value) -> Result<String, String> {
    let label = a["name"].as_str().unwrap_or_default().trim();
    if label.is_empty() || label.len() > 256 || label.contains(char::is_control) {
        return Err("Provide a display name up to 256 bytes".into());
    }
    Ok(label.into())
}

fn is_model(mime: &str) -> bool {
    mime.starts_with("model/") || mime.starts_with("application/")
}
fn validate(mime: &str, total: usize) -> Result<(), String> {
    if !TYPES.contains(&mime) {
        return Err("Unsupported media type".into());
    }
    let limit = if is_model(mime) {
        crate::spatial::import::MODEL_BYTES
    } else if mime.starts_with("font/") {
        crate::fonts::MAX
    } else {
        MAX
    };
    if total == 0 || total > limit {
        return Err(format!(
            "Upload bytes limit exceeded: {total} (limit {limit}). Choose a smaller file."
        ));
    }
    Ok(())
}

fn inline(a: &Value) -> Result<(String, String, Vec<u8>), String> {
    let (mime, payload) = a["data_url"]
        .as_str()
        .and_then(|s| s.strip_prefix("data:"))
        .and_then(|s| s.split_once(";base64,"))
        .ok_or("Expected a base64 data URL")?;
    let label = name(a)?;
    validate(mime, 1)?;
    let bytes = crate::media::raw(payload)?;
    validate(mime, bytes.len())?;
    Ok((label, mime.into(), bytes))
}

fn staging_space(total: usize, free: Option<u64>) -> Result<(), String> {
    if let Some(free) = free {
        let allowed = free.saturating_sub(128 << 20) / 2;
        if total as u64 > allowed {
            return Err(format!("Temporary storage bytes limit exceeded: {total} (limit {allowed}). Available {free} bytes. Free space and retry."));
        }
    }
    Ok(())
}
#[test]
fn model_staging_retains_disk_reserve() {
    let free = Some(160 << 20);
    assert!(staging_space(16 << 20, free).is_ok());
    assert!(staging_space((16 << 20) + 1, free).is_err());
}
fn stage(a: &Value, direct: bool) -> Result<Value, String> {
    let offset = a["offset"].as_u64().unwrap_or(0);
    let (new, bytes) = if direct {
        let (name, mime, bytes) = inline(a)?;
        (Some((name, mime, bytes.len())), bytes)
    } else {
        let raw = a["data_base64"].as_str().ok_or("Missing chunk")?;
        if raw.len() > CHUNK / 3 * 4 {
            return Err("Chunk exceeds 384 KiB".into());
        }
        let bytes = crate::media::raw(raw)?;
        if a.get("upload_id").is_some() {
            if ["name", "mime", "bytes"]
                .iter()
                .any(|k| a.get(*k).is_some())
            {
                return Err("Only send name, mime and bytes on the first chunk".into());
            }
            (None, bytes)
        } else {
            let mime = a["mime"].as_str().ok_or("Missing mime")?;
            let total = a["bytes"].as_u64().ok_or("Missing total bytes")? as usize;
            validate(mime, total)?;
            (Some((name(a)?, mime.into(), total)), bytes)
        }
    };
    let mut store = uploads()?;
    let upload = if let Some((name, mime, total)) = new {
        if offset != 0 || bytes.len() > total {
            return Err("Invalid first chunk".into());
        }
        if is_model(&mime) {
            staging_space(total, exports::available())?;
        }
        let mut upload = Upload {
            id: handle()?,
            name,
            mime,
            total,
            received: 0,
            stored: None,
            file: tempfile::tempfile().map_err(|_| "Temporary storage unavailable")?,
            touched: Instant::now(),
        };
        upload.append(&bytes)?;
        if is_model(&upload.mime) {
            if store.iter().filter(|u| is_model(&u.mime)).count() >= 16
                || store
                    .iter()
                    .filter(|u| is_model(&u.mime))
                    .map(|u| u.total)
                    .sum::<usize>()
                    + total
                    > crate::spatial::import::MODEL_BYTES
            {
                return Err(
                    "Model staging full. Cancel finished uploads or wait for expiry.".into(),
                );
            }
        } else if store.iter().filter(|u| !is_model(&u.mime)).count() >= 4 {
            if let Some(i) = store.iter().position(|u| !is_model(&u.mime)) {
                store.remove(i);
            }
        }
        store.push(upload);
        store.last_mut().unwrap()
    } else {
        let u = store
            .iter_mut()
            .find(|u| a["upload_id"] == u.id)
            .ok_or("Unknown or expired upload")?;
        if u.received as u64 != offset || bytes.len() > u.total - u.received {
            return Err(format!(
                "Expected offset {} within {} bytes",
                u.received, u.total
            ));
        }
        u.append(&bytes)?;
        u
    };
    let complete = upload.received == upload.total;
    let mut out = json!({"upload_id":upload.id,"next_offset":upload.received,"complete":complete,"bytes":upload.total});
    if complete && !is_model(&upload.mime) && !upload.mime.starts_with("font/") {
        let saved = assets::complete(upload);
        match saved {
            Ok(mut v) => {
                upload.stored = v["asset_id"].as_str().map(str::to_owned);
                // The durable original now backs both IDs. Release the staging bytes.
                let _ = upload.file.set_len(0);
                out.as_object_mut()
                    .unwrap()
                    .append(v.as_object_mut().unwrap());
            }
            Err(e) => {
                store.retain(|u| u.id != out["upload_id"]);
                return Err(e);
            }
        }
    }
    Ok(out)
}
impl Upload {
    fn read(&mut self) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0; self.total];
        self.file
            .rewind()
            .and_then(|_| self.file.read_exact(&mut bytes))
            .map_err(|_| "Could not read upload")?;
        Ok(bytes)
    }
    fn append(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.file
            .seek(SeekFrom::Start(self.received as u64))
            .and_then(|_| self.file.write_all(bytes))
            .map_err(|_| "Could not stage media")?;
        self.received += bytes.len();
        self.touched = Instant::now();
        Ok(())
    }
}

pub(super) fn source(a: &Value) -> Result<(String, String, Vec<u8>), String> {
    if ["asset_id", "upload_id", "data_url"]
        .iter()
        .filter(|k| a.get(**k).is_some())
        .count()
        != 1
    {
        return Err("Choose exactly one of asset_id, upload_id or data_url".into());
    }
    if let Some(id) = a["asset_id"].as_str() {
        let (mime, bytes) = assets::load(id)?;
        let label = if a.get("name").is_some() {
            name(a)?
        } else {
            format!("Media {}", &id[..8])
        };
        return Ok((label, mime.into(), bytes));
    }
    let Some(key) = a["upload_id"].as_str() else {
        return inline(a);
    };
    let mut store = uploads()?;
    let u = store
        .iter_mut()
        .find(|u| u.id == key)
        .ok_or("Unknown or expired upload")?;
    if u.received != u.total {
        return Err("Finish the upload first".into());
    }
    if is_model(&u.mime) {
        return Err("Use model_import for 3D files".into());
    }
    let bytes = if let Some(id) = &u.stored {
        assets::load(id)?.1
    } else {
        u.read()?
    };
    u.touched = Instant::now();
    let label = if a.get("name").is_some() {
        name(a)?
    } else {
        u.name.clone()
    };
    Ok((label, u.mime.clone(), bytes))
}

// Read the editor's saved assets, including imports made before MCP connected.
// Never serialize a URI here. The ZIP is the only bulk transfer needed.
fn inventory(p: &Project) -> Value {
    use std::collections::HashSet;
    let assets = p
        .media
        .iter()
        .map(|m| {
            let mime = crate::archive::data_url(&m.uri).map(|(mime, _)| mime);
            json!({"media_id":m.id, "kind":m.kind, "mime":mime, "has_audio":assets::has_audio(p,m), "width":m.width,
            "height":m.height, "duration_ms":m.duration_ms, "embedded":mime.is_some()})
        })
        .collect::<Vec<_>>();
    let mut clips = Vec::new();
    let mut tracked = HashSet::new();
    for track in &p.tracks {
        for clip in &track.clips {
            tracked.insert(track.id.as_str());
            clips.push(json!({"layer_id":track.id, "name":track.name, "media_id":clip.media_id,
                "track_kind":track.kind,"muted":track.muted,"hidden":track.hidden, "start_frame":clip.start_frame, "end_frame":clip.end_frame(),
                "source_in_ms":clip.source_in_ms, "source_out_ms":clip.source_out_ms}));
        }
    }
    // Fills and older still layers can carry their own data without a track.
    fn collect(rows: &[Value], tracked: &HashSet<&str>, sources: &mut Vec<Value>) {
        for row in rows {
            let id = row["id"].as_str().unwrap_or_default();
            for field in ["source", "fill_media_source"] {
                if field == "source" && tracked.contains(id) {
                    continue;
                }
                if let Some((mime, _)) = row[field].as_str().and_then(crate::archive::data_url) {
                    sources.push(json!({"layer_id":id, "name":row["name"].as_str(), "field":field, "mime":mime}));
                }
            }
            if let Some(children) = row["children"].as_array() {
                collect(children, tracked, sources);
            }
        }
    }
    let mut sources = Vec::new();
    if let Some(rows) = p.metadata.get(LAYERS_KEY).and_then(Value::as_array) {
        collect(rows, &tracked, &mut sources);
    }
    json!({"project_id":p.id, "title":p.title, "frame_rate":p.frame_rate, "assets":assets,
        "clips":clips, "layer_sources":sources, "custom_fonts":crate::fonts::names(p)})
}

pub(super) fn call(tool: &str, a: &Value) -> Result<Value, String> {
    match tool {
        "media_upload" | "media_import" => return stage(a, tool == "media_import"),
        "export_status" | "export_discard" | "export_download" => {
            return exports::download(tool, a)
        }
        _ => {}
    }
    let p = active_project()?;
    if a["project_id"].as_str().is_some_and(|id| id != p.id) {
        return Err("Active project changed".into());
    }
    if tool == "media_list" {
        return Ok(inventory(&p));
    }
    if tool == "project_export" {
        let mut size = (p.width, p.height);
        let format = a["format"].as_str().ok_or("Missing format")?;
        if let Some(w) = a["width"].as_u64().filter(|_| format != "zip") {
            let h = (u64::from(p.height) * w).div_ceil(u64::from(p.width.max(1)));
            if h > 8192 {
                return Err("The scaled output exceeds 8192 pixels".into());
            }
            size = (w as u32, h.max(1) as u32);
        }
        // Audio mixing writes a temporary PCM stream before frame encoding.
        // Bound that work even when the frame rate is very low.
        if format != "zip" {
            let rate = p.frame_rate;
            let limit = 600 * u64::from(rate.numerator) / u64::from(rate.denominator.max(1));
            if p.duration_frames > limit {
                return Err("MCP reviews support up to 10 minutes".into());
            }
            if u64::from(size.0) * u64::from(size.1) > 3840 * 2160 {
                return Err(
                    "For MCP reviews choose a smaller width, up to 3840 × 2160 total pixels".into(),
                );
            }
        }
        let profile = match (format, a.get("chroma")) {
            ("mp4", Some(v)) if v == "420" => "mp4",
            #[cfg(not(target_os = "android"))]
            ("mp4", Some(v)) if v == "444" => "mp4-444",
            #[cfg(not(target_os = "android"))]
            ("mp4", None)
                if p.metadata
                    .get(crate::state::LAYERS_METADATA_KEY)
                    .is_some_and(crate::export::full_color_metadata) =>
            {
                "mp4-444"
            }
            ("mp4" | "zip" | "gif", None) => format,
            (_, Some(_)) => return Err("Choose a supported MP4 chroma profile".into()),
            _ => return Err("Choose ZIP, Video or GIF".into()),
        };
        return exports::transfer(p, profile, size);
    }
    let mut state = workspace::editor(p)?;
    let frame = a["frame"]
        .as_u64()
        .unwrap_or_else(|| (state.playhead_sec * state.fps()).round() as u64);
    if frame > state.project.duration_frames {
        return Err("Frame outside the project".into());
    }
    let (label, mime, bytes) = source(a)?;
    let result = if tool == "font_upload" {
        if !mime.starts_with("font/") {
            return Err("Expected a font".into());
        }
        let id = a["layer_id"].as_str().ok_or("Missing text layer")?;
        state.select_siblings(vec![id.into()])?;
        let font = crate::fonts::add(&mut state, &label, bytes, id)?;
        json!({"layer_id":id,"font":font})
    } else {
        let id = if mime == "video/mp4" && matches!(tool, "audio_track_add" | "audio_clip_add") {
            if a.get("data_url").is_some() {
                crate::media::mp4::probe(&bytes)?;
                assets::save(&bytes, &mime)?;
            }
            let sound = crate::audio::soundtrack(&bytes)?;
            drop(bytes);
            crate::audio::insert(&mut state, &label, sound, frame)?
        } else if mime.starts_with("audio/") {
            crate::audio::insert(&mut state, &label, bytes, frame)?
        } else {
            if tool != "media_layer_add" || mime.starts_with("font/") {
                return Err("Expected matching media type".into());
            }
            let asset = crate::media::Asset::read(&label, bytes)?;
            if asset.duration_ms.is_some() != (mime == "video/mp4") {
                return Err("Invalid media type".into());
            }
            state.seek_frame(frame as i64);
            asset.insert(&eframe::egui::Context::default(), &mut state)?
        };
        assets::receipt(&state.project, &id)?
    };
    workspace::save(state)?;
    Ok(result)
}

pub(super) fn model_status(id: &str, cancel: bool) -> Result<Value, String> {
    let mut store = uploads()?;
    let u = store
        .iter()
        .find(|u| u.id == id && is_model(&u.mime))
        .ok_or("Unknown or expired model upload")?;
    let result = json!({"bytes":u.total,"received":u.received,"complete":u.total==u.received,"cancelled":cancel});
    if cancel {
        store.retain(|u| u.id != id);
    }
    Ok(result)
}

/// Copy one completed opaque .exojoint upload into a fresh anonymous file.
/// A separate native compiler validates this declarative ZIP; it is never
/// passed to a model importer or an arbitrary client-supplied path.
pub(super) fn exojoint_upload(id: &str, limit: u64) -> Result<fs::File, String> {
    let mut store = uploads()?;
    let u = store
        .iter_mut()
        .find(|u| u.id == id)
        .ok_or("Unknown or expired .exojoint upload")?;
    if u.received != u.total {
        return Err("Finish the .exojoint upload first".into());
    }
    if !matches!(
        u.mime.as_str(),
        "application/vnd.exomotion.exojoint+zip" | "application/zip" | "application/octet-stream"
    ) || !u.name.to_ascii_lowercase().ends_with(".exojoint")
        || u.total == 0
        || u.total as u64 > limit
    {
        return Err("Expected a completed .exojoint package within its byte limit".into());
    }
    let mut output = tempfile::tempfile().map_err(|_| "Temporary package storage unavailable")?;
    u.file
        .rewind()
        .map_err(|_| "Cannot read .exojoint upload")?;
    let count = std::io::copy(&mut (&mut u.file).take(u.total as u64 + 1), &mut output)
        .map_err(|_| "Cannot stage .exojoint upload")?;
    if count != u.total as u64 {
        return Err("Incomplete .exojoint upload".into());
    }
    output
        .rewind()
        .map_err(|_| "Cannot rewind .exojoint package")?;
    u.touched = Instant::now();
    Ok(output)
}

/// Copy only a completed opaque ZIP selected for private template import.
pub(super) fn template_zip_upload(id: &str, limit: u64) -> Result<fs::File, String> {
    let mut store = uploads()?;
    let u = store.iter_mut().find(|u| u.id == id)
        .ok_or("Unknown or expired private pack upload")?;
    if u.received != u.total || u.total == 0 || u.total as u64 > limit
        || !matches!(u.mime.as_str(), "application/zip" | "application/octet-stream")
        || !u.name.to_ascii_lowercase().ends_with(".zip")
    {
        return Err("Expected a complete bounded private pack ZIP upload".into());
    }
    let mut out = tempfile::tempfile().map_err(|_| "Temporary package storage unavailable")?;
    u.file.rewind().map_err(|_| "Cannot read private pack upload")?;
    let count = std::io::copy(&mut (&mut u.file).take(u.total as u64 + 1), &mut out)
        .map_err(|_| "Cannot stage private pack ZIP")?;
    if count != u.total as u64 {
        return Err("Incomplete private pack ZIP".into());
    }
    out.rewind().map_err(|_| "Cannot rewind private pack ZIP")?;
    u.touched = Instant::now();
    Ok(out)
}

// Never pass client paths or file URLs to a decoder. Use a private directory
// so sidecar resolution cannot see unrelated files, even on desktop.
pub(super) fn model_files(ids: &[Value]) -> Result<(String, crate::spatial::Model), String> {
    let dir = tempfile::tempdir().map_err(|_| "Temporary storage unavailable")?;
    let paths = stage_model_files(ids, dir.path())?;
    crate::spatial::import::load_with(&paths, true)
}

/// Stage only the selected completed opaque uploads into a fresh private directory.
/// Reusable story assets retain these exact originals after native validation.
pub(super) fn stage_model_files(ids: &[Value], dir: &Path) -> Result<Vec<PathBuf>, String> {
    if ids.is_empty() || ids.len() > 16 {
        return Err("Select 1–16 model uploads".into());
    }
    let mut paths = Vec::new();
    // Clone file descriptors, then release the upload registry before any
    // disk copies. Opaque IDs cannot be appended to once complete.
    let mut sources = Vec::new();
    {
        let mut store = uploads()?;
        for id in ids {
            let u = store
                .iter_mut()
                .find(|u| u.id == *id && is_model(&u.mime))
                .ok_or("Unknown or expired model upload")?;
            if u.received != u.total {
                return Err("Finish the upload first".into());
            }
            let name = &u.name;
            let stem = Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_uppercase();
            if matches!(stem.as_str(), "CON" | "AUX" | "PRN" | "NUL")
                || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit())
                || name.contains(['/', '\\', ':', '%'])
                || name.starts_with('.')
                || name.ends_with('.')
                || !matches!(
                    Path::new(name)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                    "" | "obj"
                        | "mtl"
                        | "glb"
                        | "gltf"
                        | "bin"
                        | "fbx"
                        | "blend"
                        | "rbxl"
                        | "rbxlx"
                        | "rbxm"
                        | "rbxmx"
                        | "rblx"
                        | "zip"
                        | "exomodel"
                )
            {
                return Err("Expected a plain model filename with extension".into());
            }
            let source = u.file.try_clone().map_err(|_| "Cannot read model upload")?;
            sources.push((dir.join(name), source, u.total));
            u.touched = Instant::now();
        }
    }
    staging_space(
        sources.iter().map(|(_, _, size)| size).sum(),
        exports::available(),
    )?;
    for (path, mut input, total) in sources {
        let mut output =
            fs::File::create_new(&path).map_err(|_| "Duplicate filename or staging unavailable")?;
        input.rewind().map_err(|_| "Cannot read model upload")?;
        let n =
            std::io::copy(&mut input, &mut output).map_err(|_| "Insufficient temporary storage")?;
        if n != total as u64 {
            return Err("Truncated model upload".into());
        }
        paths.push(path);
    }
    Ok(paths)
}
