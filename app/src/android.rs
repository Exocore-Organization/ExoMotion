//! NativeActivity runs the same editor. Keep SAF I/O off both UI threads.
pub(crate) mod background;
pub(crate) mod movie;
use eframe::egui;
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

#[no_mangle]
fn android_main(activity: android_activity::AndroidApp) {
    if let Err(error) = crate::run_native(activity) {
        eprintln!("ExoMotion startup failed: {error}");
        let _ = with_activity("Startup failed", |env, activity| {
            env.call_method(activity, "startupFailed", "()V", &[])?;
            Ok(())
        });
    }
}

pub(crate) fn graphics_profile() -> (bool, bool, bool) {
    // An unavailable platform report must never opt a phone into Vulkan.
    let flags = with_activity("Cannot query graphics", |env, activity| {
        env.call_method(activity, "graphicsProfile", "()I", &[])?
            .i()
    })
    .unwrap_or(2 | 4);
    (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0)
}

pub(crate) fn preview_health() -> Option<[i64; 4]> {
    with_activity("Cannot query device health", |env, activity| {
        let array = jni::objects::JLongArray::from(
            env.call_method(activity, "previewHealth", "()[J", &[])?
                .l()?,
        );
        let mut values = [0; 4];
        env.get_long_array_region(&array, 0, &mut values)?;
        Ok(values)
    })
    .ok()
}

pub(crate) static SAFE_AREA: Mutex<[i32; 4]> = Mutex::new([0; 4]);

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_safeArea(
    _env: JNIEnv,
    _activity: JObject,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    if let Ok(mut area) = SAFE_AREA.lock() {
        let next = [left, top, right, bottom];
        if *area != next {
            *area = next;
            drop(area);
            crate::server::repaint_window();
        }
    }
}

static ACTIVITY: Mutex<Option<(Arc<JavaVM>, GlobalRef)>> = Mutex::new(None);
static KEEP_ALIVE: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_bind(
    env: JNIEnv,
    activity: JObject,
    attach: jni::sys::jboolean,
) {
    if let Ok(mut slot) = ACTIVITY.lock() {
        *slot = if attach == 0 {
            if let Ok(mut area) = SAFE_AREA.lock() {
                *area = [0; 4];
            }
            None
        } else {
            env.get_java_vm()
                .ok()
                .zip(env.new_global_ref(activity).ok())
                .map(|(vm, activity)| (Arc::new(vm), activity))
        };
    }
}

pub(crate) fn keep_alive_active() -> bool {
    KEEP_ALIVE.load(Ordering::Acquire)
}

// Do not hold ACTIVITY across JNI calls. They may block or re-enter native code.
pub(crate) fn with_activity<T>(
    error: &str,
    call: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let (vm, activity) = ACTIVITY
        .lock()
        .ok()
        .and_then(|a| a.clone())
        .ok_or("Android activity unavailable")?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let result = env.with_local_frame(12, |env| call(env, activity.as_obj()));
    result.map_err(|_| {
        // An exception left pending on the render thread would break later JNI calls.
        let _ = env.exception_clear();
        error.to_owned()
    })
}

pub(crate) fn package_path() -> Option<std::path::PathBuf> {
    with_activity("Could not locate APK", |env, activity| {
        let path = env
            .call_method(activity, "getPackageCodePath", "()Ljava/lang/String;", &[])?
            .l()?;
        let path: String = env.get_string(&JString::from(path))?.into();
        Ok(std::path::PathBuf::from(path))
    })
    .ok()
}

pub(crate) fn set_keep_alive(enabled: bool) -> Result<(), String> {
    let result = with_activity("Could not change MCP keep-alive", |env, activity| {
        env.call_method(
            activity,
            "setKeepAlive",
            "(Z)V",
            &[JValue::Bool(enabled.into())],
        )?;
        Ok(())
    });
    if result.is_err() {
        KEEP_ALIVE.store(false, Ordering::Release);
    }
    result
}

pub(crate) fn copy_text(text: &str) -> Result<(), String> {
    with_activity("Clipboard unavailable", |env, activity| {
        let text = env.new_string(text)?;
        env.call_method(
            activity,
            "copyText",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&text)],
        )?;
        Ok(())
    })
}

/// Called only by an explicit paste button in the foreground credential form.
/// No background process or MCP operation reads the system clipboard.
pub(crate) fn paste_text() -> Result<Option<String>, String> {
    with_activity("Android clipboard unavailable", |env, activity| {
        let value = env
            .call_method(activity, "readClipboardText", "()Ljava/lang/String;", &[])?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let text: String = env.get_string(&JString::from(value))?.into();
        Ok(Some(text))
    })
}

