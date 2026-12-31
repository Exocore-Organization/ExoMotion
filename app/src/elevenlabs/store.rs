//! Credentials live outside the project/library. Do not derive Debug on secrets.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zeroize::Zeroize;

const MAX_VAULT: usize = 64 * 1024;
pub const MAX_PROFILES: usize = 32;
pub const MAX_CHARS: usize = 2000;
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub(super) struct Profile {
    pub id: String,
    pub label: String,
    key: String,
    pub mcp_enabled: bool,
}
impl Profile {
    pub(super) fn key(&self) -> &str {
        &self.key
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileInfo {
    pub id: String,
    pub label: String,
    pub mcp_enabled: bool,
    pub active: bool,
}

#[derive(Serialize, Deserialize)]
struct Vault {
    version: u32,
    profiles: Vec<Profile>,
    active: Option<String>,
}
impl Default for Vault {
    fn default() -> Self {
        Self {
            version: VERSION,
            profiles: Vec::new(),
            active: None,
        }
    }
}
impl Vault {
    fn info(&self) -> Vec<ProfileInfo> {
        self.profiles
            .iter()
            .map(|p| ProfileInfo {
                id: p.id.clone(),
                label: p.label.clone(),
                mcp_enabled: p.mcp_enabled,
                active: self.active.as_deref() == Some(&p.id),
            })
            .collect()
    }
}

#[cfg(test)]
thread_local! {
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn with_test_vault(run: impl FnOnce()) {
    struct Reset(PathBuf);
    impl Drop for Reset {
        fn drop(&mut self) {
            TEST_ROOT.with(|root| *root.borrow_mut() = None);
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(crate::state::unique_id("voice-vault-http-test"));
    TEST_ROOT.with(|root| *root.borrow_mut() = Some(path.clone()));
    let _reset = Reset(path);
    run();
}

fn root() -> Result<PathBuf, String> {
    #[cfg(test)]
    if let Some(root) = TEST_ROOT.with(|root| root.borrow().clone()) {
        return Ok(root);
    }
    #[cfg(target_os = "android")]
    let base = crate::android::voice_private_dir()?;
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("Local application data directory unavailable")?
        .join("Exocore")
        .join("ExoMotion");
    #[cfg(all(not(windows), not(target_os = "android")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| Path::new(path).is_absolute())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".config"))
        })
        .ok_or("Private configuration directory unavailable")?
        .join("exomotion");
    Ok(base.join("voice-credentials"))
}

fn generic(_: impl std::fmt::Display) -> String {
    "Cannot access private ElevenLabs credential storage".into()
}
fn dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(generic)?;
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Invalid private credential directory".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(generic)?;
    }
    Ok(())
}
fn lock_at(root: &Path, filename: &str, wait: bool) -> Result<fs::File, String> {
    dir(root)?;
    let path = root.join(filename);
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err("Invalid credential lock file".into());
    }
    let mut opts = fs::OpenOptions::new();
    opts.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(path).map_err(generic)?;
    if wait {
        file.lock().map_err(generic)?;
    } else {
        file.try_lock()
            .map_err(|_| "Voice generation is busy. Wait for the active request.")?;
    }
    Ok(file)
}
/// Across both Android processes and all desktop MCP clients.
pub(super) fn generation_lock() -> Result<fs::File, String> {
    lock_at(&root()?, "generation.lock", false)
}

#[cfg(target_os = "android")]
fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    crate::android::voice_vault_crypto(data, encrypt)
}

#[cfg(windows)]
fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data
            .len()
            .try_into()
            .map_err(|_| "Credential vault too large")?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: valid buffers for the scoped call; DPAPI returns a LocalAlloc buffer.
    let ok = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 || output.pbData.is_null() {
        return Err("Windows credential protection unavailable".into());
    }
    let n = output.cbData as usize;
    // SAFETY: successful DPAPI call yielded this length and pointer. Clear before free.
    let result = unsafe {
        let raw = std::slice::from_raw_parts_mut(output.pbData, n);
        let copy = (n <= MAX_VAULT).then(|| raw.to_vec());
        raw.zeroize();
        LocalFree(output.pbData.cast());
        copy
    };
    result.ok_or_else(|| "Credential vault exceeds its limit".into())
}

