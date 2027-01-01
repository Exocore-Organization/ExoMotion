//! User-selected private folder packs. No network, path-taking MCP calls,
//! arbitrary archive extraction or publisher code execution.
use super::*;
use std::io::{Seek, SeekFrom};

pub(super) const SOURCE: &str = "Local";
pub(super) const REPOSITORY: &str = "local-template";
const MANIFEST: &str = "exo-folder.json";
const ZIP_LIMIT: u64 = 64 << 20;
const ZIP_EXPANDED_LIMIT: u64 = PACKAGE_BYTES + OPTIONAL_CACHE_BYTES + 2 * CATALOG_BYTES;
const ZIP_MEMBERS_LIMIT: usize = (OPTIONAL_FILES + FOLDER_FILES + 2) * 8;

// Bound copies independently of archive metadata and rehash every staged
// member in stage_complete_pack. Never read unrelated source files.
fn copy_exact(input: impl Read, limit: u64, out: &Path) -> Result<(), String> {
    let mut dest = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(out)
        .map_err(io_error)?;
    let n = std::io::copy(&mut input.take(limit + 1), &mut dest).map_err(io_error)?;
    if n != limit {
        return Err("Local template member size mismatch".into());
    }
    dest.sync_all().map_err(io_error)
}

const COLLECTION_LIMIT: usize = 16;

fn records(manifest: &[u8]) -> Result<Vec<Record>, String> {
    let entries = parse_manifest(manifest)?;
    if entries.is_empty() || entries.len() > COLLECTION_LIMIT {
        return Err("Choose a collection containing 1–16 private folder packs".into());
    }
    if entries.iter().any(|entry| !entry.is_folder()) {
        return Err("A private pack must use the verified folder format".into());
    }
    let revision = format!("{:x}", Sha256::digest(manifest))[..40].to_owned();
    Ok(entries.into_iter().map(|entry| Record {
        source: SOURCE.into(),
        repository: REPOSITORY.into(),
        revision: revision.clone(),
        entry,
        generation: None,
    }).collect())
}

fn record(manifest: &[u8]) -> Result<Record, String> {
    let mut targets = records(manifest)?;
    if targets.len() != 1 {
        return Err("Use a ZIP to import multiple private folder packs".into());
    }
    Ok(targets.pop().unwrap())
}

// Stage and authenticate every pack before any is committed. Each generation
// remains independently transactional; disk errors during publication report
// precisely how many succeeded. No nested archives or arbitrary extraction.
fn install_records(
    root: &Path,
    targets: Vec<Record>,
    mut copy: impl FnMut(&Record, &str, u64, &Path) -> Result<(), String>,
) -> Result<Value, String> {
    let _guard = lock(root)?;
    let existing = installed(root);
    let additions = targets.iter().filter(|t| !existing.iter().any(|r| r.id() == t.id())).count();
    if existing.iter().filter(|r| r.is_local()).count() + additions > TEMPLATE_LIMIT {
        return Err("Private template count limit exceeded; remove an unused pack first".into());
    }
    let mut staged = Vec::with_capacity(targets.len());
    for target in targets {
        let previous = existing.iter().find(|r| r.id() == target.id()).cloned();
        if let Some(old) = &previous {
            if semver::Version::parse(&target.entry.version).map_err(io_error)?
                < semver::Version::parse(&old.entry.version).map_err(io_error)?
            {
                return Err(format!("Cannot downgrade installed private pack: {}", target.entry.name));
            }
        }
        let stage = tempfile::tempdir_in(root).map_err(io_error)?;
        let prefix = format!("{REPOSITORY}://{}/", target.entry.folder);
        let progress = Progress::new(&target.id());
        if let Ok(mut last) = LAST_DOWNLOAD.lock() {
            *last = Some(progress.clone());
        }
        let mut fetch = |url: &str, size: u64, out: &Path| {
            let relative = url.strip_prefix(&prefix).ok_or("Invalid local pack member")?;
            if !relative_path(relative) {
                return Err("Invalid local pack path".into());
            }
            copy(&target, relative, size, out)
        };
        if let Err(error) = stage_complete_pack(&target, stage.path(), None, root, &mut fetch, &progress) {
            progress.phase("failed");
            return Err(format!("{}: {error}; no new packs installed", target.entry.name));
        }
        staged.push((target, previous, stage, progress));
    }
    let count = staged.len();
    let mut rows = Vec::with_capacity(count);
    for (target, previous, stage, progress) in staged {
        if let Ok(mut last) = LAST_DOWNLOAD.lock() {
            *last = Some(progress.clone());
        }
        progress.phase("installing");
        match commit_pack(root, target, previous, stage.path()) {
            Ok(target) => {
                progress.phase("complete");
                rows.push(row(root, &target, Some(&target)));
            }
            Err(error) => {
                progress.phase("failed");
                return Err(format!("Installed {} of {count} packs: {error}. Reimport to retry remaining packs.", rows.len()));
            }
        }
    }
    if count == 1 {
        return Ok(rows.pop().unwrap());
    }
    Ok(json!({"name": format!("{} private packs", count), "local":true,
        "packReady":true,"status":"installed","installedCount":count,"templates":rows}))
}