pub(crate) fn open_url(url: &str) -> Result<(), String> {
    with_activity("Could not open GitHub Releases", |env, activity| {
        let url = env.new_string(url)?;
        env.call_method(
            activity,
            "openRelease",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&url)],
        )?;
        Ok(())
    })
}

pub(crate) fn open_official_link(url: &str) -> Result<(), String> {
    with_activity("Could not open official link", |env, activity| {
        let url = env.new_string(url)?;
        env.call_method(
            activity,
            "openOfficialLink",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&url)],
        )?;
        Ok(())
    })
}

pub(crate) fn start_app_update(version: &str, abi: &str) -> Result<(), String> {
    with_activity("Could not start the update", |env, activity| {
        let version = env.new_string(version)?;
        let abi = env.new_string(abi)?;
        env.call_method(
            activity,
            "startAppUpdate",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&version), JValue::Object(&abi)],
        )?;
        Ok(())
    })
}

pub(crate) fn app_update_status() -> Result<serde_json::Value, String> {
    let body = with_activity("Could not read update status", |env, activity| {
        let body = env
            .call_method(activity, "appUpdateStatus", "()Ljava/lang/String;", &[])?
            .l()?;
        let text: String = env.get_string(&JString::from(body))?.into();
        Ok(text)
    })?;
    serde_json::from_str(&body).map_err(|_| "Invalid updater status".into())
}

pub(crate) fn app_update_action(install: bool) -> Result<(), String> {
    with_activity("Could not continue the update", |env, activity| {
        env.call_method(
            activity,
            if install {
                "installAppUpdate"
            } else {
                "cancelAppUpdate"
            },
            "()V",
            &[],
        )?;
        Ok(())
    })
}

pub(crate) fn confirm_full_app_update() -> Result<(), String> {
    with_activity(
        "Could not confirm the full APK download",
        |env, activity| {
            env.call_method(activity, "confirmFullAppUpdate", "()V", &[])?;
            Ok(())
        },
    )
}

pub(crate) fn latest_release() -> Result<String, String> {
    with_activity("Could not check for updates", |env, activity| {
        let body = env
            .call_method(activity, "latestRelease", "()Ljava/lang/String;", &[])?
            .l()?;
        let text: String = env.get_string(&JString::from(body))?.into();
        Ok(text)
    })
}

pub(crate) fn check_tunnel(url: &str) -> Result<String, String> {
    with_activity("Could not reach the MCP tunnel", |env, activity| {
        let url = env.new_string(url)?;
        let body = env
            .call_method(
                activity,
                "checkTunnel",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&url)],
            )?
            .l()?;
        let text: String = env.get_string(&JString::from(body))?.into();
        Ok(text)
    })
}

pub struct File {
    pub path: PathBuf,
    // Clean up only the staging directory allocated for this request.
    _batch: Arc<tempfile::TempDir>,
}

fn choose(kind: &str, multiple: bool, folder: &str) -> jni::errors::Result<String> {
    let Some((vm, activity)) = ACTIVITY.lock().ok().and_then(|s| s.clone()) else {
        return Ok("File manager unavailable".into());
    };
    let mut env = vm.attach_current_thread()?;
    let kind = env.new_string(kind)?;
    let folder = env.new_string(folder)?;
    let status = env
        .call_method(
            activity.as_obj(),
            "pick",
            "(Ljava/lang/String;ZLjava/lang/String;)Ljava/lang/String;",
            &[
                JValue::Object(&kind),
                JValue::Bool(multiple.into()),
                JValue::Object(&folder),
            ],
        )?
        .l()?;
    let status = JString::from(status);
    let text: String = env.get_string(&status)?.into();
    Ok(text)
}

pub fn pick(kind: &str, multiple: bool) -> Result<Vec<File>, String> {
    let err = |e: std::io::Error| e.to_string();
    let batch = Arc::new(tempfile::tempdir().map_err(err)?);
    let status = choose(
        kind,
        multiple,
        batch.path().to_str().ok_or("Invalid cache path")?,
    )
    .map_err(|e| e.to_string())?;
    if !status.is_empty() {
        return Err(status);
    }
    let mut files = Vec::new();
    for i in 0..16 {
        let dir = batch.path().join(i.to_string());
        if !dir.is_dir() {
            break;
        }
        let path = dir
            .read_dir()
            .map_err(err)?
            .next()
            .ok_or("Empty selection")?
            .map_err(err)?
            .path();
        files.push(File {
            path,
            _batch: batch.clone(),
        });
    }
    Ok(files)
}

