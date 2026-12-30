use super::*;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_ARCHIVE: u64 = 16 * 1024 * 1024;
const MAX_EFFECTS: usize = 64;
static IO: Mutex<()> = Mutex::new(());
pub fn root() -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        Ok(PathBuf::from(
            "/storage/emulated/0/exocore/ExoMotion/effects",
        ))
    }
    #[cfg(not(target_os = "android"))]
    {
        let p = std::env::var_os("EXOMOTION_EFFECTS_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(|h| PathBuf::from(h).join("ExoMotion/effects"))
            })
            .ok_or("Choose an ExoMotion effects directory")?;
        fs::create_dir_all(&p).map_err(|e| format!("Effects directory unavailable: {e}"))?;
        if fs::symlink_metadata(&p)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_symlink()
        {
            return Err("Effects root may not be a symlink".into());
        }
        Ok(p)
    }
}

#[cfg(not(target_os = "android"))]
fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err("Effect file is not regular or exceeds size limit".into());
    }
    let mut out = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_FILE + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() as u64 > MAX_FILE {
        return Err("File too large".into());
    }
    Ok(out)
}
pub fn decode(files: BTreeMap<String, Vec<u8>>) -> Result<Source, String> {
    if files.len() > MAX_PASSES + 2
        || files
            .iter()
            .any(|(n, b)| !safe_name(n) || b.len() as u64 > MAX_FILE)
    {
        return Err("Invalid file names or limits".into());
    }
    let manifest: Manifest =
        serde_json::from_slice(files.get("effect.json").ok_or("Missing effect.json")?)
            .map_err(|e| e.to_string())?;
    let s = Source { manifest, files };
    s.validate()?;
    Ok(s)
}
#[cfg(not(target_os = "android"))]
fn load_dir(path: &Path) -> Result<Source, String> {
    if !fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("Effect folder is not a real directory".into());
    }
    let mut files = BTreeMap::new();
    for e in fs::read_dir(path).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let n = e.file_name().to_string_lossy().into_owned();
        if !safe_name(&n) || files.len() >= MAX_PASSES + 2 {
            return Err("Unsafe or excessive effect files".into());
        }
        files.insert(n, read_file(&e.path())?);
    }
    let s = decode(files)?;
    if path.file_name().and_then(|x| x.to_str()) != Some(&s.manifest.folder_name) {
        return Err("folderName does not match directory".into());
    }
    Ok(s)
}
pub fn scan() -> Result<(Vec<Source>, Vec<String>), String> {
    let _guard = IO.lock().map_err(|_| "Effect store unavailable")?;
    scan_at(&root()?)
}
#[cfg(not(target_os = "android"))]
fn scan_at(p: &Path) -> Result<(Vec<Source>, Vec<String>), String> {
    let mut candidates = Vec::new();
    let mut errors = Vec::new();
    let mut bytes = 0usize;
    for entry in fs::read_dir(p).map_err(|e| e.to_string())?.take(512) {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if !entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            continue;
        }
        match load_dir(&entry.path()) {
            Ok(s) => {
                bytes = bytes.saturating_add(s.files.values().map(Vec::len).sum::<usize>());
                if bytes > MAX_ARCHIVE as usize || candidates.len() >= MAX_EFFECTS {
                    return Err(
                        "Installed source budget exceeded; move unused effects out of the library"
                            .into(),
                    );
                }
                candidates.push((entry.metadata().ok().and_then(|m| m.modified().ok()), s))
            }
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.manifest.id.cmp(&b.1.manifest.id)));
    let mut counts = BTreeMap::new();
    for (_, s) in &candidates {
        *counts.entry(s.manifest.id.clone()).or_insert(0) += 1;
    }
    let mut results = Vec::new();
    for (_, s) in candidates {
        if counts[&s.manifest.id] > 1 {
            errors.push(format!("Duplicate ID {}", s.manifest.id))
        } else {
            results.push(s)
        }
    }
    Ok((results, errors))
}
#[cfg(target_os = "android")]
fn scan_at(_p: &Path) -> Result<(Vec<Source>, Vec<String>), String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let snapshot = crate::android::effects_scan()?;
    let folders = snapshot["folders"]
        .as_array()
        .ok_or("Invalid SAF library response")?;
    if folders.len() > MAX_EFFECTS {
        return Err("Installed source count limit".into());
    }
    let mut errors: Vec<String> = snapshot["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let mut sources = vec![];
    let mut bytes = 0usize;
    for folder in folders {
        let result = (|| -> Result<Source, String> {
            let name = folder["folder"].as_str().ok_or("Missing folder name")?;
            let mut files = BTreeMap::new();
            for (n, v) in folder["files"].as_object().ok_or("Missing files")? {
                let data = STANDARD
                    .decode(v.as_str().ok_or("Invalid source data")?)
                    .map_err(|e| e.to_string())?;
                bytes = bytes.saturating_add(data.len());
                if bytes > MAX_ARCHIVE as usize {
                    return Err("Installed source budget exceeded".into());
                }
                files.insert(n.clone(), data);
            }
            let s = decode(files)?;
            if s.manifest.folder_name != name {
                return Err("Folder name mismatch".into());
            }
            Ok(s)
        })();
        match result {
            Ok(s) => sources.push(s),
            Err(e) => errors.push(format!("{}: {e}", folder["folder"])),
        }
    }
    let mut ids = BTreeMap::new();
    for s in &sources {
        *ids.entry(s.manifest.id.clone()).or_insert(0) += 1;
    }
    sources.retain(|s| {
        if ids[&s.manifest.id] > 1 {
            errors.push(format!("Duplicate ID {}", s.manifest.id));
            false
        } else {
            true
        }
    });
    Ok((sources, errors))
}

