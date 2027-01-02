//! Ephemeral, non-interactive editor presence. No cursor data is persisted
//! in projects, exported frames, or session files. Tokens are capabilities
//! scoped to the existing local/private-tunnel authorization boundary.
use super::*;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_PEERS: usize = 16;
const TTL: Duration = Duration::from_secs(120);
// Keep genuine recent activity visible across normal agent thinking/IO gaps.
const SHOW_FOR: Duration = Duration::from_secs(90);
const SHARED_LABEL_LOCAL: &str = "MCP shared · local";
const SHARED_LABEL_REMOTE: &str = "MCP shared · remote";
const SLIDE: Duration = Duration::from_millis(420);
const MAX_VISIBLE: usize = 5;
const COLORS: [[u8; 3]; MAX_PEERS] = [
    [86, 210, 162],
    [96, 165, 250],
    [238, 122, 183],
    [250, 193, 83],
    [172, 139, 250],
    [75, 211, 225],
    [251, 133, 94],
    [172, 218, 99],
    [245, 105, 108],
    [115, 195, 245],
    [212, 138, 233],
    [239, 215, 124],
    [67, 188, 147],
    [164, 177, 255],
    [255, 164, 210],
    [211, 182, 132],
];
static PEERS: Mutex<Vec<Peer>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(1);
static REVISION: AtomicU64 = AtomicU64::new(1);
static DISPLAY: Mutex<Display> = Mutex::new(Display {
    revision: 0,
    project: String::new(),
    peers: Vec::new(),
});
struct Display {
    revision: u64,
    project: String,
    peers: Vec<Peer>,
}
static VISIBLE: std::sync::OnceLock<AtomicBool> = std::sync::OnceLock::new();
fn visibility() -> &'static AtomicBool {
    VISIBLE.get_or_init(|| AtomicBool::new(!projects_dir().join(".mcp-hide-presence").is_file()))
}
pub(crate) fn visible() -> bool {
    visibility().load(Ordering::Relaxed)
}
pub(crate) fn set_visible(value: bool) -> Result<(), String> {
    let path = projects_dir().join(".mcp-hide-presence");
    if value {
        if let Err(e) = fs::remove_file(&path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
    } else {
        fs::create_dir_all(projects_dir()).map_err(|e| e.to_string())?;
        fs::write(&path, []).map_err(|e| e.to_string())?;
    }
    visibility().store(value, Ordering::Relaxed);
    Ok(())
}
fn changed() {
    REVISION.fetch_add(1, Ordering::Release);
    live::wake();
}
// Android runs the MCP listener in :mcp, a separate process; desktop may
// also reuse a listener. Transfer ONLY public cursor snapshots via the
// existing host-validated local view bridge, independently of project sync.
pub(crate) fn display_request() -> Value {
    DISPLAY
        .lock()
        .map(|d| json!({"revision":d.revision,"project":d.project}))
        .unwrap_or(json!({}))
}
pub(super) fn view_snapshot(request: &Value, project: Option<&str>) -> Option<Value> {
    if !request.is_object() {
        return None;
    }
    let project = project.unwrap_or("");
    let revision = REVISION.load(Ordering::Acquire);
    if request["revision"].as_u64() == Some(revision) && request["project"] == project {
        return None;
    }
    let now = Instant::now();
    let mut p = PEERS.lock().ok()?;
    prune(&mut p, now);
    let rows = p
        .iter()
        .filter(|p| {
            p.project == project
                && !project.is_empty()
                && now.saturating_duration_since(p.seen) < SHOW_FOR
        })
        .map(|p| {
            let mut v = p.public();
            v["slot"] = json!(p.slot);
            v["age_ms"] = json!(now.saturating_duration_since(p.seen).as_millis() as u64);
            v
        })
        .collect::<Vec<_>>();
    Some(json!({"revision":revision,"project":project,"agents":rows}))
}
pub(crate) fn sync_display(value: &Value) {
    let (Some(revision), Some(project), Some(rows)) = (
        value["revision"].as_u64(),
        value["project"].as_str(),
        value["agents"].as_array(),
    ) else {
        return;
    };
    let now = Instant::now();
    let Ok(mut d) = DISPLAY.lock() else { return };
    let old = std::mem::take(&mut d.peers);
    d.revision = revision;
    d.project = project.to_owned();
    for row in rows.iter().take(MAX_PEERS) {
        let (Some(id), Some(slot), Some(name), Some(p)) = (
            row["id"].as_u64(),
            row["slot"].as_u64(),
            row["name"].as_str(),
            row["position"].as_array(),
        ) else {
            continue;
        };
        if slot >= MAX_PEERS as u64 || p.len() != 2 || row["project_id"] != project {
            continue;
        }
        let (Some(x), Some(y)) = (p[0].as_f64(), p[1].as_f64()) else {
            continue;
        };
        if !(0. ..=1.).contains(&x) || !(0. ..=1.).contains(&y) {
            continue;
        }
        let target = [x as f32, y as f32];
        let previous = old.iter().find(|p| p.id == id && p.project == project);
        let age = Duration::from_millis(row["age_ms"].as_u64().unwrap_or(0).min(120000));
        d.peers.push(Peer {
            key: String::new(),
            shared: row["identity"] == "shared_activity",
            id,
            slot: slot as usize,
            name: clean_label(name, 28),
            remote: false,
            project: project.into(),
            from: previous.map_or(target, |p| p.position(now)),
            target,
            moved: now,
            seen: now.checked_sub(age).unwrap_or(now),
            action: clean_label(row["action"].as_str().unwrap_or(""), 42),
            explicit: row["position_source"] == "agent",
            anchor: serde_json::from_value(row["timeline_anchor"].clone()).ok(),
        });
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Anchor {
    layer_id: String,
    kind: String,
    frame: Option<u64>,
}
#[derive(Clone)]
struct Peer {
    key: String,
    shared: bool,
    id: u64,
    slot: usize,
    name: String,
    remote: bool,
    project: String,
    from: [f32; 2],
    target: [f32; 2],
    moved: Instant,
    seen: Instant,
    action: String,
    explicit: bool,
    anchor: Option<Anchor>,
}
impl Peer {
    fn position(&self, now: Instant) -> [f32; 2] {
        let t = (now.saturating_duration_since(self.moved).as_secs_f32() / SLIDE.as_secs_f32())
            .clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        std::array::from_fn(|i| self.from[i] + (self.target[i] - self.from[i]) * t)
    }
    fn move_to(&mut self, pos: [f32; 2], action: String, explicit: bool, now: Instant) {
        self.from = self.position(now);
        self.target = pos;
        self.moved = now;
        self.seen = now;
        self.action = action;
        self.explicit = explicit;
        if explicit {
            self.anchor = None;
        }
    }
    fn public(&self) -> Value {
        let [r, g, b] = COLORS[self.slot];
        json!({"id":self.id,"name":self.name,"color":format!("#{r:02x}{g:02x}{b:02x}"),
            "project_id":self.project,"position":self.target,"action":self.action,
             "identity":if self.shared {"shared_activity"} else {"session"}, "position_source":if self.explicit {"agent"} else {"activity"}, "timeline_anchor":self.anchor})
    }
}
fn prune(peers: &mut Vec<Peer>, now: Instant) {
    peers.retain(|p| now.saturating_duration_since(p.seen) < TTL);
}
fn clean_label(s: &str, n: usize) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(n)
        .collect::<String>()
        .trim()
        .to_owned()
}
fn project_id(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control))
}

