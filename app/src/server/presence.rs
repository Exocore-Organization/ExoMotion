//! Ephemeral, non-interactive editor presence. No cursor data is persisted
//! in projects, exported frames, or session files. Tokens are capabilities
//! scoped to the existing local/private-tunnel authorization boundary.
use super::*;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_PEERS: usize = 16;
const TTL: Duration = Duration::from_secs(120);
const SHOW_FOR: Duration = Duration::from_secs(35);
const SLIDE: Duration = Duration::from_millis(220);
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
        });
    }
}

#[derive(Clone)]
struct Peer {
    key: String,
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
    }
    fn public(&self) -> Value {
        let [r, g, b] = COLORS[self.slot];
        json!({"id":self.id,"name":self.name,"color":format!("#{r:02x}{g:02x}{b:02x}"),
            "project_id":self.project,"position":self.target,"action":self.action,
            "position_source":if self.explicit {"agent"} else {"activity"}})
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
    let slot = (0..MAX_PEERS)
        .find(|i| !peers.iter().any(|p| p.slot == *i))
        .ok_or("All 16 presence slots are in use. Existing editing tools remain available.")?;
    let id = SERIAL.fetch_add(1, Ordering::Relaxed);
    let name = clean_label(name, 28);
    let target = [
        0.22 + (slot % 4) as f32 * 0.19,
        0.25 + ((slot / 4) % 4) as f32 * 0.12,
    ];
    peers.push(Peer {
        key: key.clone(),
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
    peers.iter().any(|p| p.key == key && p.remote == remote)
}
pub(super) fn remove(key: &str, remote: bool) {
    if let Ok(mut peers) = PEERS.lock() {
        peers.retain(|p| !(p.remote == remote && p.key == key));
    }
    changed();
}
pub(super) fn clear_scope(remote: bool) {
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
            .find(|p| p.remote == remote && p.key == key)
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
        .find(|p| p.remote == remote && p.key == key)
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

// Real MCP calls get an activity pointer even if a client doesn't explicitly
// send mouse coordinates. These positions are illustrative tool-region
// anchors, not fabricated OS mouse input, and never change the project.
pub(super) fn observe(key: Option<&str>, remote: bool, name: &str, args: &Value, success: bool) {
    let Some(key) = key else { return };
    if handles(name) || !exists(key, remote) {
        return;
    }
    let region = if name.starts_with("timeline_")
        || name.starts_with("marker_")
        || name == "scene_cut"
        || name == "layer_trim"
        || name == "layer_move"
    {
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
    // Use the already guarded ID where supplied. Legacy clients receive
    // actual active-project scope only after a successful tool call.
    let scope = project_id(&args["project_id"])
        .map(str::to_owned)
        .or_else(|| {
            if success && project_path().is_file() {
                live::presence_project()
                    .or_else(|| load_project(&project_path()).ok().map(|p| p.id))
                    .filter(|id| id.len() <= 128)
            } else {
                None
            }
        });
    let now = Instant::now();
    let Ok(mut peers) = PEERS.lock() else { return };
    let Some(p) = peers
        .iter_mut()
        .find(|p| p.remote == remote && p.key == key)
    else {
        return;
    };
    if let Some(project) = scope {
        p.project = project;
    }
    p.seen = now;
    if p.project.is_empty() {
        return;
    }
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
        if success {
            label
        } else {
            format!("Checking {label}")
        },
        false,
        now,
    );
    drop(peers);
    changed();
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
    let peers = if from_bridge {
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
    if peers.is_empty() {
        return;
    }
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
        let [x, y] = p.position(now);
        let tip = Pos2::new(
            (rect.left() + x * rect.width()).clamp(rect.left() + 5., rect.right() - 22.),
            (rect.top() + y * rect.height()).clamp(rect.top() + 5., rect.bottom() - 22.),
        );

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
    // Smooth short transitions; otherwise idle repaint only at expiry.
    if peers
        .iter()
        .any(|p| now.saturating_duration_since(p.moved) < SLIDE)
    {
        ctx.request_repaint_after(Duration::from_millis(16));
    } else {
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