pub fn lookup(id: &str) -> Result<Source, String> {
    if !safe_name(id) {
        return Err("Unsafe effect ID".into());
    }
    scan()?
        .0
        .into_iter()
        .find(|s| s.manifest.id == id)
        .ok_or_else(|| format!("Missing Effect: {id}"))
}
pub fn package(sources: &[Source]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("manifest.json", opt)
        .map_err(|e| e.to_string())?;
    zip.write_all(br#"{"format":"exoplugins","version":1}"#)
        .map_err(|e| e.to_string())?;
    let mut size = 0usize;
    if sources.is_empty() || sources.len() > MAX_EFFECTS {
        return Err("Invalid collection size".into());
    }
    for s in sources {
        s.validate()?;
        for (n, b) in &s.files {
            size = size.saturating_add(b.len());
            if size > MAX_ARCHIVE as usize {
                return Err("Expanded package too large".into());
            }
            zip.start_file(format!("effects/{}/{n}", s.manifest.folder_name), opt)
                .map_err(|e| e.to_string())?;
            zip.write_all(b).map_err(|e| e.to_string())?;
        }
    }
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    if bytes.len() as u64 > MAX_ARCHIVE {
        return Err("Package too large".into());
    }
    Ok(bytes)
}
pub fn unpack(bytes: &[u8]) -> Result<Vec<Source>, String> {
    if bytes.len() as u64 > MAX_ARCHIVE {
        return Err("ZIP too large".into());
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if z.len() > MAX_EFFECTS * (MAX_PASSES + 4) + 4 {
        return Err("Too many ZIP entries".into());
    }
    let mut groups: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    let mut total = 0u64;
    let mut paths = BTreeSet::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let n = f.name().trim_end_matches('/').to_owned();
        let parts = n.split('/').collect::<Vec<_>>();
        if !parts.iter().all(|v| safe_name(v))
            || !paths.insert(n.to_ascii_lowercase())
            || f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
        {
            return Err("Unsafe or duplicate ZIP entry".into());
        }
        if f.is_dir() {
            continue;
        }
        total = total.checked_add(f.size()).ok_or("ZIP overflow")?;
        if total > MAX_ARCHIVE || f.size() > MAX_FILE {
            return Err("ZIP expanded size limit".into());
        }
        if n == "manifest.json" {
            let mut b = Vec::new();
            f.take(MAX_FILE + 1)
                .read_to_end(&mut b)
                .map_err(|e| e.to_string())?;
            let m: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
            if m["format"] != "exoplugins" || m["version"] != 1 {
                return Err("Unsupported package manifest".into());
            }
            continue;
        }
        let (folder, file) = match parts.as_slice() {
            [file] => ("", *file),
            [folder, file] => (*folder, *file),
            ["effects", folder, file] => (*folder, *file),
            ["ExoMotion", "effects", folder, file] => (*folder, *file),
            _ => return Err("Unsupported ZIP layout".into()),
        };
        let mut data = vec![];
        f.by_ref()
            .take(MAX_FILE + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 != f.size() {
            return Err("Invalid ZIP entry length".into());
        }
        if groups
            .entry(folder.to_owned())
            .or_default()
            .insert(file.to_owned(), data)
            .is_some()
        {
            return Err("Duplicate normalized file".into());
        }
    }
    if groups.is_empty() || groups.len() > MAX_EFFECTS {
        return Err("No effects or too many effects".into());
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut out = vec![];
    for (folder, files) in groups {
        let s = decode(files)?;
        if (!folder.is_empty() && folder != s.manifest.folder_name)
            || !ids.insert(s.manifest.id.clone())
            || !names.insert(s.manifest.folder_name.to_ascii_lowercase())
        {
            return Err("Duplicate ID or folder mismatch".into());
        }
        out.push(s)
    }
    Ok(out)
}
/// Validate and actually render every package before writing any authoritative files.
pub fn install(sources: &[Source], update: bool) -> Result<Vec<String>, String> {
    if sources.is_empty() || sources.len() > MAX_EFFECTS {
        return Err("Invalid collection size".into());
    }
    let mut prepared = sources.to_vec();
    for s in &mut prepared {
        s.validate()?;
        let mut instance = s.manifest.instance();
        instance
            .parameters
            .extend(s.manifest.thumbnail_values.clone());
        let rendered = render(s, &sample(), &instance, 13., 30., 1.)?;
        if s.manifest.thumbnail.is_none() {
            let thumb =
                image::imageops::resize(&rendered, 160, 100, image::imageops::FilterType::Triangle);
            s.manifest.thumbnail = Some("thumbnail.webp".into());
            s.files.insert("thumbnail.webp".into(), webp(&thumb)?);
            s.files.insert(
                "effect.json".into(),
                serde_json::to_vec_pretty(&s.manifest).map_err(|e| e.to_string())?,
            );
        }
        s.validate()?;
    }
    let sources = prepared.as_slice();
    let _guard = IO.lock().map_err(|_| "Effect store unavailable")?;
    let p = root()?;
    let (existing, errors) = scan_at(&p)?;
    if !errors.is_empty() && update {
        return Err("Resolve invalid folders before updating".into());
    }
    let mut ids = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    for s in sources {
        let m = &s.manifest;
        if !ids.insert(m.id.clone()) || !dirs.insert(m.folder_name.to_ascii_lowercase()) {
            return Err("Duplicate ID or folder".into());
        }
        let old = existing.iter().find(|e| e.manifest.id == m.id);
        #[cfg(not(target_os = "android"))]
        let folder_exists = p.join(&m.folder_name).exists();
        #[cfg(target_os = "android")]
        let folder_exists = existing
            .iter()
            .any(|e| e.manifest.folder_name.eq_ignore_ascii_case(&m.folder_name));
        if folder_exists || old.is_some() {
            let old = old.ok_or("Folder exists but does not contain matching valid ID")?;
            if !update
                || old.manifest.folder_name != m.folder_name
                || old.manifest.version_code >= m.version_code
            {
                return Err(
                    "Conflict: update requires matching folder and higher versionCode".into(),
                );
            }
            if old.manifest.parameters.iter().enumerate().any(|(i, a)| {
                !m.parameters.get(i).is_some_and(|b| {
                    a.id == b.id
                        && a.kind == b.kind
                        && b.min <= a.min
                        && b.max >= a.max
                        && (!a.animatable || b.animatable)
                        && b.options.starts_with(&a.options)
                })
            }) {
                return Err("Update would break existing parameter values/keyframes".into());
            }
        }
    }
    let existing_bytes: usize = existing
        .iter()
        .filter(|old| !sources.iter().any(|new| new.manifest.id == old.manifest.id))
        .flat_map(|s| s.files.values())
        .map(Vec::len)
        .sum();
    let new_bytes: usize = sources
        .iter()
        .flat_map(|s| s.files.values())
        .map(Vec::len)
        .sum();
    let replaced = existing
        .iter()
        .filter(|old| sources.iter().any(|new| new.manifest.id == old.manifest.id))
        .count();
    if existing_bytes.saturating_add(new_bytes) > MAX_ARCHIVE as usize
        || existing.len() + sources.len() - replaced > MAX_EFFECTS
    {
        return Err("Installed source budget exceeded".into());
    }
    #[cfg(not(target_os = "android"))]
    commit_fs(&p, sources)?;
    #[cfg(target_os = "android")]
    {
        let mut expected = serde_json::Map::new();
        for old in &existing {
            if sources.iter().any(|s| s.manifest.id == old.manifest.id) {
                expected.insert(
                    old.manifest.folder_name.clone(),
                    json!({"id":old.manifest.id,"versionCode":old.manifest.version_code}),
                );
            }
        }
        crate::android::effects_install(&package(sources)?, &Value::Object(expected))?;
    }
    drop(_guard);
    invalidate();
    Ok(sources.iter().map(|s| s.manifest.id.clone()).collect())
}
#[cfg(not(target_os = "android"))]
fn commit_fs(p: &Path, sources: &[Source]) -> Result<(), String> {
    // Stage on same volume. In-process rollback preserves working sources
    // if a rename fails; crash recovery is documented as pending.
    let staging = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(&p)
        .map_err(|e| e.to_string())?;
    for s in sources {
        let folder = staging.path().join(&s.manifest.folder_name);
        fs::create_dir(&folder).map_err(|e| e.to_string())?;
        for (n, b) in &s.files {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(folder.join(n))
                .map_err(|e| e.to_string())?;
            f.write_all(b)
                .and_then(|_| f.sync_all())
                .map_err(|e| e.to_string())?;
        }
    }
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    let result = (|| -> Result<(), String> {
        for (i, s) in sources.iter().enumerate() {
            let n = &s.manifest.folder_name;
            let dest = p.join(n);
            let backup = if dest.exists() {
                let b = staging.path().join(format!(".previous-{i}"));
                fs::rename(&dest, &b).map_err(|e| e.to_string())?;
                Some(b)
            } else {
                None
            };
            done.push((dest.clone(), backup));
            fs::rename(staging.path().join(n), &dest).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for (dest, backup) in done.into_iter().rev() {
            if dest.exists() {
                let _ = fs::remove_dir_all(&dest);
            }
            if let Some(b) = backup {
                if fs::rename(&b, &dest).is_err() {
                    let preserved = staging.keep();
                    return Err(format!("{e}; recovery required in {}", preserved.display()));
                }
            }
        }
        return Err(e);
    }
    Ok(())
}

type Snapshot = (std::time::Instant, PathBuf, Result<Vec<Source>, String>);
static CACHE: Mutex<Option<Snapshot>> = Mutex::new(None);
pub fn invalidate() {
    if let Ok(mut c) = CACHE.lock() {
        *c = None;
    }
}
fn cached_projection<T>(id: &str, project: impl FnOnce(&Source) -> T) -> Result<T, String> {
    if !safe_name(id) {
        return Err("Unsafe effect ID".into());
    }
    let root = root()?;
    let mut c = CACHE.lock().map_err(|_| "Effect cache unavailable")?;
    if c.as_ref()
        .is_none_or(|(t, p, _)| t.elapsed().as_millis() > 1500 || p != &root)
    {
        *c = Some((
            std::time::Instant::now(),
            root.clone(),
            scan_at(&root).map(|(sources, _)| sources),
        ));
    }
    c.as_ref()
        .unwrap()
        .2
        .as_ref()
        .map_err(Clone::clone)?
        .iter()
        .find(|s| s.manifest.id == id)
        .map(project)
        .ok_or_else(|| format!("Missing Effect: {id}"))
}
pub fn lookup_cached(id: &str) -> Result<Source, String> {
    cached_projection(id, Source::clone)
}

/// Inspect controls without cloning shader binaries or thumbnails every UI frame.
pub fn manifest_cached(id: &str) -> Result<Manifest, String> {
    cached_projection(id, |s| s.manifest.clone())
}
pub fn catalog_cached() -> Result<Vec<Source>, String> {
    let root = root()?;
    let mut c = CACHE.lock().map_err(|_| "Effect cache unavailable")?;
    if c.as_ref()
        .is_none_or(|(t, p, _)| t.elapsed().as_millis() > 1500 || p != &root)
    {
        *c = Some((
            std::time::Instant::now(),
            root.clone(),
            scan_at(&root).map(|(sources, _)| sources),
        ));
    }
    c.as_ref().unwrap().2.clone()
}