pub(super) fn join(remote: bool, name: &str) -> Result<String, String> {
    let mut bytes = [0_u8; 24];
    getrandom::fill(&mut bytes).map_err(|_| "Could not allocate a presence token")?;
    let key: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let now = Instant::now();
    let mut peers = PEERS.lock().map_err(|_| "Presence unavailable")?;
    prune(&mut peers, now);
    // Never displace a genuine session for a shared cursor. Conversely, a
    // session may reclaim the oldest shared fallback if all colors are used.
    let slot = free_slot(&mut peers, true)
        .ok_or("All 16 presence slots are in use. Existing editing tools remain available.")?;
    let id = SERIAL.fetch_add(1, Ordering::Relaxed);
    let name = clean_label(name, 28);
    let target = [
        0.22 + (slot % 4) as f32 * 0.19,
        0.25 + ((slot / 4) % 4) as f32 * 0.12,
    ];
    peers.push(Peer {
        key: key.clone(),
        shared: false,
        id,
        slot,
        name: if name.is_empty() {
            format!("Agent {id}")
        } else {
            name
        },
        remote,
        project: String::new(),
        from: target,
        target,
        moved: now,
        seen: now,
        action: "Connected".into(),
        explicit: false,
        anchor: None,
    });
    drop(peers);
    changed();
    Ok(key)
}
pub(super) fn exists(key: &str, remote: bool) -> bool {
    let Ok(mut peers) = PEERS.lock() else {
        return false;
    };
    prune(&mut peers, Instant::now());
    peers.iter().any(|p| !p.shared && p.key == key && p.remote == remote)
}
pub(super) fn remove(key: &str, remote: bool) {
    super::pet::remove(key,remote);
    if let Ok(mut peers) = PEERS.lock() {
        peers.retain(|p| p.shared || !(p.remote == remote && p.key == key));
    }
    changed();
}
pub(super) fn clear_scope(remote: bool) {
    super::pet::clear_scope(remote);
    if let Ok(mut peers) = PEERS.lock() {
        peers.retain(|p| p.remote != remote);
    }
    changed();
}
pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        "presence_join" | "presence_move" | "presence_list" | "presence_leave"
    )
}
pub(super) fn example(name: &str) -> Value {
    match name {
        "presence_join" => json!({"name":"Motion designer","project_id":"project-id"}),
        "presence_move" => {
            json!({"project_id":"project-id","x":0.42,"y":0.64,"action":"Animating title"})
        }
        "presence_list" => json!({"project_id":"project-id"}),
        _ => json!({}),
    }
}
pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({"name":"presence_join","description":"Join live colored editor presence, set your agent/role label, and receive a private presence token. Existing WS/HTTP MCP session may be reused automatically. Never share the token with another agent.","inputSchema":{"type":"object","additionalProperties":false,"properties":{"name":{"type":"string","maxLength":28},"project_id":{"type":"string","maxLength":128}},"required":["name"]}}),
        json!({"name":"presence_move","description":"Move your read-only colored pointer to normalized coordinates in the visible editor workspace. x/y 0..1, top-left origin, on desktop or mobile. This never clicks or changes project data. Use your own presence token if no transport session is available.","inputSchema":{"type":"object","additionalProperties":false,"properties":{"presence_token":{"type":"string","maxLength":48},"project_id":{"type":"string","maxLength":128},"x":{"type":"number","minimum":0,"maximum":1},"y":{"type":"number","minimum":0,"maximum":1},"action":{"type":"string","maxLength":42}},"required":["project_id","x","y"]}}),
        json!({"name":"presence_list","description":"List active colored pointers for the exact project. No private session tokens are returned.","inputSchema":{"type":"object","additionalProperties":false,"properties":{"project_id":{"type":"string","maxLength":128}},"required":["project_id"]}}),
        json!({"name":"presence_leave","description":"Remove your own pointer. Optional token for stateless HTTP clients.","inputSchema":{"type":"object","additionalProperties":false,"properties":{"presence_token":{"type":"string","maxLength":48}}}}),
    ]
}
pub(super) fn call(
    name: &str,
    args: &Value,
    transport: Option<&str>,
    remote: bool,
) -> Result<Value, String> {
    let token = args["presence_token"].as_str().or(transport);
    if name == "presence_list" {
        let id = project_id(&args["project_id"]).ok_or("Exact project_id required")?;
        let now = Instant::now();
        let mut peers = PEERS.lock().map_err(|_| "Presence unavailable")?;
        prune(&mut peers, now);
        return Ok(
            json!({"project_id":id,"agents":peers.iter().filter(|p|p.project==id&&now.saturating_duration_since(p.seen)<SHOW_FOR).map(Peer::public).collect::<Vec<_>>()}),
        );
    }
    if name == "presence_join" {
        let label = args["name"].as_str().ok_or("name is required")?;
        if clean_label(label, 28).is_empty() {
            return Err("name cannot be empty".into());
        }
        let id = if args.get("project_id").is_some() {
            Some(project_id(&args["project_id"]).ok_or("Invalid project_id")?)
        } else {
            None
        };
        let key = match token.filter(|k| exists(k, remote)) {
            Some(k) => k.to_owned(),
            None => join(remote, label)?,
        };
        let now = Instant::now();
        let mut peers = PEERS.lock().map_err(|_| "Presence unavailable")?;
        let p = peers
            .iter_mut()
            .find(|p| !p.shared && p.remote == remote && p.key == key)
            .ok_or("Presence expired")?;
        p.name = clean_label(label, 28);
        if let Some(id) = id {
            p.project = id.into();
        }
        p.seen = now;
        let result = json!({"presence_token":key,"agent":p.public(),"expires_after_seconds":120});
        drop(peers);
        changed();
        return Ok(result);
    }
    let key = token.ok_or("Call presence_join first or initialize the MCP connection")?;
    if !exists(key, remote) {
        return Err("Unknown or expired presence token. Join again.".into());
    }
    if name == "presence_leave" {
        remove(key, remote);
        return Ok(json!({"left":true}));
    }
    if name != "presence_move" {
        return Err("Unknown presence tool".into());
    }
    let id = project_id(&args["project_id"]).ok_or("Exact project_id required")?;
    let pos = |v: &Value| {
        v.as_f64()
            .filter(|x| x.is_finite() && (0. ..=1.).contains(x))
            .map(|x| x as f32)
            .ok_or("Coordinates must be numbers in 0..1")
    };
    let xy = [pos(&args["x"])?, pos(&args["y"])?];
    let now = Instant::now();
    let mut peers = PEERS.lock().map_err(|_| "Presence unavailable")?;
    let p = peers
        .iter_mut()
        .find(|p| !p.shared && p.remote == remote && p.key == key)
        .ok_or("Presence expired")?;
    if p.project != id {
        p.from = xy;
        p.target = xy;
    }
    p.project = id.into();
    p.move_to(
        xy,
        clean_label(args["action"].as_str().unwrap_or("Editing"), 42),
        true,
        now,
    );
    let result = p.public();
    drop(peers);
    changed();
    Ok(result)
}