pub enum Import {
    Project,
    Fill(String),
}
type ResultFile = Result<Option<File>, String>;
static IMPORT: Mutex<Option<(Import, mpsc::Receiver<ResultFile>)>> = Mutex::new(None);

pub fn request(ctx: &egui::Context, kind: Import) {
    let mut pending = IMPORT.lock().unwrap();
    if pending.is_some() {
        return;
    }
    let filter = match kind {
        Import::Project => "zip",
        Import::Fill(_) => "image",
    };
    let (tx, rx) = mpsc::channel();
    *pending = Some((kind, rx));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(pick(filter, false).map(|mut list| list.pop()));
        ctx.request_repaint();
    });
}

pub fn poll() -> Option<(Import, ResultFile)> {
    let mut pending = IMPORT.lock().ok()?;
    let result = match pending.as_ref()?.1.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(_) => Err("File picker interrupted".into()),
    };
    Some((pending.take()?.0, result))
}

/// Called by the background save/export worker only, never the activity UI.
pub(crate) fn publish_export(path: &std::path::Path, name: &str) -> Result<PathBuf, String> {
    let result: String = with_activity("Cannot save to DCIM/ExoMotion", |env, activity| {
        let path = env.new_string(path.to_string_lossy())?;
        let name = env.new_string(name)?;
        let answer = env
            .call_method(
                activity,
                "publishExport",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[(&path).into(), (&name).into()],
            )?
            .l()?;
        let text: String = env.get_string(&JString::from(answer))?.into();
        Ok(text)
    })?;
    match result.strip_prefix('!') {
        Some(e) => Err(e.into()),
        None => Ok(PathBuf::from(result)),
    }
}

/// Context.getFilesDir() resolves the actual package and Android user. Both
/// the Activity and :mcp Service are bound as the JNI Context.
pub(crate) fn app_files_dir() -> Result<PathBuf, String> {
    with_activity("App files directory unavailable", |env, a| {
        let file = env
            .call_method(a, "getFilesDir", "()Ljava/io/File;", &[])?
            .l()?;
        let path = env
            .call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])?
            .l()?;
        let text: String = env.get_string(&JString::from(path))?.into();
        Ok(PathBuf::from(text))
    })
    .and_then(|path| {
        if path.is_absolute() {
            Ok(path)
        } else {
            Err("Invalid app files directory".into())
        }
    })
}
/// Secret material is never stored in Android's shared external project folder.
pub(crate) fn voice_private_dir() -> Result<PathBuf, String> {
    with_activity(
        "Private voice credential directory unavailable",
        |env, a| {
            let file = env
                .call_method(a, "getNoBackupFilesDir", "()Ljava/io/File;", &[])?
                .l()?;
            let path = env
                .call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])?
                .l()?;
            let text: String = env.get_string(&JString::from(path))?.into();
            Ok(PathBuf::from(text))
        },
    )
    .and_then(|path| {
        if path.is_absolute() {
            Ok(path)
        } else {
            Err("Invalid private directory".into())
        }
    })
}

pub(crate) fn voice_vault_crypto(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    with_activity(
        "Android Keystore could not protect the voice vault",
        |env, a| {
            let input = env.byte_array_from_slice(data)?;
            let method = if encrypt {
                "voiceVaultSeal"
            } else {
                "voiceVaultOpen"
            };
            let answer = env
                .call_method(a, method, "([B)[B", &[JValue::Object(&input)])?
                .l()?;
            let array = jni::objects::JByteArray::from(answer);
            let result = env.convert_byte_array(&array)?;
            // When decrypting, scrub the Java-side copy as well.
            if !encrypt {
                let zeros = vec![0i8; result.len()];
                env.set_byte_array_region(&array, 0, &zeros)?;
            }
            Ok(result)
        },
    )
}