fn install_record(
    root: &Path,
    target: Record,
    mut copy: impl FnMut(&str, u64, &Path) -> Result<(), String>,
) -> Result<Value, String> {
    install_records(root, vec![target], |_, relative, limit, out| copy(relative, limit, out))
}

pub(super) fn folder(root: &Path, source: &Path) -> Result<Value, String> {
    if !source.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Select a private pack folder containing exo-folder.json".into());
    }
    let source = source.canonicalize().map_err(io_error)?;
    let manifest_path = checked_path(&source, MANIFEST, false)?;
    let target = record(&bounded_read(&manifest_path, CATALOG_BYTES)?)?;
    let package = source.join(&target.entry.folder);
    if !package.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Missing private pack folder beside exo-folder.json".into());
    }
    install_record(root, target, move |relative, limit, out| {
        let path = checked_path(&package, relative, false)?;
        if !path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == limit)
            || !path.canonicalize().map_err(io_error)?.starts_with(&package)
        {
            return Err(format!("Missing or unsafe private pack file: {relative}"));
        }
        copy_exact(fs::File::open(path).map_err(io_error)?, limit, out)
    })
}

fn preflight(file: &mut fs::File, size: u64) -> Result<usize, String> {
    let mut header = [0u8; 4];
    file.rewind().map_err(io_error)?;
    file.read_exact(&mut header).map_err(io_error)?;
    if header != *b"PK\x03\x04" {
        return Err("Expected an ordinary private pack ZIP".into());
    }
    // Validate the central directory before ZipArchive allocates its table.
    let tail_len = size.min(65_557) as usize;
    let mut tail = vec![0u8; tail_len];
    file.seek(SeekFrom::End(-(tail_len as i64))).map_err(io_error)?;
    file.read_exact(&mut tail).map_err(io_error)?;
    let get16 = |buf: &[u8], at: usize| u16::from_le_bytes(buf[at..at + 2].try_into().unwrap());
    let get32 = |buf: &[u8], at: usize| u32::from_le_bytes(buf[at..at + 4].try_into().unwrap());
    let offset = (0..=tail.len() - 22).rev().find(|i| {
        tail[*i..*i + 4] == *b"PK\x05\x06" && *i + 22 + get16(&tail, *i + 20) as usize == tail.len()
    }).ok_or("Missing ZIP central directory")?;
    let end = &tail[offset..];
    let count = get16(end, 10) as usize;
    let cd_size = get32(end, 12) as u64;
    let cd_offset = get32(end, 16) as u64;
    if get16(end,4) != 0 || get16(end,6) != 0 || get16(end,8) as usize != count
        || count == 0 || count > ZIP_MEMBERS_LIMIT
        || cd_size == 0 || cd_size > (4 << 20)
        || cd_offset + cd_size != size - tail_len as u64 + offset as u64 {
        return Err("Invalid or oversized ZIP directory; ZIP64/multi-disk packs are unsupported".into());
    }
    file.rewind().map_err(io_error)?;
    Ok(count)
}