fn free_slot(peers: &mut Vec<Peer>, prefer_session: bool) -> Option<usize> {
    if let Some(slot)=(0..MAX_PEERS).find(|i| !peers.iter().any(|p|p.slot==*i)) {
        return Some(slot);
    }
    let now=Instant::now();
    let i=peers.iter().enumerate().filter(|(_,p)|p.shared &&
        (prefer_session || now.saturating_duration_since(p.seen)>=SHOW_FOR))
        .min_by_key(|(_,p)|p.seen)?.0;
    Some(peers.remove(i).slot)
}

// Resolve ONLY the actual active project. Old/malformed explicit project
// IDs cannot paint a cursor or error on a different editor. Never initialize
// an empty project just to display presence.
pub(super) fn active_scope(args:&Value)->Option<String>{
    let id=live::presence_project().or_else(|| {
        if !project_path().is_file() {return None;}
        load_project(&project_path()).ok().map(|p|p.id)
    }).filter(|p|!p.is_empty()&&!p.starts_with("empty-")&&p.len()<=128)?;
    if args.get("project_id").is_some() && project_id(&args["project_id"])!=Some(id.as_str()) {return None;}
    Some(id)
}
fn real_edit(name:&str,args:&Value)->bool{
    if args["validate_only"]==true || name.ends_with("_get") || name.ends_with("_list") ||
       name.ends_with("_status") || name.contains("preview") || name.contains("inspect") ||
       name.ends_with("_review") || name.ends_with("_validate") || name.ends_with("_read") {return false;}
    matches!(name,"project_create"|"project_import"|"project_archive_import"|"project_open"|"project_resume"|
        "project_settings"|"project_set_title"|"project_duplicate"|"scene_cut"|"media_layer_add"|"media3d_import"|
        "model_import"|"audio_add"|"audio_track_add"|"audio_clip_add"|"audio_extract"|"video_add"|"image_add"|
        "effect_apply"|"effect_parameter_set"|"effect_keyframe_set"|"layer_add") ||
    name.starts_with("layer_") || name.starts_with("timeline_") || name.starts_with("marker_") ||
    name.starts_with("scene3d_") || name.starts_with("rig2d_") || name.starts_with("sprite_") ||
    name.starts_with("portrait_") || name.starts_with("sky_") || name.starts_with("image_") ||
    name.starts_with("camera_") || name.starts_with("text3d_")
}
pub(super) fn switches_project(name:&str)->bool{
    matches!(name,"project_create"|"project_import"|"project_archive_import"|"project_open"|"project_resume"|"project_duplicate")
}
#[derive(Clone,Copy)]
pub(super) enum Activity<'a>{Start,Success(&'a Value),Failure}
// Real MCP calls get an activity pointer even if a client doesn't explicitly
// send mouse coordinates. These positions are illustrative tool-region
// anchors, not fabricated OS mouse input, and never change the project.
pub(super) fn observe(
    key: Option<&str>,
    remote: bool,
    name: &str,
    args: &Value,
    scope: &str,
    outcome: Activity<'_>,
) {
    if scope.is_empty() || handles(name){return;}
    let success=matches!(outcome,Activity::Success(_));
    let failure=matches!(outcome,Activity::Failure);
    let result=match outcome {Activity::Success(value)=>Some(value),_=>None};
    let session=key.filter(|k|exists(k,remote));
    // Stateless calls are authenticated by the existing transport boundary,
    // but do not identify distinct humans/agents. Only actual edit operations
    // can create/refresh one shared activity cursor per scope/project.
    if session.is_none()&&!real_edit(name,args){return;}
    let region = if name.starts_with("timeline_")
        || name.starts_with("marker_")
        || name == "scene_cut"
        || matches!(
            name,
            "layer_trim" | "layer_move" | "layer_split" | "layer_cut"
        ) {
        0
    } else if name.contains("effect") || name.starts_with("camera_") || name == "layer_update" {
        1
    } else if name.starts_with("audio_") || name.starts_with("elevenlabs_") {
        2
    } else if name.starts_with("project_")
        || name.starts_with("layer_")
        || name.starts_with("scene3d_")
        || name.starts_with("media")
        || name.starts_with("model_")
        || name.starts_with("rig2d_")
        || name.starts_with("sprite_")
        || name.starts_with("portrait_")
        || name.starts_with("sky_")
        || name.starts_with("image_")
    {
        3
    } else {
        return;
    };
    let now=Instant::now();
    let Ok(mut peers)=PEERS.lock()else{return;};
    prune(&mut peers,now);
    let i=if let Some(key)=session {
        let Some(i)=peers.iter().position(|p|!p.shared&&p.remote==remote&&p.key==key)else{return;};
        i
    }else if let Some(i)=peers.iter().position(|p|p.shared&&p.remote==remote&&p.project==scope){
        i
    }else{
        let Some(slot)=free_slot(&mut peers,false)else{return;};
        let pos=[0.3,0.3];
        peers.push(Peer{key:String::new(),shared:true,id:SERIAL.fetch_add(1,Ordering::Relaxed),slot,
            name:if remote{SHARED_LABEL_REMOTE}else{SHARED_LABEL_LOCAL}.into(),
            remote,project:scope.into(),from:pos,target:pos,moved:now,seen:now,
            action:"Editing activity".into(),explicit:false,anchor:None});
        peers.len()-1
    };
    let p=&mut peers[i];
    if p.project!=scope {
        p.project=scope.into();
        p.anchor=None;
    }
    p.seen=now;
    let spread = (p.slot % 4) as f32 * 0.09;
    let row = (p.slot / 4) as f32 * 0.045;
    // The location follows the real tool and phase, not a random path.
    // Add starts near Insert, then points to the newly changed timeline.
    // Transform completion goes toward the content region, using any
    // actual normalized position sent by the editing client.
    let dest = if name == "layer_add" {
        if success {
            [0.18 + spread, 0.65 + row]
        } else {
            [0.12 + spread, 0.17 + row]
        }
    } else if name == "layer_update" && success {
        let pos = args["properties"]["position"].as_array();
        let value =
            pos.and_then(|p| Some([p.first()?.as_f64()? as f32, p.get(1)?.as_f64()? as f32]));
        if let Some([x, y]) = value.filter(|v| v.iter().all(|n| n.is_finite())) {
            [0.15 + 0.70 * x.clamp(0., 1.), 0.15 + 0.29 * y.clamp(0., 1.)]
        } else {
            [0.25 + spread, 0.35 + row]
        }
    } else {
        match region {
            0 => [0.23 + spread, 0.58 + row],
            1 => [0.62 + spread, 0.31 + row],
            2 => [0.30 + spread, 0.87 - row],
            _ => [0.25 + spread, 0.24 + row],
        }
    };
    let label = clean_label(&name.replace('_', " "), 32);
    p.move_to(
        dest,
        if success { label } else if failure {
            format!("Failed {label}")
        } else {
            format!("Working {label}")
        },
        false,
        now,
    );
    // Resolve stable layer IDs from real request and mutation receipt. The
    // UI samples actual laid-out timeline rectangles every frame, including
    // zoom, scroll and split boundaries.
    let req = args["layer_id"]
        .as_str()
        .or_else(|| args["layer_ids"].as_array()?.first()?.as_str());
    let receipt = result.and_then(|r| {
        r.pointer("/layer/id")
            .or_else(|| r.get("layer_id"))
            .or_else(|| r.get("id"))
            .and_then(Value::as_str)
    });
    let layer = if matches!(
        name,
        "layer_add" | "image_add" | "video_add" | "audio_add" | "image_remove_background"
    ) {
        if success {
            receipt
        } else {
            None
        }
    } else if name == "layer_split" && success {
        result
            .and_then(|r| r.pointer("/left/id"))
            .and_then(Value::as_str)
            .or(req)
    } else {
        req
    };
    let kind = match name {
        "layer_trim"
            if args["action"]
                .as_str()
                .is_some_and(|a| a.ends_with("start")) =>
        {
            "start"
        }
        "layer_trim" => "end",
        "layer_split" | "layer_cut" => "frame",
        _ => "center",
    };
    let timeline_action = matches!(
        name,
        "layer_add"
            | "image_add"
            | "video_add"
            | "audio_add"
            | "image_remove_background"
            | "layer_split"
            | "layer_cut"
            | "layer_trim"
            | "layer_move"
            | "layer_update"
            | "layer_effect_add"
            | "layer_effect_update"
    );
    p.anchor = if timeline_action {
        layer
            .filter(|id| !id.is_empty() && id.len() <= 128)
            .map(|id| Anchor {
                layer_id: id.into(),
                kind: kind.into(),
                frame: args["frame"].as_u64(),
            })
    } else {
        None
    };
    drop(peers);
    changed();
}