/// Full Rust manifest/shader validation for legacy SAF sources before the
/// Java bridge commits a private copy. Does not access the GPU or store locks.
#[no_mangle]
pub extern "system" fn Java_com_exomotion_EffectFiles_validateLegacy(
    mut env: JNIEnv,
    _class: jni::objects::JClass,
    folder: JString,
    names: jni::objects::JObjectArray,
    payloads: jni::objects::JObjectArray,
) -> jni::sys::jstring {
    let result = (|| -> Result<(), String> {
        let folder: String = env.get_string(&folder).map_err(|e| e.to_string())?.into();
        let count = env.get_array_length(&names).map_err(|e| e.to_string())?;
        if count <= 0
            || count as usize > crate::custom_effects::MAX_PASSES + 2
            || count != env.get_array_length(&payloads).map_err(|e| e.to_string())?
        {
            return Err("Invalid legacy source entries".into());
        }
        let mut files = std::collections::BTreeMap::new();
        let mut total = 0usize;
        for i in 0..count {
            let name = env
                .get_object_array_element(&names, i)
                .map_err(|e| e.to_string())?;
            let name: String = env
                .get_string(&JString::from(name))
                .map_err(|e| e.to_string())?
                .into();
            let data = jni::objects::JByteArray::from(
                env.get_object_array_element(&payloads, i)
                    .map_err(|e| e.to_string())?,
            );
            let len = env.get_array_length(&data).map_err(|e| e.to_string())?;
            total = total.saturating_add(len as usize);
            if len > 2 * 1024 * 1024 || total > 16 * 1024 * 1024 {
                return Err("Legacy source size exceeds budget".into());
            }
            let data = env.convert_byte_array(data).map_err(|e| e.to_string())?;
            if files.insert(name, data).is_some() {
                return Err("Duplicate legacy source file".into());
            }
        }
        let source = crate::custom_effects::decode(files)?;
        if source.manifest.folder_name != folder {
            return Err("Legacy folderName mismatch".into());
        }
        Ok(())
    })();
    let message = match result {
        Ok(()) => String::new(),
        Err(e) => e,
    };
    let _ = env.exception_clear();
    env.new_string(message)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
pub(crate) fn effects_ensure_access() -> Result<(), String> {
    with_activity("Open Effect Browser on the device first", |env, a| {
        env.call_method(a, "effectsEnsureAccess", "()V", &[])?;
        Ok(())
    })
}
pub(crate) fn effects_scan() -> Result<serde_json::Value, String> {
    let result: String = with_activity("Private effects service unavailable", |env, a| {
        let v = env
            .call_method(a, "effectsScan", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(env.get_string(&JString::from(v))?.into())
    })?;
    if let Some(e) = result.strip_prefix('!') {
        return Err(e.into());
    }
    serde_json::from_str(&result).map_err(|e| e.to_string())
}
pub(crate) fn effects_install(bytes: &[u8], expected: &serde_json::Value) -> Result<(), String> {
    let result: String = with_activity("Private effects installation unavailable", |env, a| {
        let archive = env.byte_array_from_slice(bytes)?;
        let expected = env.new_string(expected.to_string())?;
        let v = env
            .call_method(
                a,
                "effectsInstall",
                "([BLjava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&archive), JValue::Object(&expected)],
            )?
            .l()?;
        Ok(env.get_string(&JString::from(v))?.into())
    })?;
    if let Some(e) = result.strip_prefix('!') {
        Err(e.into())
    } else if result.is_empty() {
        Ok(())
    } else {
        Err("Unexpected storage result".into())
    }
}
pub(crate) fn voice_backup_export(bytes: &[u8], name: &str) -> Result<(), String> {
    with_activity("Voice backup document picker unavailable", |env, a| {
        let b=env.byte_array_from_slice(bytes)?;
        let n=env.new_string(name)?;
        env.call_method(a,"voiceBackupExport","([BLjava/lang/String;)V",&[JValue::Object(&b),JValue::Object(&n)])?;
        Ok(())
    })
}
pub(crate) fn effects_export(bytes: &[u8], name: &str) -> Result<(), String> {
    with_activity("Effect package picker unavailable", |env, a| {
        let b = env.byte_array_from_slice(bytes)?;
        let n = env.new_string(name)?;
        env.call_method(
            a,
            "effectsExport",
            "([BLjava/lang/String;)V",
            &[JValue::Object(&b), JValue::Object(&n)],
        )?;
        Ok(())
    })
}

pub(crate) fn outside_pet_enabled()->bool{
    with_activity("Fox overlay unavailable",|env,activity|{
        env.call_method(activity,"isOutsidePetEnabled","()Z",&[])?.z()
    }).unwrap_or(false)
}
pub(crate) fn set_outside_pet(enable:bool)->Result<(),String>{
    with_activity("Could not change fox overlay",|env,activity|{
        env.call_method(activity,"setOutsidePet","(Z)V",&[JValue::Bool(enable as u8)])?;
        Ok(())
    })
}