pub(super) fn zip(root: &Path, mut source: fs::File) -> Result<Value, String> {
    let bytes = source.metadata().map_err(io_error)?.len();
    if !(22..=ZIP_LIMIT).contains(&bytes) {
        return Err("Private pack ZIP exceeds the 64 MiB compressed limit".into());
    }
    let expected_count = preflight(&mut source, bytes)?;
    let mut archive = ::zip::ZipArchive::new(source).map_err(|_| "Invalid private pack ZIP")?;
    if archive.len() != expected_count {
        return Err("Private pack ZIP has an invalid member count".into());
    }
    let mut names = BTreeMap::<String, usize>::new();
    let mut all_names = BTreeSet::new();
    let mut prefixes = BTreeMap::<String, String>::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(io_error)?;
        let raw = std::str::from_utf8(file.name_raw()).map_err(|_| "Invalid ZIP filename")?;
        let directory = file.is_dir();
        let name = if directory { raw.strip_suffix('/').unwrap_or(raw) } else { raw };
        let kind = file.unix_mode().map(|m| m & 0o170000).unwrap_or(0);
        if !relative_path(name)
            || !all_names.insert(name.to_ascii_lowercase())
            || (directory && (file.size() != 0 || !matches!(kind, 0 | 0o040000)))
            || (!directory && !matches!(kind, 0 | 0o100000))
            || file.size() > PACKAGE_BYTES
        {
            return Err("Unsafe, duplicate or oversized private ZIP member".into());
        }
        for (end, _) in name.match_indices('/').chain(std::iter::once((name.len(), ""))) {
            let prefix = &name[..end];
            if prefixes
                .insert(prefix.to_ascii_lowercase(), prefix.to_owned())
                .is_some_and(|old| old != prefix)
            {
                return Err("Ambiguous case-alias in private pack ZIP".into());
            }
        }
        if !directory {
            names.insert(name.to_owned(), i);
            total = total.saturating_add(file.size());
        }
    }
    if total > ZIP_EXPANDED_LIMIT || !unique_paths(names.keys().map(String::as_str)) {
        return Err("Invalid or oversized expanded private pack ZIP".into());
    }
    // Reject directories under a member named as a file, even if that
    // directory contains no files.
    let lower_files: BTreeSet<_> = names.keys().map(|name| name.to_ascii_lowercase()).collect();
    for path in &all_names {
        if path.match_indices('/').any(|(i, _)| lower_files.contains(&path[..i])) {
            return Err("Ambiguous file/directory alias in private pack ZIP".into());
        }
    }
    let mut manifest = Vec::new();
    {
        let file = archive.by_index(*names.get(MANIFEST).ok_or("ZIP must contain exo-folder.json at its root")?)
            .map_err(io_error)?;
        if !(1..=CATALOG_BYTES).contains(&file.size()) {
            return Err("Invalid local template manifest size".into());
        }
        file.take(CATALOG_BYTES + 1).read_to_end(&mut manifest).map_err(io_error)?;
        if manifest.len() as u64 > CATALOG_BYTES {
            return Err("Oversized local template manifest".into());
        }
    }
    let targets = records(&manifest)?;
    install_records(root, targets, move |target, relative, limit, out| {
        let name = format!("{}/{relative}", target.entry.folder);
        let file = archive.by_index(*names.get(&name).ok_or_else(|| format!("Missing private pack member: {relative}"))?)
            .map_err(io_error)?;
        if file.size() != limit {
            return Err("Private ZIP member size mismatch".into());
        }
        copy_exact(file, limit, out)
    })
}

pub(super) fn from_path(root: &Path, source: &Path) -> Result<Value, String> {
    let metadata = source.symlink_metadata().map_err(io_error)?;
    if metadata.is_dir() {
        folder(root, source)
    } else if metadata.is_file() {
        zip(root, fs::File::open(source).map_err(io_error)?)
    } else {
        Err("Choose a private folder or ordinary ZIP file".into())
    }
}