#[derive(Clone, Copy)]
struct TrackGeometry {
    visible: Rect,
    full: Rect,
    frame_origin: f32,
    pixels_per_frame: f32,
}
type Tracks = std::collections::HashMap<String, TrackGeometry>;
fn tracks_id() -> egui::Id {
    egui::Id::unique("mcp-presence-track-geometry")
}
pub(crate) fn clear_geometry(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(tracks_id(), Tracks::new()));
}
pub(crate) fn track_geometry(
    ctx: &egui::Context,
    id: &str,
    full: Rect,
    visible: Rect,
    frame_origin: f32,
    pixels_per_frame: f32,
) {
    if !visible.is_positive() || !visible.is_finite() {
        return;
    }
    ctx.data_mut(|d| {
        let tracks = d.get_temp_mut_or_default::<Tracks>(tracks_id());
        if tracks.len() < 256 {
            tracks.insert(
                id.into(),
                TrackGeometry {
                    visible,
                    full,
                    frame_origin,
                    pixels_per_frame,
                },
            );
        }
    });
}
fn anchor_tip(anchor: &Anchor, tracks: &Tracks) -> Option<(Pos2, bool)> {
    let g = tracks.get(&anchor.layer_id)?;
    let x = match anchor.kind.as_str() {
        "start" => g.full.left(),
        "end" => g.full.right(),
        "frame" => anchor.frame.map_or(g.full.center().x, |frame| {
            g.frame_origin + frame as f32 * g.pixels_per_frame
        }),
        _ => g.visible.center().x,
    };
    let on_screen = g.visible.x_range().contains(x);
    Some((
        Pos2::new(
            x.clamp(g.visible.left(), g.visible.right()),
            g.visible.center().y,
        ),
        on_screen,
    ))
}
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct CursorCurve { control: [f32; 4] }
impl Default for CursorCurve {
    fn default() -> Self { Self { control:[0.33,0.33,0.67,0.67] } }
}
impl CursorCurve {
    fn valid(self)->bool {
        let [x1,y1,x2,y2]=self.control;
        [x1,y1,x2,y2].iter().all(|x|x.is_finite())
            && (0.05..=0.95).contains(&x1) && (0.05..=0.95).contains(&x2)
            && (0. ..=1.).contains(&y1) && (y1..=1.).contains(&y2)
    }
    fn at(self,u:f32)->f32 {
        let [a,b,c,d]=self.control.map(f64::from);
        exomotion_shared::easing::cubic_bezier(a,b,c,d,u.clamp(0.,1.) as f64).clamp(0.,1.) as f32
    }
    fn identity(self)->bool {
        (self.control[0]-self.control[1]).abs()<0.0001 && (self.control[2]-self.control[3]).abs()<0.0001
    }
}
static CURVE:std::sync::OnceLock<Mutex<CursorCurve>>=std::sync::OnceLock::new();
fn curve_setting()->&'static Mutex<CursorCurve>{
    CURVE.get_or_init(|| {
        let path=projects_dir().join(".mcp-cursor-curve.json");
        let c=fs::read(path).ok().filter(|b|b.len()<=256).and_then(|b|serde_json::from_slice::<CursorCurve>(&b).ok()).filter(|c|c.valid()).unwrap_or_default();
        Mutex::new(c)
    })
}
fn cursor_curve()->CursorCurve {curve_setting().lock().map(|c|*c).unwrap_or_default()}
fn save_cursor_curve(c:CursorCurve)->Result<(),String>{
    if !c.valid(){return Err("Invalid cursor curve".into());}
    let path=projects_dir();fs::create_dir_all(&path).map_err(|e|e.to_string())?;
    let mut f=tempfile::NamedTempFile::new_in(&path).map_err(|e|e.to_string())?;
    use std::io::Write;
    f.write_all(&serde_json::to_vec(&c).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    f.persist(path.join(".mcp-cursor-curve.json")).map_err(|e|e.to_string())?;
    *curve_setting().lock().map_err(|_|"Cursor curve unavailable")?=c;
    Ok(())
}
/// Local-only control; graph handles never become a remote MCP permission.
pub(crate) fn cursor_curve_ui(ui:&mut egui::Ui)->Result<(),String>{
    cursor_curve_ui_open(ui,false)
}
fn cursor_curve_ui_open(ui:&mut egui::Ui,open:bool)->Result<(),String>{
    let mut result=Ok(());
    egui::CollapsingHeader::new("Cursor motion curve").default_open(open).show(ui,|ui|{
        let current=cursor_curve();
        let id=ui.id().with("cursor-curve-preview");
        let drag_id=id.with("handle");
        let mut c=ui.ctx().data(|d|d.get_temp::<CursorCurve>(id)).unwrap_or(current);
        let mut commit=false;
        ui.horizontal_wrapped(|ui|{
            for (label, preset) in [("Natural",CursorCurve::default()),("Smooth S",CursorCurve{control:[0.76,0.,0.24,1.]}),("Gentle",CursorCurve{control:[0.35,0.12,0.65,0.88]})]{
                if ui.selectable_label(c==preset,label).clicked(){c=preset;commit=true;}
            }
        });
        let size=ui.available_width().min(210.).max(90.);
        let (outer,response)=ui.allocate_exact_size(Vec2::splat(size),egui::Sense::click_and_drag());
        let graph=outer.shrink(13.);
        let p=ui.painter_at(outer);
        let palette=crate::theme::palette();
        p.rect_filled(outer,9.,palette.surface);
        for i in 0..=10 {
            let t=i as f32/10.;
            let x=graph.left()+graph.width()*t;let y=graph.top()+graph.height()*t;
            p.line_segment([Pos2::new(x,graph.top()),Pos2::new(x,graph.bottom())],Stroke::new(0.6,palette.border));
            p.line_segment([Pos2::new(graph.left(),y),Pos2::new(graph.right(),y)],Stroke::new(0.6,palette.border));
        }
        let pos=|x:f32,y:f32| Pos2::new(graph.left()+x*graph.width(),graph.bottom()-y*graph.height());
        let handle1=pos(c.control[0],c.control[1]);let handle2=pos(c.control[2],c.control[3]);
        if response.drag_started() {
            if let Some(at)=response.interact_pointer_pos(){
                ui.ctx().data_mut(|d|d.insert_temp(drag_id,if at.distance(handle1)<at.distance(handle2){0usize}else{2usize}));
            }
        }
        if response.dragged(){
            if let (Some(at),Some(h))=(response.interact_pointer_pos(),ui.ctx().data(|d|d.get_temp::<usize>(drag_id))){
                c.control[h]=((at.x-graph.left())/graph.width()).clamp(0.05,0.95);
                let y=((graph.bottom()-at.y)/graph.height()).clamp(0.,1.);
                c.control[h+1]=if h==0{y.min(c.control[3])}else{y.max(c.control[1])};
            }
        }
        if response.drag_stopped(){commit=true;ui.ctx().data_mut(|d|d.remove::<usize>(drag_id));}
        let points=(0..=90).map(|i|{let t=i as f32/90.;pos(t,c.at(t))}).collect::<Vec<_>>();
        p.line_segment([pos(0.,0.),pos(c.control[0],c.control[1])],Stroke::new(1.4,palette.text_muted));
        p.line_segment([pos(1.,1.),pos(c.control[2],c.control[3])],Stroke::new(1.4,palette.text_muted));
        p.add(egui::Shape::line(points,Stroke::new(2.5,palette.mint)));
        for h in [pos(c.control[0],c.control[1]),pos(c.control[2],c.control[3])]{
            p.circle_filled(h,7.,palette.card);p.circle_stroke(h,7.,Stroke::new(1.5,palette.text_muted));
        }
        ui.label("Drag the two handles to shape acceleration. Motion follows a curved path; rapid retargets preserve momentum.");
        if commit {
            result=save_cursor_curve(c);
            if result.is_err(){c=current;}
            ui.ctx().request_repaint();
        }
        ui.ctx().data_mut(|d|d.insert_temp(id,c));
    });
    result
}
#[derive(Clone, Copy)]
struct PointerMotion {
    points: [Pos2; 6],
    started: Instant,
    duration: Duration,
    timing: CursorCurve,
}
impl PointerMotion {
    fn new(from: Pos2, to: Pos2, now: Instant, velocity: Vec2) -> Self {
        Self::with_curve(from,to,now,velocity,CursorCurve::default())
    }
    fn with_curve(from:Pos2,to:Pos2,now:Instant,velocity:Vec2,curve:CursorCurve)->Self {
        // Keep momentum on an in-flight retarget; custom easing applies to
        // newly started paths rather than reintroducing a stop at every RPC.
        let timing=if velocity.length()>1. { CursorCurve::default() } else { curve };
        let delta = to - from;
        let distance = delta.length();
        // Near targets settle quickly; long cross-screen moves have enough
        // time to read but no fixed 420 ms latency on every tool call.
        let duration = Duration::from_secs_f32((0.105 + distance * 0.00042).clamp(0.115, 0.285));
        let normal = if distance > 1. {
            Vec2::new(-delta.y, delta.x) / distance
        } else {
            Vec2::ZERO
        };
        let bend = normal * (distance * 0.16).min(36.);
        // Quintic Bezier: carry the previous screen-space velocity on
        // retargets, follow a curve and settle at exactly the target.
        let limit = distance * 2.5 / duration.as_secs_f32();
        let velocity = if velocity.length() > limit && limit > 0. {
            velocity.normalized() * limit
        } else if distance <= 1. { Vec2::ZERO } else { velocity };
        Self {
            points: [
                from,
                from + velocity * (duration.as_secs_f32() / 5.),
                from + delta * 0.30 + bend,
                from + delta * 0.72 + bend,
                to,
                to,
            ],
            started: now, duration, timing,
        }
    }
    fn fraction(self, now: Instant) -> f32 {
        (now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32()).clamp(0., 1.)
    }
    fn destination(self) -> Pos2 { self.points[5] }
    fn at(self, now: Instant) -> Pos2 {
        let t = self.timing.at(self.fraction(now));
        let mut p = self.points;
        for n in (1..6).rev() {
            for i in 0..n { p[i] = p[i] + (p[i+1] - p[i]) * t; }
        }
        p[0]
    }
    fn velocity(self, now: Instant) -> Vec2 {
        let u=self.fraction(now);
        let t=self.timing.at(u);
        let rate=if self.timing.identity(){1.}else{let a=(u-0.001).max(0.);let b=(u+0.001).min(1.);(self.timing.at(b)-self.timing.at(a))/(b-a).max(0.0001)};
        let mut v = std::array::from_fn::<_, 5, _>(|i| (self.points[i+1] - self.points[i]) * (5. / self.duration.as_secs_f32()));
        for n in (1..5).rev() {
            for i in 0..n { v[i] = v[i] + (v[i+1] - v[i]) * t; }
        }
        v[0]*rate
    }
    fn moving(self, now: Instant) -> bool {
        self.points[0].distance(self.destination()) > 1. && self.fraction(now) < 1.
    }
}

pub(crate) fn paint(ctx: &egui::Context, rect: Rect, id: &str, from_bridge: bool) {
    if !visible()
        || rect.width() < 100.
        || rect.height() < 120.
        || ctx.memory(|m| m.top_modal_layer().is_some())
        || egui::Popup::is_any_open(ctx)
    {
        return;
    }
    let now = Instant::now();
    let mut peers = if from_bridge {
        DISPLAY
            .lock()
            .map(|d| {
                d.peers
                    .iter()
                    .filter(|p| p.project == id && now.saturating_duration_since(p.seen) < SHOW_FOR)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    } else if let Ok(mut list) = PEERS.lock() {
        prune(&mut list, now);
        list.iter()
            .filter(|p| p.project == id && now.saturating_duration_since(p.seen) < SHOW_FOR)
            .cloned()
            .collect()
    } else {
        return;
    };
    // Stable first five currently active identities: keep a phone usable
    // even with more sessions connected. Listing peers is still independent.
    peers.sort_by_key(|p| (p.shared,p.slot));
    peers.truncate(MAX_VISIBLE);
    if peers.is_empty() {
        return;
    }
    let tracks = ctx
        .data(|d| d.get_temp::<Tracks>(tracks_id()))
        .unwrap_or_default();
    let motion_key = egui::Id::unique(("mcp-pointer-motion", id));
    let mut motions = ctx
        .data(|d| d.get_temp::<std::collections::HashMap<u64, PointerMotion>>(motion_key))
        .unwrap_or_default();
    motions.retain(|key, _| peers.iter().any(|p| p.id == *key));
    let mut moving = false;
    let timing=cursor_curve();
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("mcp-presence"),
        ))
        .with_clip_rect(rect);
    let font = crate::theme::font_semibold(11.);
    let mut placed: Vec<Rect> = Vec::with_capacity(peers.len());
    for p in &peers {
        let [r, g, b] = COLORS[p.slot];
        let color = Color32::from_rgb(r, g, b);
        let [x, y] = p.target;
        let fallback = Pos2::new(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        );
        let target = p.anchor.as_ref().and_then(|a| anchor_tip(a, &tracks));
        let (dest, onscreen) = target.unwrap_or((fallback, p.anchor.is_none()));
        let dest = Pos2::new(
            dest.x.clamp(rect.left() + 5., rect.right() - 22.),
            dest.y.clamp(rect.top() + 5., rect.bottom() - 22.),
        );
        let motion = motions.entry(p.id).or_insert_with(|| PointerMotion::new(dest, dest, now, Vec2::ZERO));
        if motion.destination().distance(dest) > 1. {
            *motion = PointerMotion::with_curve(motion.at(now), dest, now, motion.velocity(now),timing);
        }
        let raw = motion.at(now);
        let tip = Pos2::new(
            raw.x.clamp(rect.left() + 5., rect.right() - 22.),
            raw.y.clamp(rect.top() + 5., rect.bottom() - 22.),
        );
        moving |= motion.moving(now);
        // Exact anchored tip has a small colored halo at a trim/split target.
        if target.is_some() && onscreen && p.anchor.as_ref().is_some_and(|a| a.kind != "center") {
            painter.circle_stroke(dest, 5., Stroke::new(1.3, color));
        }

        // Familiar pointer silhouette, outlined for legibility on any footage.
        let points = vec![
            tip,
            tip + Vec2::new(3., 19.),
            tip + Vec2::new(8., 14.),
            tip + Vec2::new(12., 21.),
            tip + Vec2::new(15., 19.),
            tip + Vec2::new(11., 12.),
            tip + Vec2::new(20., 12.),
        ];
        // The concave polygon is drawn using two triangles plus a stem.
        painter.add(egui::Shape::convex_polygon(
            vec![points[0], points[1], points[6]],
            color,
            Stroke::new(1.1, Color32::WHITE),
        ));
        painter.line_segment([points[2], points[4]], Stroke::new(3.2, color));
        let name =
            painter.layout_no_wrap(p.name.clone(), font.clone(), Color32::from_rgb(19, 25, 33));
        let size = name.size() + Vec2::new(12., 7.);
        let at = |x: f32, y: f32| {
            Rect::from_min_size(
                Pos2::new(
                    x.clamp(
                        rect.left() + 3.,
                        (rect.right() - size.x - 3.).max(rect.left() + 3.),
                    ),
                    y.clamp(
                        rect.top() + 3.,
                        (rect.bottom() - size.y - 3.).max(rect.top() + 3.),
                    ),
                ),
                size,
            )
        };
        let mut badge = at(tip.x + 15., tip.y + 19.);
        for (dx, dy) in [
            (15., 19.),
            (-size.x - 7., 19.),
            (15., -size.y - 4.),
            (-size.x - 7., -size.y - 4.),
            (15., 19. + size.y + 4.),
            (-size.x - 7., 19. + size.y + 4.),
            (15., -2. * size.y - 8.),
        ] {
            let candidate = at(tip.x + dx, tip.y + dy);
            if placed.iter().all(|b| !b.expand(2.).intersects(candidate)) {
                badge = candidate;
                break;
            }
        }
        placed.push(badge);
        if badge.center().distance(tip) > 40. {
            painter.line_segment(
                [tip + Vec2::new(7., 9.), badge.center()],
                Stroke::new(0.8, color),
            );
        }
        painter.rect_filled(badge, 5, color);
        painter.galley(badge.min + Vec2::new(6., 3.5), name, Color32::BLACK);
    }
    ctx.data_mut(|d| d.insert_temp(motion_key, motions));
    // Smooth screen-space paths across layout and target changes.
    if moving {
        // Present on the next compositor/vsync frame, rather than
        // imposing a 16 ms *extra* timer that limits high-refresh displays.
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_cursor_curve_settings() {
        let Some(dir)=std::env::var_os("EXOMOTION_ELEVENLABS_CAPTURE_DIR") else{return;};
        crate::server::with_temporary_library(||{
            let ctx=egui::Context::default();crate::theme::apply(&ctx);
            ctx.set_os(egui::os::OperatingSystem::Android);
            let mut textures=exomotion_raster::Textures::new();
            let size=Vec2::new(360.,430.);
            save_cursor_curve(CursorCurve{control:[0.76,0.,0.24,1.]}).unwrap();
            for step in 0..3 {
                let out=ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),..Default::default()},|ui|{
                    ui.heading("MCP cursor settings");cursor_curve_ui_open(ui,true).unwrap();
                });
                for (&id,ds) in &out.textures_delta.set {
                    for d in ds {
                        let egui::ImageData::Color(im)=&d.image;
                        if let Some([x,y])=d.pos{if let Some(dst)=textures.get_mut(&id){let dst=std::sync::Arc::make_mut(dst);for j in 0..im.height(){for i in 0..im.width(){dst[(x+i,y+j)]=im[(i,j)];}}}}
                        else{textures.insert(id,im.clone());}
                    }
                }
                if step==2 {
                    let meshes=ctx.tessellate(out.shapes.clone(),out.pixels_per_point);
                    let mut img=image::RgbaImage::new(360,430);
                    exomotion_raster::compose(&mut img,[0,0,0,255],&meshes,&textures).unwrap();
                    image::DynamicImage::ImageRgba8(img).into_rgb8().save(std::path::PathBuf::from(&dir).join("cursor-curve-settings.jpg")).unwrap();
                    assert_eq!(cursor_curve().control,[0.76,0.,0.24,1.]);
                }
                out.drop_without_applying_deltas();
            }
            // Restore the default for subsequent deterministic cursor tests.
            *curve_setting().lock().unwrap()=CursorCurve::default();
        });
    }
    #[test]
    fn custom_cursor_curve_is_bounded_and_strong_s_changes_timing() {
        let c=CursorCurve{control:[0.76,0.,0.24,1.]};
        assert!(c.valid());
        assert!(c.at(0.25)<0.15 && c.at(0.75)>0.85);
        let mut prev=0.;
        for i in 0..=120 {let y=c.at(i as f32/120.);assert!(y>=prev-0.001 && y<=1.);prev=y;}
        assert!(!CursorCurve{control:[1.,0.,0.,1.]}.valid());
    }
    #[test]
    fn accurate_timeline_edge_and_curve() {
        let now = Instant::now();
        let mut tracks = Tracks::new();
        tracks.insert(
            "layer-a".into(),
            TrackGeometry {
                visible: Rect::from_min_max(Pos2::new(80., 100.), Pos2::new(280., 124.)),
                full: Rect::from_min_max(Pos2::new(60., 100.), Pos2::new(280., 124.)),
                frame_origin: 40.,
                pixels_per_frame: 2.,
            },
        );
        assert_eq!(
            anchor_tip(
                &Anchor {
                    layer_id: "layer-a".into(),
                    kind: "frame".into(),
                    frame: Some(70)
                },
                &tracks
            ),
            Some((Pos2::new(180., 112.), true))
        );
        assert_eq!(
            anchor_tip(
                &Anchor {
                    layer_id: "layer-a".into(),
                    kind: "start".into(),
                    frame: None
                },
                &tracks
            ),
            Some((Pos2::new(80., 112.), false))
        );
        let motion = PointerMotion::new(Pos2::new(100., 100.), Pos2::new(300., 100.), now, Vec2::ZERO);
        let middle = motion.at(now + motion.duration / 2);
        assert!((middle.y - 100.).abs() > 10.);
        assert_eq!(motion.at(now + motion.duration), motion.destination());
        assert!(motion.duration < Duration::from_millis(220));
        for hz in [60., 120.] {
            let dt = Duration::from_secs_f64(1. / hz);
            let mut last = motion.at(now);
            let mut samples = 0;
            let mut t = dt;
            while t < motion.duration {
                let p = motion.at(now + t);
                assert!(p.distance(last) < 60., "{hz} Hz discontinuity");
                assert!(p.is_finite());
                last = p; samples += 1; t += dt;
            }
            assert!(samples >= (motion.duration.as_secs_f64() * hz).floor() as usize - 1);
        }
        let retarget_t = now + motion.duration / 2;
        let v = motion.velocity(retarget_t);
        let q = motion.at(retarget_t);
        let next = PointerMotion::new(q, Pos2::new(360., 200.), retarget_t, v);
        assert_eq!(next.at(retarget_t), q);
        assert!((next.velocity(retarget_t) - v).length() < 0.1);
        assert_eq!(next.at(retarget_t + next.duration), next.destination());
    }

    #[test]
    fn shared_activity_has_no_session_capability_and_keeps_scopes_separate() {
        let args=json!({"project_id":"shared-scope-fixture"});
        observe(None,false,"project_get",&args,"shared-scope-fixture",Activity::Start);
        let rows=||call("presence_list",&args,None,false).unwrap()["agents"].as_array().unwrap().clone();
        assert!(rows().is_empty());
        observe(None,false,"layer_add",&args,"shared-scope-fixture",Activity::Start);
        let first=rows();assert_eq!(first.len(),1);
        assert_eq!(first[0]["identity"],"shared_activity");
        observe(None,false,"layer_update",&args,"shared-scope-fixture",Activity::Failure);
        assert_eq!(rows()[0]["id"],first[0]["id"]);
        observe(None,true,"scene3d_build",&args,"shared-scope-fixture",Activity::Start);
        assert_eq!(rows().len(),2);
        assert!(!exists("",false));assert!(!exists("",true));
        assert!(call("presence_move",&json!({"project_id":"shared-scope-fixture","x":0.1,"y":0.2}),Some(""),false).is_err());
        PEERS.lock().unwrap().retain(|p|p.project!="shared-scope-fixture");
        changed();assert!(rows().is_empty());
    }

    #[test]
    fn presence_tokens_scope_colors_and_coordinates() {
        let one = join(false, "Director").unwrap();
        let two = join(true, "Editor").unwrap();
        let args = json!({"project_id":"presence-fixture","x":0.23,"y":0.42});
        let a = call("presence_move", &args, Some(&one), false).unwrap();
        let b = call("presence_move", &args, Some(&two), true).unwrap();
        assert_ne!(a["color"], b["color"]);
        assert!(call("presence_move", &args, Some(&one), true).is_err());
        assert!(call(
            "presence_move",
            &json!({"project_id":"presence-fixture","x":1.2,"y":0}),
            Some(&one),
            false
        )
        .is_err());
        let rows = call(
            "presence_list",
            &json!({"project_id":"presence-fixture"}),
            None,
            false,
        )
        .unwrap();
        assert_eq!(rows["agents"].as_array().unwrap().len(), 2);
        assert!(!rows.to_string().contains(&one) && !rows.to_string().contains(&two));
        assert_eq!(
            call("presence_list", &json!({"project_id":"other"}), None, false).unwrap()["agents"],
            json!([])
        );
        let snapshot = view_snapshot(&json!({}), Some("presence-fixture")).unwrap();
        assert!(!snapshot.to_string().contains(&one));
        sync_display(&snapshot);
        assert_eq!(DISPLAY.lock().unwrap().peers.len(), 2);
        assert!(view_snapshot(&display_request(), Some("presence-fixture")).is_none());
        remove(&one, false);
        remove(&two, true);
    }
}
