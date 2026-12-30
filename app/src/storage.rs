//! Durable app-owned effect/template roots. Android uses the actual package's
//! internal files directory for both processes; no media indexing or SAF grant
//! is needed for normal saves/downloads.
use std::{
    fs,
    path::{Path, PathBuf},
};

fn ensure_directory(path: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(path).map_err(|e| format!("Storage directory unavailable: {e}"))?;
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("Storage root must be a real directory".into());
    }
    Ok(path.to_path_buf())
}

#[cfg(not(target_os = "android"))]
fn desktop_root(variable: &str, kind: &str) -> Result<PathBuf, String> {
    let path = std::env::var_os(variable)
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join("ExoMotion").join(kind))
        })
        .ok_or_else(|| format!("Choose an ExoMotion {kind} directory"))?;
    ensure_directory(&path)
}

#[cfg(target_os = "android")]
fn android_root(kind: &str) -> Result<PathBuf, String> {
    ensure_directory(&crate::android::app_files_dir()?.join(kind))
}

pub(crate) fn effects_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    return android_root("effects");
    #[cfg(not(target_os = "android"))]
    return desktop_root("EXOMOTION_EFFECTS_DIR", "effects");
}

pub(crate) fn templates_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    return android_root("templates");
    #[cfg(not(target_os = "android"))]
    return desktop_root("EXOMOTION_TEMPLATES_DIR", "templates");
}

/// User-created story assets are independent of downloaded catalog templates.
pub(crate) fn story_assets_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    let base = ensure_directory(&crate::android::app_files_dir()?)?;
    #[cfg(target_os = "android")]
    let base = ensure_directory(&ensure_directory(&base.join("exocore"))?.join("ExoMotion"))?;
    #[cfg(not(target_os = "android"))]
    let base = ensure_directory(&crate::server::projects_dir())?;
    let animation = ensure_directory(&base.join("Exocore-arts-animation"))?;
    ensure_directory(&animation.join("new"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roots_created_without_overwriting_data() {
        let temp = tempfile::tempdir().unwrap();
        let effects = temp.path().join("effects");
        assert_eq!(ensure_directory(&effects).unwrap(), effects);
        fs::write(effects.join("keep.txt"), b"existing").unwrap();
        ensure_directory(&effects).unwrap();
        assert_eq!(fs::read(effects.join("keep.txt")).unwrap(), b"existing");
        let templates = temp.path().join("templates");
        ensure_directory(&templates).unwrap();
        assert!(templates.is_dir());
        assert_ne!(effects, templates);
    }
    #[cfg(unix)]
    #[test]
    fn symlink_roots_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("real");
        fs::create_dir(&real).unwrap();
        let link = temp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(ensure_directory(&link).is_err());
        assert!(ensure_directory(&real).is_ok());
    }
}