// Portable Unix desktop fallback: no keyring/DBus daemon required. Do not
// misrepresent this as encryption. Directory 0700 and file 0600 are enforced.
#[cfg(all(not(windows), not(target_os = "android")))]
fn protect(data: &[u8], _encrypt: bool) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

pub fn storage_note() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "Android Keystore • encrypted, app-private, excluded from backup"
    }
    #[cfg(windows)]
    {
        "Windows DPAPI • encrypted for your Windows account"
    }
    #[cfg(all(not(windows), not(target_os = "android")))]
    {
        "Private local file (owner-only permissions; not encrypted at rest)"
    }
}

fn valid_key(key: &str) -> bool {
    (16..=256).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn valid_label(label: &str) -> bool {
    !label.trim().is_empty()
        && !label.to_ascii_lowercase().starts_with("sk_")
        && label.chars().count() <= 64
        && !label.chars().any(char::is_control)
}
fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
fn read(root: &Path) -> Result<Vault, String> {
    let path = root.join("elevenlabs.vault");
    let m = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vault::default()),
        Err(e) => return Err(generic(e)),
    };
    if !m.is_file() || m.len() > MAX_VAULT as u64 {
        return Err("Invalid ElevenLabs credential vault".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if m.permissions().mode() & 0o077 != 0 {
            return Err("Private credential file has unsafe permissions".into());
        }
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .map_err(generic)?
        .take(MAX_VAULT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(generic)?;
    if data.len() > MAX_VAULT {
        data.zeroize();
        return Err("Credential vault exceeds its limit".into());
    }
    let clear = protect(&data, false);
    data.zeroize();
    let mut clear = clear?;
    let vault: Result<Vault, _> = serde_json::from_slice(&clear);
    clear.zeroize();
    let vault = vault.map_err(|_| "Invalid or inaccessible ElevenLabs credential vault")?;
    let mut ids = std::collections::HashSet::new();
    if vault.version != VERSION
        || vault.profiles.len() > MAX_PROFILES
        || vault.profiles.iter().any(|p| {
            !valid_id(&p.id) || !ids.insert(&p.id) || !valid_label(&p.label) || !valid_key(&p.key)
        })
        || vault.active.as_ref().is_some_and(|id| !ids.contains(id))
    {
        return Err("Invalid ElevenLabs credential vault".into());
    }
    Ok(vault)
}
fn write(root: &Path, vault: &Vault) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(vault).map_err(|_| "Cannot encode credential vault")?;
    let sealed = protect(&bytes, true);
    bytes.zeroize();
    let mut sealed = sealed?;
    if sealed.len() > MAX_VAULT {
        sealed.zeroize();
        return Err("Credential vault exceeds its limit".into());
    }
    let result = (|| -> Result<(), String> {
        let mut file = tempfile::NamedTempFile::new_in(root).map_err(generic)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.as_file()
                .set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(generic)?;
        }
        file.write_all(&sealed).map_err(generic)?;
        file.as_file().sync_all().map_err(generic)?;
        file.persist(root.join("elevenlabs.vault"))
            .map_err(|_| "Cannot save ElevenLabs profiles")?;
        Ok(())
    })();
    sealed.zeroize();
    result
}
fn change<T>(root: &Path, f: impl FnOnce(&mut Vault) -> Result<T, String>) -> Result<T, String> {
    let _guard = lock_at(root, "profiles.lock", true)?;
    let mut vault = read(root)?;
    let out = f(&mut vault)?;
    write(root, &vault)?;
    Ok(out)
}
fn list_at(root: &Path) -> Result<Vec<ProfileInfo>, String> {
    let _guard = lock_at(root, "profiles.lock", true)?;
    Ok(read(root)?.info())
}
pub fn list() -> Result<Vec<ProfileInfo>, String> {
    list_at(&root()?)
}
fn add_at(root: &Path, label: &str, mut key: String, enabled: bool) -> Result<ProfileInfo, String> {
    let label = label.trim();
    if !valid_label(label) || !valid_key(&key) || label == key {
        key.zeroize();
        return Err("Enter a profile name and a valid API key".into());
    }
    let result = change(root, |v| {
        if v.profiles.len() == MAX_PROFILES {
            return Err("Maximum saved profiles reached".into());
        }
        if v.profiles
            .iter()
            .any(|p| p.label.eq_ignore_ascii_case(label) || p.key == key)
        {
            return Err("A profile with this name or key already exists".into());
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| "Cannot create profile identifier")?;
        let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
        v.profiles.push(Profile {
            id: id.clone(),
            label: label.into(),
            key: std::mem::take(&mut key),
            mcp_enabled: enabled,
        });
        v.active = Some(id.clone());
        Ok(ProfileInfo {
            id,
            label: label.into(),
            mcp_enabled: enabled,
            active: true,
        })
    });
    key.zeroize();
    result
}
pub fn add(label: &str, mut key: String, enabled: bool) -> Result<ProfileInfo, String> {
    match root() {
        Ok(path) => add_at(&path, label, key, enabled),
        Err(e) => {
            key.zeroize();
            Err(e)
        }
    }
}
pub fn set_active(id: &str) -> Result<(), String> {
    change(&root()?, |v| {
        if !v.profiles.iter().any(|p| p.id == id) {
            return Err("Unknown voice profile".into());
        }
        v.active = Some(id.into());
        Ok(())
    })
}
pub fn set_mcp(id: &str, enabled: bool) -> Result<(), String> {
    change(&root()?, |v| {
        v.profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or("Unknown voice profile")?
            .mcp_enabled = enabled;
        Ok(())
    })
}
pub fn remove(id: &str) -> Result<(), String> {
    change(&root()?, |v| {
        let index = v
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or("Unknown voice profile")?;
        v.profiles.remove(index);
        if v.active.as_deref() == Some(id) {
            v.active = v.profiles.first().map(|p| p.id.clone());
        }
        Ok(())
    })
}
pub(super) fn profile(id: &str, mcp: bool) -> Result<Profile, String> {
    let root = root()?;
    let _guard = lock_at(&root, "profiles.lock", true)?;
    let vault = read(&root)?;
    let profile = vault
        .profiles
        .into_iter()
        .find(|p| p.id == id)
        .ok_or("Unknown saved ElevenLabs profile")?;
    if mcp && !profile.mcp_enabled {
        return Err(
            "This saved profile is disabled for MCP. Enable it locally in Settings.".into(),
        );
    }
    Ok(profile)
}

#[cfg(test)]
pub(super) fn test_profile(key: String) -> Profile {
    Profile {
        id: "test".into(),
        label: "Live read-only test".into(),
        key,
        mcp_enabled: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_key_profiles_persist_without_exposing_tokens() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("creds");
        let x = add_at(
            &root,
            "Personal",
            "sk_fake_personal_123456789".into(),
            false,
        )
        .unwrap();
        let y = add_at(&root, "Studio", "sk_fake_studio_123456789".into(), true).unwrap();
        assert_ne!(x.id, y.id);
        let list = list_at(&root).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[1].active && list[1].mcp_enabled);
        assert!(!serde_json::to_string(&list).unwrap().contains("sk_fake"));
        assert!(add_at(&root, "Studio", "sk_fake_another_987654321".into(), false).is_err());
        assert_eq!(
            read(&root).unwrap().profiles[0].key(),
            "sk_fake_personal_123456789"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(root.join("elevenlabs.vault"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(&root).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
    }
}
