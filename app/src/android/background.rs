//! The UI and the foreground service have separate VMs. Only the service owns
//! the listener and cloudflared. Credentials never go into the view API or disk.
use super::*;
use crate::server::{self, tunnel::Tunnel};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

struct Background {
    listener: server::EmbeddedServer,
    tunnel: Option<Tunnel>,
    port: u16,
}
static BACKGROUND: Mutex<Option<Background>> = Mutex::new(None);
static CONNECTED: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_checkpoint(_: JNIEnv, _: JObject) {
    crate::app::flush_on_pause();
}

pub(crate) fn connected() -> bool {
    CONNECTED.load(Ordering::Acquire)
}

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_serviceState(
    _: JNIEnv,
    _: JObject,
    available: jni::sys::jboolean,
    foreground: jni::sys::jboolean,
) {
    CONNECTED.store(available != 0, Ordering::Release);
    KEEP_ALIVE.store(foreground != 0, Ordering::Release);
    server::repaint_window();
}

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_startListener(
    env: JNIEnv,
    _: JObject,
    service: JObject,
) -> jni::sys::jboolean {
    let Ok(mut slot) = BACKGROUND.lock() else {
        return 0;
    };
    if slot.is_some() {
        return 1;
    }
    let Ok(port) = server::configured_port() else {
        return 0;
    };
    Java_com_exomotion_EditorActivity_bind(env, service, 1);
    // Never attach this service to a port owned by a different app.
    let Ok(listener) = server::EmbeddedServer::start(port) else {
        if let Ok(mut ctx) = ACTIVITY.lock() {
            *ctx = None;
        }
        return 0;
    };
    *slot = Some(Background {
        listener,
        tunnel: None,
        port,
    });
    1
}

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_stopListener(env: JNIEnv, class: JObject) {
    if let Some(bg) = BACKGROUND.lock().ok().and_then(|mut slot| slot.take()) {
        drop(bg.tunnel);
        bg.listener.shutdown();
        server::exports::cancel_service_jobs();
        // A client may be mid-request. Never join that thread on the Android looper.
        let _ = std::thread::Builder::new()
            .name("mcp-stop".into())
            .spawn(move || drop(bg.listener));
    }
    Java_com_exomotion_EditorActivity_bind(env, class, 0);
}

const INSPECT: i32 = 0;
const START: i32 = 1;
const STOP: i32 = 2;

fn command(action: i32) -> Result<Value, String> {
    let mut slot = BACKGROUND.lock().map_err(|_| "MCP state unavailable")?;
    let bg = slot.as_mut().ok_or("MCP service stopped")?;
    match action {
        START if bg.tunnel.is_none() => {
            bg.tunnel = Some(Tunnel::start(egui::Context::default(), bg.port)?);
        }
        STOP => bg.tunnel = None,
        START | INSPECT => {}
        _ => return Err("Unknown tunnel action".into()),
    }
    let Some(t) = bg.tunnel.as_mut() else {
        return Ok(Value::Null);
    };
    if let Err(e) = t.poll() {
        bg.tunnel = None;
        return Err(e);
    }
    Ok(json!({"url":t.url}))
}

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_tunnelCommand(
    env: JNIEnv,
    _: JObject,
    action: i32,
) -> jni::sys::jstring {
    let value = command(action).unwrap_or_else(|e| json!({"error":e}));
    env.new_string(value.to_string())
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

// This is a view of the service's tunnel. Dropping the UI must not revoke it.
pub(crate) struct ServiceTunnel {
    pub(crate) url: Option<String>,
    next: Instant,
}

impl ServiceTunnel {
    fn request(action: i32) -> Result<Option<Self>, String> {
        let raw: String = with_activity("MCP service disconnected", |env, activity| {
            let reply = env
                .call_method(
                    activity,
                    "requestTunnel",
                    "(I)Ljava/lang/String;",
                    &[JValue::Int(action)],
                )?
                .l()?;
            let text: String = env.get_string(&JString::from(reply))?.into();
            Ok(text)
        })?;
        let data: Value = serde_json::from_str(&raw).map_err(|_| "Invalid MCP service response")?;
        if let Some(err) = data["error"].as_str() {
            return Err(err.into());
        }
        if data.is_null() {
            return Ok(None);
        }
        let url = data["url"].as_str().map(str::to_owned);
        let interval = if url.is_some() { 2000 } else { 300 };
        Ok(Some(Self {
            url,
            next: Instant::now() + Duration::from_millis(interval),
        }))
    }
    pub(crate) fn existing() -> Result<Option<Self>, String> {
        Self::request(INSPECT)
    }
    pub(crate) fn start(_: egui::Context, _: u16) -> Result<Self, String> {
        Self::request(START)?.ok_or("Tunnel did not start".into())
    }
    pub(crate) fn stop() -> Result<(), String> {
        Self::request(STOP).map(|_| ())
    }
    pub(crate) fn poll(&mut self) -> Result<(), String> {
        if Instant::now() >= self.next {
            *self = Self::existing()?.ok_or("Tunnel stopped")?;
        }
        Ok(())
    }
}

#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_petPhase(env:JNIEnv,_:JObject)->jni::sys::jstring{
    let state=server::pet::snapshot(None);
    env.new_string(state["phase"].as_str().unwrap_or("sleeping")).map(JString::into_raw).unwrap_or(std::ptr::null_mut())
}
#[no_mangle]
pub extern "system" fn Java_com_exomotion_EditorActivity_petPixels(mut env:JNIEnv,_:JObject,phase:JString,frame:jni::sys::jint)->jni::sys::jintArray{
    let name:String=match env.get_string(&phase){Ok(s)=>s.into(),Err(_)=>return std::ptr::null_mut()};
    let pixels=server::pet::pixels(&name,frame.max(0)as u32).into_iter().map(|x|x as i32).collect::<Vec<_>>();
    let Ok(array)=env.new_int_array(pixels.len()as i32)else{return std::ptr::null_mut()};
    if env.set_int_array_region(&array,0,&pixels).is_err(){return std::ptr::null_mut();}
    array.into_raw()
}
