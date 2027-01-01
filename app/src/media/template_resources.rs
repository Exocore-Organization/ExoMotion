//! Fully installed resource packs, with bounded local thumbnail generation.
use super::picker::ResourceKind;
use crate::{
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, RichText, Vec2};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::mpsc::{self, Receiver, TryRecvError},
};

// Serialize local media/model preparation and thumbnails on low-memory devices.
// Lock acquisition happens only on background workers.
pub(super) static RESOURCE_WORK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub(super) fn retry_pack<T>(mut call: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for _ in 0..8 {
        match call() {
            Err(e) if e.contains("Another template operation is running") => {
                std::thread::sleep(std::time::Duration::from_millis(35))
            }
            result => return result,
        }
    }
    call()
}
#[derive(Clone)]
pub(super) struct Choice {
    pub id: String,
    pub path: String,
    pub kind: ResourceKind,
    pub animation: Option<FrameSequence>,
}
#[derive(Clone)]
pub(super) struct FrameSequence {
    pub paths: Vec<String>,
    pub fps: u32,
    pub name: String,
}
pub(super) fn still_frame_path(path: &str) -> bool {
    matches!(path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp"))
}
#[derive(Clone, Copy)]
enum Preview {
    Cover,
    Image,
    Model,
}
// At most one preview decode is active. 24 small GPU textures cover ordinary
// phone and desktop viewports without caching an entire large resource pack.
const MAX_THUMBS: usize = 24;

struct ThumbTask {
    key: String,
    rx: Receiver<Result<egui::ColorImage, String>>,
}
#[derive(Default)]
pub(super) struct Packs {
    rows: Option<Vec<Value>>,
    selected: Option<(String, String, String)>, // id, name, installed version
    files: Vec<Value>,
    query: String,
    filter: Filter,
    group_filter: Option<String>,
    action_filter: SpriteAction,
    list_view: bool,
    selecting_frames: bool,
    selected_frames: Vec<String>,
    frame_fps: u32,
    frame_name: String,
    review_frames: bool,
    frame_filters_open: bool,
    task: Option<Receiver<Result<Value, String>>>,
    error: String,
    thumbs: HashMap<String, egui::TextureHandle>,
    lru: VecDeque<String>,
    visible_thumbs: HashSet<String>, // admitted visible keys from the last UI pass
    failed: HashSet<String>,
    thumb: Option<ThumbTask>,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Characters,
    Worlds,
    Props,
    Images,
    Audio,
    Sources,
}
impl Filter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Characters => "Characters",
            Self::Worlds => "Locations",
            Self::Props => "Props",
            Self::Images => "Images",
            Self::Audio => "Audio",
            Self::Sources => "Sources",
        }
    }
    fn includes(self, path: &str, kind: ResourceKind) -> bool {
        match self {
            Self::All => true,
            Self::Characters => matches!(kind, ResourceKind::Model | ResourceKind::Rig) && path.starts_with("characters/"),
            Self::Worlds => (kind==ResourceKind::Model && path.starts_with("worlds/")) || (kind==ResourceKind::World && (path.starts_with("worlds/")||path.starts_with("special-stages/"))),
            Self::Props => kind == ResourceKind::Model && path.starts_with("props/"),
            Self::Images => kind == ResourceKind::Visual,
            Self::Audio => kind == ResourceKind::Audio,
            Self::Sources => kind == ResourceKind::Model && path.ends_with(".blend"),
        }
    }
    fn has_groups(self) -> bool {
        matches!(self, Self::Characters | Self::Worlds | Self::Audio | Self::Props)
    }
    fn includes_2d(self, path: &str, kind: ResourceKind) -> bool {
        match self {
            Self::Characters => matches!(kind, ResourceKind::Visual | ResourceKind::Rig) && path.starts_with("characters/"),
            Self::Worlds => matches!(kind,ResourceKind::Visual|ResourceKind::World) && (path.starts_with("worlds/") || path.starts_with("special-stages/")),
            Self::Props => kind == ResourceKind::Visual && path.starts_with("props/"),
            _ => self.includes(path, kind),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum SpriteAction {
    #[default]
    All,
    Idle,
    Walk,
    Run,
    Jump,
    Roll,
    Dash,
    Combat,
    Hurt,
    Other,
}
impl SpriteAction {
    const OPTIONS: [Self; 9] = [Self::Idle, Self::Walk, Self::Run, Self::Jump,
        Self::Roll, Self::Dash, Self::Combat, Self::Hurt, Self::Other];
    fn label(self) -> &'static str {
        match self {
            Self::All => "All actions",
            Self::Idle => "Idle",
            Self::Walk => "Walk",
            Self::Run => "Run",
            Self::Jump => "Jump",
            Self::Roll => "Roll",
            Self::Dash => "Dash",
            Self::Combat => "Combat",
            Self::Hurt => "Hurt",
            Self::Other => "Other / unclassified",
        }
    }
    fn declared(value: &str) -> Option<Self> {
        Some(match value {
            "idle" => Self::Idle,
            "walk" => Self::Walk,
            "run" => Self::Run,
            "jump" => Self::Jump,
            "roll" => Self::Roll,
            "dash" => Self::Dash,
            "combat" => Self::Combat,
            "hurt" => Self::Hurt,
            "other" => Self::Other,
            _ => return None,
        })
    }
    fn includes(self, item: Self) -> bool {
        self == Self::All || self == item
            || (self == Self::Combat && matches!(item, Self::Roll | Self::Dash | Self::Hurt))
    }
}
fn is_sprite_resource(path: &str, kind: ResourceKind) -> bool {
    path.starts_with("characters/") && kind == ResourceKind::Visual
        && !path.to_ascii_lowercase().ends_with(".mp4")
}
fn sprite_action(meta: &Value, path: &str) -> SpriteAction {
    // An explicit verified sidecar is authoritative, including "other".
    // Old packs without one get conservative exact filename token matching.
    if let Some(action) = meta["action"].as_str().and_then(SpriteAction::declared) {
        return action;
    }
    let filename = name_for(path).to_ascii_lowercase();
    let words = filename.split_whitespace().collect::<Vec<_>>();
    let has = |names: &[&str]| words.iter().any(|word| names.contains(word));
    if has(&["hurt", "damage", "knockback", "hitstun", "ko"]) { SpriteAction::Hurt }
    else if has(&["attack", "combat", "punch", "kick", "slash", "battle"]) { SpriteAction::Combat }
    else if has(&["dash", "dashing"]) { SpriteAction::Dash }
    else if has(&["roll", "rolling"]) { SpriteAction::Roll }
    else if has(&["jump", "jumping"]) { SpriteAction::Jump }
    else if has(&["run", "running", "sprint", "sprinting"]) { SpriteAction::Run }
    else if has(&["walk", "walking"]) { SpriteAction::Walk }
    else if has(&["idle", "stand", "standing"]) { SpriteAction::Idle }
    else { SpriteAction::Other }
}
fn sprite_title(meta: &Value, path: &str) -> String {
    meta["displayName"].as_str().filter(|s| !s.is_empty())
        .map(str::to_owned).unwrap_or_else(|| name_for(path))
}
fn sprite_matches_query(meta: &Value, path: &str, query: &str) -> bool {
    // For labelled assets search the corrected title instead of obsolete
    // filename semantics; keep group and category searchable in all cases.
    let group = resource_group(path).map(group_label).unwrap_or_default();
    let action = sprite_action(meta, path);
    let battle = if SpriteAction::Combat.includes(action) { " combat battle" } else { "" };
    let title = sprite_title(meta, path);
    let ext = path.rsplit('.').next().unwrap_or("");
    let synonyms = match action {
        SpriteAction::Idle => "idle standing stand",
        SpriteAction::Walk => "walk walking",
        SpriteAction::Run => "run running sprint sprinting",
        SpriteAction::Jump => "jump jumping",
        SpriteAction::Roll => "roll rolling",
        SpriteAction::Dash => "dash dashing",
        SpriteAction::Combat => "attack fighting",
        SpriteAction::Hurt => "hurt hit damage knockback",
        _ => "",
    };
    let searchable = format!("{title} {group} {} {synonyms} {ext}{battle}", action.label())
        .to_ascii_lowercase().replace(['-', '_'], " ");
    query.replace(['-', '_'], " ").split_whitespace().all(|word| searchable.contains(word))
        || (meta["displayName"].as_str().is_none() && matches_resource_query(path, query, true))
}
fn only_2d(row: &Value) -> bool {
    row["tags"].as_array().is_some_and(|tags| tags.iter().any(|t| t == "2d") && !tags.iter().any(|t| t == "3d"))
}
fn installed(rows: &Value) -> Vec<Value> {
    rows["templates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            matches!(r["status"].as_str(), Some("installed" | "update_available"))
                && r["installedHasAssets"] == true
                && r["packReady"] == true
        })
        .cloned()
        .collect()
}
fn name_for(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(name)
        .replace(['_', '-'], " ")
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// Stable, exact relative folder keys, not display labels. Group by the first
/// resource-specific directory rather than generic leaves such as animations/.
fn resource_group(path: &str) -> Option<&str> {
    let (category, rest) = path.split_once('/')?;
    if !matches!(category, "characters" | "worlds" | "special-stages" | "props" | "audio") {
        return None;
    }
    Some(if let Some((folder, _)) = rest.split_once('/') {
        &path[..category.len() + 1 + folder.len()]
    } else {
        category
    })
}
fn group_label(key: &str) -> String {
    let Some((category, folder)) = key.split_once('/') else {
        return format!("Ungrouped {}", name_for(key));
    };
    let label = |name: &str| {
        name.replace(['_', '-'], " ")
            .split_whitespace()
            .map(|word| match word.to_ascii_lowercase().as_str() {
                "sfx" | "ui" | "qa" | "2d" | "3d" | "rgb" => word.to_ascii_uppercase(),
                _ => {
                    let mut chars = word.chars();
                    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    if category == "worlds" {
        // Some tile-map packs encode their exact zone/act slot as a suffix.
        // Preserve that code visibly instead of collapsing duplicate scenes.
        if let Some((name, slot)) = folder.rsplit_once('-') {
            let b = slot.as_bytes();
            if b.len() == 5 && b[0] == b'z' && b[1].is_ascii_hexdigit()
                && b[2].is_ascii_hexdigit() && b[3] == b'a' && b[4].is_ascii_digit()
            {
                return format!("{} · {}", label(name), slot.to_ascii_uppercase());
            }
        }
    }
    if category == "special-stages" && folder.starts_with("special-") {
        return format!("Special Stage {}", label(&folder["special-".len()..]));
    }
    label(folder)
}
fn resource_size(bytes: u64) -> String {
    if bytes < 1_000 {
        format!("{bytes} B")
    } else if bytes < 1_000_000 {
        format!("{:.1} KB", bytes as f64 / 1_000.)
    } else {
        format!("{:.2} MB", bytes as f64 / 1_000_000.)
    }
}
fn matches_resource_query(path: &str, query: &str, is_2d: bool) -> bool {
    if !is_2d {
        return path.to_lowercase().contains(query) || name_for(path).to_lowercase().contains(query);
    }
    let normalized = path.to_lowercase().replace(['-', '_'], " ");
    let group = resource_group(path).map(group_label).unwrap_or_default().to_lowercase();
    let asset = name_for(path).to_lowercase();
    query.replace(['-','_'], " ").split_whitespace().all(|word| normalized.contains(word) || group.contains(word) || asset.contains(word))
}
fn reference(path: &str, kind: ResourceKind) -> bool {
    kind == ResourceKind::Visual
        && (path.contains("/previews/")
            || (path.starts_with("worlds/") && !path.contains("/textures/")))
}
fn glb_counterpart(path: &str) -> Option<String> {
    path.strip_suffix(".blend")
        .map(|stem| format!("{stem}.glb"))
}
fn blend_counterpart(path: &str) -> Option<String> {
    path.strip_suffix(".glb")
        .map(|stem| format!("{stem}.blend"))
}
fn thumb_key(id: &str, version: &str, path: &str) -> String {
    format!("{id}/{version}/{path}")
}
impl Packs {
    fn start(&mut self, ctx: &egui::Context, op: &'static str, args: Value) {
        if self.task.is_some() {
            return;
        }
        self.error.clear();
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("exo-pack-index".into())
            .spawn(move || {
                let _work = RESOURCE_WORK.lock().unwrap_or_else(|e| e.into_inner());
                let _ = tx.send(retry_pack(|| crate::server::template_action(op, &args)));
                ctx.request_repaint();
            }) {
            Ok(_) => self.task = Some(rx),
            Err(e) => self.error = format!("Unable to read pack: {e}"),
        }
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        // Reopening/refreshing the library can reveal a same-version replacement.
        // Discard texture results and negative thumbnail cache from old generations.
        self.thumbs.clear();
        self.lru.clear();
        self.visible_thumbs.clear();
        self.failed.clear();
        self.thumb = None;
        self.selected = None;
        self.clear_frame_selection();
        self.files.clear();
        self.query.clear();
        self.filter = Filter::All;
        self.group_filter = None;
        self.action_filter = SpriteAction::All;
        self.start(ctx, "template_list", json!({}));
    }
    pub(super) fn reset(&mut self) {
        if self.task.is_none() {
            self.thumbs.clear();
            self.lru.clear();
            self.visible_thumbs.clear();
            self.failed.clear();
            self.thumb = None;
            self.rows = None;
            self.selected = None;
            self.clear_frame_selection();
            self.files.clear();
            self.query.clear();
            self.error.clear();
            self.filter = Filter::All;
            self.group_filter = None;
            self.action_filter = SpriteAction::All;
        }
    }
    #[cfg(test)]
    pub(super) fn clear_previews_for_capture(&mut self) {
        self.thumbs.clear();
        self.lru.clear();
        self.visible_thumbs.clear();
        self.failed.clear();
        self.thumb = None;
    }
    #[cfg(test)]
    pub(super) fn preview_count(&self) -> usize {
        self.thumbs.len()
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(task) = self.task.take() {
            match task.try_recv() {
                Ok(Ok(v)) => {
                    if v["templates"].is_array() {
                        self.rows = Some(installed(&v));
                    } else if self.selected.as_ref().is_some_and(|(id, _, version)| {
                        v["id"] == id.as_str() && v["version"] == version.as_str()
                    }) {
                        self.files = v["assets"].as_array().cloned().unwrap_or_default();
                        if self.files.iter().any(|r| r["downloaded"] != true) {
                            self.error =
                                "Pack is incomplete. Complete the pack in Home → Templates first."
                                    .into();
                            self.files.clear();
                        }
                    } else {
                        self.error = "Pack changed. Return to Packs and reopen it.".into();
                        self.files.clear();
                    }
                }
                Ok(Err(e)) => {
                    self.error = e;
                    if self.rows.is_none() {
                        self.rows = Some(vec![])
                    }
                }
                Err(TryRecvError::Empty) => {
                    self.task = Some(task);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(TryRecvError::Disconnected) => {
                    self.error = "Pack reader stopped. Refresh to retry.".into()
                }
            }
        }
        if let Some(task) = self.thumb.take() {
            match task.rx.try_recv() {
                Ok(Ok(image)) => {
                    self.store_preview(ctx, task.key, image);
                }
                Ok(Err(error)) => {
                    #[cfg(test)]
                    eprintln!("Pack preview {}: {error}", task.key);
                    #[cfg(not(test))]
                    let _ = error;
                    self.failed.insert(task.key);
                }
                Err(TryRecvError::Disconnected) => {
                    self.failed.insert(task.key);
                }
                Err(TryRecvError::Empty) => {
                    self.thumb = Some(task);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
    }
    fn store_preview(&mut self, ctx: &egui::Context, key: String, image: egui::ColorImage) {
        if self.thumbs.contains_key(&key) {
            return;
        }
        // A worker can finish just as the user scrolls. Never evict a texture
        // still on-screen merely to admit a now-offscreen pending result.
        while self.thumbs.len() >= MAX_THUMBS {
            let Some(index) = self.lru.iter().position(|old| !self.visible_thumbs.contains(old)) else {
                return;
            };
            let Some(old) = self.lru.remove(index) else { return; };
            self.thumbs.remove(&old);
        }
        let tex = ctx.load_texture(
            format!("Pack preview {key}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.lru.push_back(key.clone());
        self.thumbs.insert(key, tex);
    }

    fn begin_visible_pass(&mut self, ui: &egui::Ui) {
        self.poll(ui.ctx());
        // Egui can run invisible sizing passes. Those must not erase the
        // actual viewport's pins or make background jobs evict live artwork.
        if ui.is_visible() {
            self.visible_thumbs.clear();
        }
    }

    fn request_preview(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        version: &str,
        path: &str,
        source: Preview,
    ) {
        let key = thumb_key(id, version, path);
        if self.thumb.is_some()
            || self.task.is_some()
            || self.thumbs.contains_key(&key)
            || self.failed.contains(&key)
        {
            return;
        }
        let (id, path) = (id.to_owned(), path.to_owned());
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        let started = std::thread::Builder::new()
            .name("exo-pack-preview".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| -> Result<egui::ColorImage, String> {
                    let _work = RESOURCE_WORK.lock().unwrap_or_else(|e| e.into_inner());
                    if matches!(source, Preview::Model) {
                        let (_, model) =
                            retry_pack(|| crate::server::template_cached_model_open(&id, &path))?;
                        return Ok(model.resource_thumbnail());
                    }
                    let bytes = match source {
                        Preview::Cover => {
                            retry_pack(|| crate::server::template_cached_pack_thumbnail(&id))?
                        }
                        Preview::Image => {
                            retry_pack(|| crate::server::template_cached_media_open(&id, &path))?.1
                        }
                        Preview::Model => unreachable!(),
                    };
                    let (w, h) = if matches!(source, Preview::Cover) {
                        (384, 240)
                    } else {
                        (192, 144)
                    };
                    let image = crate::media::decode_image(&bytes)?
                        .thumbnail(w, h)
                        .to_rgba8();
                    Ok(egui::ColorImage::from_rgba_unmultiplied(
                        [image.width() as usize, image.height() as usize],
                        image.as_raw(),
                    ))
                })
                .unwrap_or_else(|_| Err("Preview could not be decoded".into()));
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        if started.is_ok() {
            self.thumb = Some(ThumbTask { key, rx });
        } else {
            self.failed.insert(key);
        }
    }
    fn art(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        id: &str,
        version: &str,
        path: &str,
        source: Option<Preview>,
        icon: Icon,
    ) {
        // The scroll view lays out every card, including hundreds of clipped
        // ones. Only genuinely visible art may touch the LRU. Otherwise a
        // cached offscreen card becomes "recent" every frame and pushes the
        // header cover / first visible GIFs out in a perpetual decode loop.
        if !ui.is_rect_visible(rect) {
            return;
        }
        let p = theme::palette();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 9, p.viewport);
        let key = thumb_key(id, version, path);
        let can_preview = source.is_some() && !self.failed.contains(&key);
        let admitted = (can_preview || self.thumbs.contains_key(&key))
            && (self.visible_thumbs.contains(&key) || self.visible_thumbs.len() < MAX_THUMBS);
        if admitted {
            self.visible_thumbs.insert(key.clone());
        }
        if let Some(tex) = self.thumbs.get(&key) {
            if admitted {
                self.lru.retain(|k| k != &key);
                self.lru.push_back(key);
            }
            let size = tex.resolution_vec2();
            let pad = if matches!(source, Some(Preview::Model)) {
                8.
            } else {
                0.
            };
            let scale = ((rect.width() - pad * 2.).max(1.) / size.x)
                .min((rect.height() - pad * 2.).max(1.) / size.y);
            painter.image(
                tex.id(),
                egui::Rect::from_center_size(rect.center(), size * scale),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        } else {
            widgets::paint_icon(
                &painter,
                icon,
                egui::Rect::from_center_size(rect.center(), Vec2::splat(34.)),
                p.text_muted,
            );
            // Very large viewports may expose more cards than our cache cap.
            // Admit in stable draw order rather than endlessly decoding and
            // evicting the same visible cards. Scrolling exposes the rest.
            if admitted {
                if let Some(source) = source {
                    self.request_preview(ui.ctx(), id, version, path, source);
                }
            }
        }
    }
    fn status_line(&mut self, ui: &mut egui::Ui, busy: bool) {
        let p = theme::palette();
        if self.task.is_some() || busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(if busy {
                        "Preparing resource…"
                    } else {
                        "Reading installed pack…"
                    })
                    .size(12.)
                    .color(p.text_muted),
                );
            });
        }
        if !self.error.is_empty() {
            egui::Frame::new()
                .fill(p.danger_soft)
                .corner_radius(8)
                .inner_margin(9)
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.error).size(12.).color(p.danger));
                });
        }
    }
    fn offline_badge(ui: &mut egui::Ui, label: &str) {
        let p = theme::palette();
        egui::Frame::new()
            .fill(p.accent_soft)
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(9, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(7.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3., p.accent);
                    ui.label(
                        RichText::new(label)
                            .font(theme::font_semibold(11.))
                            .color(p.accent),
                    );
                });
            });
    }
    fn pack_card(&mut self, ui: &mut egui::Ui, row: &Value, width: f32, busy: bool) {
        let (Some(id), Some(name), Some(version)) = (
            row["id"].as_str(),
            row["name"].as_str(),
            row["installedVersion"].as_str(),
        ) else {
            return;
        };
        let p = theme::palette();
        let ctx = ui.ctx().clone();
        egui::Frame::new()
            .fill(p.panel)
            .stroke(egui::Stroke::new(1., p.border))
            .corner_radius(16)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width((width - 26.).max(1.));
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(w, (w * 0.56).clamp(120., 220.)),
                    egui::Sense::hover(),
                );
                self.art(
                    ui,
                    rect,
                    id,
                    version,
                    "@cover",
                    Some(Preview::Cover),
                    Icon::Template,
                );
                ui.add_space(7.);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(name)
                            .font(theme::font_bold(18.))
                            .color(p.text),
                    );
                });
                let files = row["packFiles"].as_u64().map(|n| format!("{n} files"));
                let bytes = row["packBytes"]
                    .as_u64()
                    .map(|n| format!("{:.2} MB", n as f64 / 1_000_000.));
                let detail = [Some(format!("v{version}")), files, bytes]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("  ·  ");
                ui.label(RichText::new(detail).size(12.).color(p.text_muted));
                ui.add_space(7.);
                Self::offline_badge(ui, "Ready offline");
                ui.add_space(8.);
                if ui
                    .add_enabled(
                        !busy && self.task.is_none(),
                        egui::Button::new(
                            RichText::new("Open pack")
                                .font(theme::font_semibold(14.))
                                .color(p.ink),
                        )
                        .fill(p.mint)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(10)
                        .min_size(Vec2::new(w, 42.)),
                    )
                    .clicked()
                {
                    self.selected = Some((id.into(), name.into(), version.into()));
                    self.files.clear();
                    self.filter = Filter::All;
                    self.group_filter = None;
                    self.action_filter = SpriteAction::All;
                    self.query.clear();
                    self.start(&ctx, "template_asset_list", json!({"id":id}));
                }
            });
    }
    fn asset_card(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        version: &str,
        meta: &Value,
        path: &str,
        kind: ResourceKind,
        width: f32,
        in_3d: bool,
        busy: bool,
    ) -> Option<Choice> {
        let p = theme::palette();
        let has_path = |candidate: &str| {
            self.files
                .iter()
                .any(|r| r["path"] == candidate && r["downloaded"] == true)
        };
        let native_path = glb_counterpart(path).filter(|candidate| has_path(candidate));
        let has_source = blend_counterpart(path).is_some_and(|candidate| has_path(&candidate));
        let preview_path = if kind==ResourceKind::World {
            meta["worldThumbnail"].as_str().unwrap_or(path)
        } else {native_path.as_deref().unwrap_or(path)};
        let source_only = path.ends_with(".blend") && native_path.is_none();
        let preview_failed = self.failed.contains(&thumb_key(id, version, preview_path));
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_uppercase();
        let source = match kind {
            ResourceKind::Model => Some(Preview::Model),
            ResourceKind::Visual if ext != "MP4" => Some(Preview::Image),
            ResourceKind::World => Some(Preview::Image),
            _ => None,
        };
        let icon = match kind {
            ResourceKind::Model => Icon::Polygon,
            ResourceKind::Visual => Icon::Media,
            ResourceKind::Audio => Icon::Music,
            ResourceKind::Rig => Icon::Parent,
            ResourceKind::World => Icon::Media,
        };
        let selected_index = self.selected_frames.iter().position(|p| p == path);
        let frame_mode = self.selecting_frames && !in_3d;
        let regular_action = match kind {
            ResourceKind::Model if native_path.is_some() => "Use GLB",
            ResourceKind::Model if source_only && preview_failed => "Source only",
            ResourceKind::Model if in_3d => "Add model",
            ResourceKind::Model => "Open 3D",
            ResourceKind::Visual if in_3d => "Add plane",
            ResourceKind::Visual => "Add media",
            ResourceKind::Audio => "Add audio",
            ResourceKind::Rig => "Add editable rig",
            ResourceKind::World => "Add world",
        };
        let frame_action = selected_index.map_or_else(|| "Select frame".to_owned(), |i| format!("Frame {} · Remove", i + 1));
        let action = if frame_mode { frame_action.as_str() } else { regular_action };
        let is_2d = self.rows.as_ref().is_some_and(|rows| rows.iter().any(|row| row["id"] == id && only_2d(row)));
        let world_kind = if meta["worldGrouped"] == true { "Grouped world" } else { "Ready world" };
        let world_label=format!("{world_kind} · {} layers",meta["worldLayerCount"].as_u64().unwrap_or(0));
        let kind_label = if kind==ResourceKind::World {world_label.as_str()} else if native_path.is_some() {
            "Source · GLB preview"
        } else if source_only && preview_failed {
            "Source · GLB needed"
        } else if has_source {
            "3D + source"
        } else if !is_2d && reference(path, kind) {
            "Reference"
        } else {
            match kind {
                ResourceKind::Model => "3D model",
                ResourceKind::Visual if ext == "MP4" => "Video",
                ResourceKind::Visual if ext == "GIF" => "Sprite animation",
                ResourceKind::Visual => "Image",
                ResourceKind::Audio => "Audio",
                ResourceKind::Rig => "2D joint rig",
                ResourceKind::World => "Ready world",
            }
        };
        let fits = kind == ResourceKind::Model || kind==ResourceKind::World
            || meta["sizeBytes"].as_u64().unwrap_or(u64::MAX) <=
                if kind == ResourceKind::Rig { 32 << 20 } else { crate::media::LIMIT as u64 };
        let enabled = !busy && self.task.is_none() && fits && !(source_only && preview_failed)
            && (!frame_mode || (still_frame_path(path) && (selected_index.is_some() || self.selected_frames.len() < crate::sprite_animation::MAX_FRAMES)));
        // In normal 2D browsing, the explicit Select button starts a GIF
        // sequence with this image. It never adds the original image as a layer.
        let can_select = !in_3d && !frame_mode && kind == ResourceKind::Visual
            && still_frame_path(path);
        let mut chosen = false;
        let mut select_requested = false;
        egui::Frame::new()
            .fill(p.panel)
            .stroke(egui::Stroke::new(1., if frame_mode && selected_index.is_some() {p.accent} else {p.border}))
            .inner_margin(9)
            .corner_radius(10)
            .show(ui, |ui| {
                ui.set_width((width - 20.).max(1.));
                let draw_art = |this: &mut Self, ui: &mut egui::Ui, w: f32, h: f32, chosen: &mut bool| {
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), if frame_mode && enabled {egui::Sense::click()} else {egui::Sense::hover()});
                    *chosen |= frame_mode && enabled && response.clicked();
                    this.art(ui, rect, id, version, preview_path, source, icon);
                    let fmt = ui.painter().layout_no_wrap(
                        selected_index.map_or_else(||ext.clone(),|i|format!("FRAME {}",i+1)),
                        theme::font_mono_semibold(10.),
                        p.text_on_art,
                    );
                    let badge = egui::Rect::from_min_size(
                        rect.left_top() + egui::vec2(6., 6.),
                        fmt.size() + egui::vec2(12., 7.),
                    );
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(badge, 5, if selected_index.is_some() {p.accent} else {p.thumbnail_overlay});
                    painter.galley(badge.left_top() + egui::vec2(6., 3.5), fmt, if selected_index.is_some() {p.accent_text} else {p.text_on_art});
                };
                let text_and_add = |ui: &mut egui::Ui, chosen: &mut bool, select_requested: &mut bool| {
                    if is_2d && kind!=ResourceKind::World && !frame_mode {
                        if let Some(group) = resource_group(path) {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if is_sprite_resource(path, kind) {
                                        let action = sprite_action(meta, path);
                                        if action == SpriteAction::Other { group_label(group) }
                                        else { format!("{} · {}", group_label(group), action.label()) }
                                    } else { group_label(group) })
                                        .font(theme::font_medium(11.))
                                        .color(p.accent),
                                ).wrap(),
                            ).on_hover_text(group);
                        }
                    }
                    let title = if kind==ResourceKind::World {meta["worldName"].as_str().map(str::to_owned).unwrap_or_else(||name_for(path))}
                        else if is_2d && is_sprite_resource(path, kind) { sprite_title(meta, path) }
                        else { name_for(path) };
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .font(theme::font_semibold(14.))
                                .color(p.text),
                        )
                        .truncate(),
                    )
                    .on_hover_text(path);
                    if !frame_mode { ui.label(
                        RichText::new(if kind==ResourceKind::World {kind_label.to_owned()} else {format!(
                            "{kind_label}  ·  {}",
                            resource_size(meta["sizeBytes"].as_u64().unwrap_or_default())
                        )})
                        .size(11.)
                        .color(p.text_muted),
                    ); }
                    ui.add_space(if frame_mode {1.} else {4.});
                    let add = |ui: &mut egui::Ui, width: f32| {
                        ui.add_enabled(
                            enabled,
                            egui::Button::new(
                                RichText::new(action)
                                    .font(theme::font_semibold(13.))
                                    .color(p.accent),
                            )
                            .fill(if frame_mode && selected_index.is_some() { p.accent_soft } else { p.panel_alt })
                            .stroke(egui::Stroke::new(1., if frame_mode && selected_index.is_some() { p.accent } else { p.border }))
                            .corner_radius(8)
                            .min_size(Vec2::new(width, 36.)),
                        )
                        .on_hover_text(if frame_mode {
                            "Toggle this frame in the GIF sequence"
                        } else if fits {
                            "Insert from the verified offline pack"
                        } else {
                            "Media exceeds the existing 20 MiB import limit"
                        })
                        .clicked()
                    };
                    let select = |ui: &mut egui::Ui, width: f32| {
                        ui.add_enabled(
                            enabled,
                            egui::Button::new(RichText::new("Select")
                                .font(theme::font_semibold(13.)).color(p.text))
                                .fill(p.card)
                                .stroke(egui::Stroke::new(1., p.border))
                                .corner_radius(8)
                                .min_size(Vec2::new(width, 36.)),
                        )
                        .on_hover_text("Select this image as frame 1 of a custom GIF")
                        .clicked()
                    };
                    let w = ui.available_width().max(1.);
                    if can_select && w >= 136. {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.;
                            let select_w = (w * 0.40).max(55.);
                            *chosen |= add(ui, w - select_w - 6.);
                            *select_requested |= select(ui, select_w);
                        });
                    } else {
                        *chosen |= add(ui, w);
                        if can_select {
                            *select_requested |= select(ui, w);
                        }
                    }
                };
                if self.list_view {
                    ui.horizontal_top(|ui| {
                        let thumb_w = 86_f32.min(ui.available_width() * 0.32);
                        draw_art(self, ui, thumb_w, if frame_mode {60.} else {84.}, &mut chosen);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            text_and_add(ui, &mut chosen, &mut select_requested);
                        });
                    });
                } else {
                    let w = ui.available_width();
                    draw_art(self, ui, w, if frame_mode { (w*0.60).clamp(48.,85.) } else { (w * 0.87).clamp(104., 178.) }, &mut chosen);
                    ui.add_space(5.);
                    text_and_add(ui, &mut chosen, &mut select_requested);
                }
            });
        if select_requested && can_select && enabled {
            self.begin_frame_selection();
            self.selected_frames.push(path.into());
            return None;
        }
        if chosen && frame_mode {
            if let Some(index) = selected_index { self.selected_frames.remove(index); }
            else { self.selected_frames.push(path.into()); }
            return None;
        }
        chosen.then(|| Choice {
            id: id.into(),
            path: native_path.unwrap_or_else(|| path.into()),
            kind,
            animation: None,
        })
    }
    #[cfg(test)]
    pub(super) fn capture_filter(&mut self, name: &str) {
        self.filter = match name {
            "Characters" => Filter::Characters,
            "Locations" => Filter::Worlds,
            "Audio" => Filter::Audio,
            _ => Filter::All,
        };
        self.query.clear();
        self.group_filter = None;
        self.action_filter = SpriteAction::All;
    }

    fn clear_frame_selection(&mut self) {
        self.selecting_frames = false;
        self.selected_frames.clear();
        self.review_frames = false;
        self.frame_filters_open = false;
        self.frame_fps = 12;
        self.frame_name = "Custom sprite".into();
    }
    fn begin_frame_selection(&mut self) {
        self.clear_frame_selection();
        self.selecting_frames = true;
    }
    fn frame_builder(&mut self, ui: &mut egui::Ui, id: &str, version: &str, busy: bool) {
        let p = theme::palette();
        if !self.selecting_frames {
            if ui.add_enabled(!busy && self.task.is_none(),
                egui::Button::new(RichText::new("Select frames · Make GIF").font(theme::font_semibold(14.)).color(p.accent_text))
                    .fill(p.accent).stroke(egui::Stroke::NONE).corner_radius(9)
                    .min_size(Vec2::new(ui.available_width(), 42.)))
                .on_hover_text("Create a custom animation from still images").clicked() {
                self.begin_frame_selection();
            }
            return;
        }
        let count = self.selected_frames.len();
        let mut cancel = false;
        let mut move_frame = None;
        let mut remove_frame = None;
        egui::Frame::new().fill(p.panel).stroke(egui::Stroke::new(1., p.border))
            .corner_radius(12).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{count} {} selected", if count==1 {"frame"} else {"frames"}))
                    .font(theme::font_bold(15.)).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel = ui.add(egui::Button::new("Cancel").min_size(Vec2::new(58.,32.)).corner_radius(7)).clicked();
                    if ui.add_enabled(count>0,egui::Button::new("Clear").frame(false).min_size(Vec2::new(42.,32.))).clicked() {
                        self.selected_frames.clear();
                    }
                });
            });
            ui.label(RichText::new("Tap images in playback order.").size(11.).color(p.text_muted));
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Speed").font(theme::font_semibold(12.)).color(p.text));
                let mut speed = self.frame_fps.max(1) as f32 / 12.;
                ui.spacing_mut().slider_width = (ui.available_width()-65.).clamp(60.,180.);
                if ui.add(egui::Slider::new(&mut speed, 0.25..=5.0).step_by(0.25).suffix("×")).changed() {
                    self.frame_fps = (speed * 12.).round().clamp(1.,60.) as u32;
                }
            });
            ui.add_space(3.);
            if ui.add(egui::Button::new(RichText::new(if self.review_frames {"Hide frame order / name"} else {"Review frame order / name"}).color(p.accent).size(12.))
                .fill(p.accent_soft).corner_radius(7).min_size(Vec2::new(ui.available_width(),32.))).clicked() {
                self.review_frames = !self.review_frames;
            }
            if self.review_frames {
                ui.add_space(4.);
                ui.label(RichText::new("Animation name").size(11.).color(p.text_muted));
                ui.add_sized([ui.available_width(),30.],egui::TextEdit::singleline(&mut self.frame_name).hint_text("Animation name").char_limit(64));
                if !self.selected_frames.is_empty() {
                    let paths = self.selected_frames.clone();
                    egui::ScrollArea::horizontal().id_salt("pack-frame-order").max_height(108.).show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            for (i,path) in paths.iter().enumerate() {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(format!("FRAME {:02}", i+1)).font(theme::font_mono_semibold(10.)).color(p.text_muted));
                                    let (rect,_) = ui.allocate_exact_size(Vec2::new(80.,48.),egui::Sense::hover());
                                    self.art(ui,rect,id,version,path,Some(Preview::Image),Icon::Media);
                                    ui.horizontal(|ui| {
                                        if ui.add_enabled(i>0,egui::Button::new("‹").min_size(Vec2::splat(26.))).clicked(){move_frame=Some((i,i-1));}
                                        if ui.add_enabled(i+1<paths.len(),egui::Button::new("›").min_size(Vec2::splat(26.))).clicked(){move_frame=Some((i,i+1));}
                                        if ui.add(egui::Button::new("×").min_size(Vec2::splat(26.))).on_hover_text("Remove frame").clicked(){remove_frame=Some(i);}
                                    });
                                });
                            }
                        });
                    });
                }
            }
        });
        if let Some(index)=remove_frame { self.selected_frames.remove(index); }
        else if let Some((a,b))=move_frame { self.selected_frames.swap(a,b); }
        if cancel { self.clear_frame_selection(); }
    }

    fn create_footer(&mut self, ui: &mut egui::Ui, id: &str, busy: bool) -> Option<Choice> {
        let p = theme::palette();
        let count = self.selected_frames.len();
        let mut create = false;
        egui::Frame::new().fill(p.panel).stroke(egui::Stroke::new(1.,p.border))
            .corner_radius(10).inner_margin(8).show(ui,|ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{count} / {} frames", crate::sprite_animation::MAX_FRAMES))
                            .font(theme::font_semibold(12.)).color(p.text));
                        let detail = if count < 2 { "Choose 2 or more" .into() } else {
                            format!("{:.2}s · {:.2}×", count as f32 / self.frame_fps.max(1) as f32, self.frame_fps as f32 / 12.)
                        };
                        ui.label(RichText::new(detail).size(11.).color(p.text_muted));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui| {
                        create = ui.add_enabled(!busy && self.task.is_none() && count>=2,
                            egui::Button::new(RichText::new("Create GIF").font(theme::font_bold(14.)).color(p.accent_text))
                                .fill(p.accent).stroke(egui::Stroke::NONE).corner_radius(8)
                                .min_size(Vec2::new(116.,42.))).clicked();
                    });
                });
            });
        if create {
            let paths=self.selected_frames.clone();
            return Some(Choice{id:id.into(),path:paths[0].clone(),kind:ResourceKind::Visual,
                animation:Some(FrameSequence{paths,fps:self.frame_fps,name:self.frame_name.clone()})});
        }
        None
    }
    pub(super) fn render(&mut self, ui: &mut egui::Ui, in_3d: bool, busy: bool) -> Option<Choice> {
        let p = theme::palette();
        let ctx = ui.ctx().clone();
        self.begin_visible_pass(ui);
        if self.rows.is_none() && self.task.is_none() {
            self.refresh(&ctx);
        }
        if self.selected.is_none() {
            let mut rows = self.rows.clone().unwrap_or_default();
            if in_3d {
                rows.retain(|row| !only_2d(row));
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Installed packs")
                        .font(theme::font_bold(22.))
                        .color(p.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !busy && self.task.is_none(),
                            egui::Button::new("Refresh")
                                .min_size(Vec2::new(68., 35.))
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        self.refresh(&ctx);
                    }
                });
            });
            ui.label(
                RichText::new(format!(
                    "{} complete {} · available without internet",
                    rows.len(),
                    if rows.len() == 1 { "pack" } else { "packs" }
                ))
                .size(12.)
                .color(p.text_muted),
            );
            ui.add_space(11.);
            self.status_line(ui, busy);
            if self.rows.as_ref().is_some_and(|v| v.is_empty()) && self.task.is_none() {
                egui::Frame::new().fill(p.panel).stroke(egui::Stroke::new(1.,p.border)).corner_radius(14).inner_margin(16).show(ui,|ui|{
                    ui.label(RichText::new("Your resource library is empty").font(theme::font_bold(16.)).color(p.text));
                    ui.label(RichText::new("Download a complete pack from Home → Templates. It appears here automatically when ready.").size(13.).color(p.text_muted));
                });
            }
            let width = ui.available_width();
            let cols = if width < 620. {
                1
            } else {
                ((width / 330.).floor() as usize).clamp(2, 3)
            };
            let gap = 14.;
            let cell = if cols == 1 {
                width.min(520.)
            } else {
                ((width - gap * (cols - 1) as f32) / cols as f32).min(470.)
            };
            egui::ScrollArea::vertical()
                .id_salt("offline-installed-packs")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for row in rows.chunks(cols) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for pack in row {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(cell, 1.),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| self.pack_card(ui, pack, cell, busy),
                                );
                            }
                        });
                        ui.add_space(gap);
                    }
                });
            return None;
        }
        let (id, name, version) = self.selected.clone().unwrap();
        let is_2d = self.rows.as_ref().is_some_and(|rows| rows.iter().any(|row| row["id"] == id && only_2d(row)));
        if in_3d && is_2d {
            self.selected = None;
            return None;
        }
        let mut back = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && self.task.is_none(),
                    egui::Button::new("‹ All packs")
                        .corner_radius(8)
                        .min_size(Vec2::new(96., 34.)),
                )
                .clicked()
            {
                back = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Self::offline_badge(ui, "Offline ready")
            });
        });
        if back {
            self.selected = None;
            self.clear_frame_selection();
            self.files.clear();
            self.query.clear();
            self.group_filter = None;
            self.action_filter = SpriteAction::All;
            self.error.clear();
            return None;
        }
        if self.selecting_frames && !in_3d {
            ui.label(RichText::new(format!("{} · PNG to GIF",name)).font(theme::font_semibold(13.)).color(p.text));
        } else {
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(58., 40.), egui::Sense::hover());
            self.art(
                ui,
                r,
                &id,
                &version,
                "@cover",
                Some(Preview::Cover),
                Icon::Template,
            );
            ui.vertical(|ui| {
                ui.add(egui::Label::new(
                    RichText::new(&name)
                        .font(theme::font_bold(18.))
                        .color(p.text),
                ).truncate()).on_hover_text(&name);
                ui.label(
                    RichText::new(format!("Resource pack  ·  v{version}"))
                        .size(11.)
                        .color(p.text_muted),
                );
            });
        });
        }
        ui.add_space(5.);
        if !in_3d { self.frame_builder(ui,&id,&version,busy); }
        // Review is a dedicated sequence panel. Do not render the unrelated
        // search/filter/grid below it: on short phones those controls forced
        // the fixed Create GIF button below the screen.
        if self.selecting_frames && self.review_frames && !in_3d {
            self.status_line(ui,busy);
            ui.add_space((ui.available_height()-68.).max(0.));
            return self.create_footer(ui,&id,busy);
        }

        ui.add_space(5.);
        egui::Frame::new()
            .fill(p.input_bg)
            .stroke(egui::Stroke::new(1., p.border))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(11, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
                    let painter = ui.painter_at(r);
                    painter.circle_stroke(
                        r.center() - egui::vec2(2., 2.),
                        5.5,
                        egui::Stroke::new(1.5, p.text_muted),
                    );
                    painter.line_segment(
                        [
                            r.center() + egui::vec2(2., 2.),
                            r.center() + egui::vec2(7., 7.),
                        ],
                        egui::Stroke::new(1.5, p.text_muted),
                    );
                    let reserve = if self.query.is_empty() { 0. } else { 31. };
                    ui.add_sized(
                        [(ui.available_width() - reserve).max(20.), 25.],
                        egui::TextEdit::singleline(&mut self.query)
                            .frame(egui::Frame::NONE)
                            .hint_text("Search resources…"),
                    );
                    if !self.query.is_empty()
                        && ui
                            .add(
                                egui::Button::new("×")
                                    .frame(false)
                                    .min_size(Vec2::splat(25.)),
                            )
                            .on_hover_text("Clear search")
                            .clicked()
                    {
                        self.query.clear();
                    }
                });
            });
        ui.add_space(7.);
        // Dedicated 2D packs have a compact wrapping filter row: Audio and
        // all primary options remain visible to touch users without swiping.
        let selecting_frames = self.selecting_frames && !in_3d;
        if selecting_frames {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(if self.frame_filters_open {"Hide filters"} else {"Filters"}).min_size(Vec2::new(72.,32.)).corner_radius(7)).clicked() {
                    self.frame_filters_open = !self.frame_filters_open;
                }
                ui.label(RichText::new(self.filter.label()).size(12.).color(p.text_muted));
            });
        }
        let show_filters = !selecting_frames || self.frame_filters_open;
        let mut category = |ui: &mut egui::Ui, filter: Filter| {
            let active = self.filter == filter;
            if ui.add(
                egui::Button::new(
                    RichText::new(filter.label())
                        .font(theme::font_medium(12.))
                        .color(if active { p.accent } else { p.text_muted }),
                )
                .fill(if active { p.accent_soft } else { p.panel })
                .stroke(egui::Stroke::new(1., if active {p.accent_dark} else {p.border}))
                .corner_radius(8)
                .min_size(Vec2::new(44., 32.)),
            ).clicked() && self.filter != filter {
                self.filter = filter;
                self.group_filter = None;
                self.action_filter = SpriteAction::All;
            }
        };
        if show_filters && is_2d {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6., 6.);
                for filter in [Filter::All, Filter::Characters, Filter::Worlds, Filter::Audio, Filter::Props, Filter::Images] {
                    if !selecting_frames || filter != Filter::Audio { category(ui,filter); }
                }
            });
        } else if show_filters {
            egui::ScrollArea::horizontal()
                .id_salt("offline-pack-categories")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.;
                        for filter in [Filter::All, Filter::Characters, Filter::Worlds, Filter::Props, Filter::Images, Filter::Audio, Filter::Sources] {
                            if !in_3d || filter != Filter::Audio {
                                category(ui,filter);
                            }
                        }
                    });
                });
        }
        let world_groups=self.files.iter().filter(|r|r["canStageWorld"]==true)
            .filter_map(|r|resource_group(r["path"].as_str()?)).collect::<HashSet<_>>();
        let mut assets: Vec<(Value, String, ResourceKind)> = self
            .files
            .iter()
            .filter_map(|row| {
                let path = row["path"].as_str()?;
                let kind = ResourceKind::from_path(path)?;
                if row["downloaded"] != true
                    || (self.selecting_frames && !in_3d && !still_frame_path(path))
                    || (in_3d && matches!(kind, ResourceKind::Audio | ResourceKind::Rig | ResourceKind::World))
                    || (kind==ResourceKind::World && row["canStageWorld"]!=true)
                    || (!in_3d && is_2d && kind!=ResourceKind::World && (
                        path.contains("/layers/") || path.contains("/sources/")
                        || (self.filter!=Filter::Images && resource_group(path).is_some_and(|group|world_groups.contains(group)))
                    ))
                    || (path.ends_with(".blend") && self.filter != Filter::Sources)
                    || !(if is_2d { self.filter.includes_2d(path, kind) } else { self.filter.includes(path, kind) })
                {
                    return None;
                }
                Some((row.clone(), path.to_owned(), kind))
            })
            .collect();
        if is_2d && self.filter.has_groups() {
            let mut grouped = BTreeMap::<String, usize>::new();
            for (_, path, _) in &assets {
                if let Some(key) = resource_group(path) {
                    *grouped.entry(key.to_owned()).or_default() += 1;
                }
            }
            if self.group_filter.as_ref().is_some_and(|key| !grouped.contains_key(key)) {
                self.group_filter = None;
            }
            if show_filters && !grouped.is_empty() {
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Folder").font(theme::font_medium(12.)).color(p.text_muted));
                    let choice = self.group_filter.as_deref().map(group_label).unwrap_or_else(|| format!("All folders ({})",grouped.len()));
                    egui::ComboBox::from_id_salt("offline-2d-pack-folders")
                        .selected_text(choice)
                        .width(ui.available_width().min(420.).max(80.))
                        .height(260.)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.group_filter,None,"All folders");
                            for (key,count) in &grouped {
                                ui.selectable_value(&mut self.group_filter,Some(key.clone()),format!("{}  ·  {count}",group_label(key)));
                            }
                        });
                });
            }
        } else {
            self.group_filter = None;
            self.action_filter = SpriteAction::All;
        }
        // Keep the character folder picker intact and add a separate compact
        // semantic action picker only on the 2D Characters shelf.
        let show_actions = is_2d && self.filter == Filter::Characters;
        if show_actions && show_filters {
            let in_folder = |path: &str| self.group_filter.as_deref()
                .is_none_or(|group| resource_group(path) == Some(group));
            let counts = SpriteAction::OPTIONS.into_iter().map(|action| {
                let count = assets.iter().filter(|(meta, path, kind)| {
                    in_folder(path) && is_sprite_resource(path, *kind) && action.includes(sprite_action(meta, path))
                }).count();
                (action, count)
            }).collect::<Vec<_>>();
            ui.add_space(5.);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Action").font(theme::font_medium(12.)).color(p.text_muted));
                egui::ComboBox::from_id_salt("offline-2d-sprite-actions")
                    .selected_text(self.action_filter.label())
                    .width(ui.available_width().min(420.).max(80.))
                    .height(260.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.action_filter, SpriteAction::All, "All actions");
                        for (action, count) in counts {
                            if count > 0 || action == self.action_filter {
                                ui.selectable_value(&mut self.action_filter, action,
                                    format!("{}  ·  {count}", action.label()));
                            }
                        }
                    });
            });
        }
        let query = self.query.trim().to_lowercase();
        assets.retain(|(meta,path,kind)| {
            let sprite = is_2d && is_sprite_resource(path, *kind);
            self.group_filter.as_deref().is_none_or(|group| resource_group(path) == Some(group))
                && (!show_actions || self.action_filter == SpriteAction::All
                    || (sprite && self.action_filter.includes(sprite_action(meta, path))))
                && (if sprite {
                    sprite_matches_query(meta, path, &query)
                } else {
                    matches_resource_query(path,&query,is_2d) || meta["worldName"].as_str().is_some_and(|name|name.to_lowercase().contains(&query))
                })
        });
        assets.sort_by_key(|(_, path, kind)| {
            (
                if in_3d {
                    if *kind == ResourceKind::Model {
                        0
                    } else {
                        1
                    }
                } else {
                    match kind {
                        ResourceKind::Visual => 0,
                        ResourceKind::Audio => 1,
                        ResourceKind::Model => 2,
                        ResourceKind::Rig => 0,
                        ResourceKind::World => 0,
                    }
                },
                path.ends_with(".blend"),
                path.clone(),
            )
        });
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    assets.len(),
                    if self.filter == Filter::Sources {
                        "source files"
                    } else {
                        "assets"
                    }
                ))
                .font(theme::font_semibold(13.))
                .color(p.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (list, label) in [(true, "List"), (false, "Grid")] {
                    let active = self.list_view == list;
                    if ui
                        .add(
                            egui::Button::new(RichText::new(label).size(12.).color(if active {
                                p.accent
                            } else {
                                p.text_muted
                            }))
                            .fill(if active { p.accent_soft } else { p.panel })
                            .corner_radius(7)
                            .min_size(Vec2::new(44., 29.)),
                        )
                        .clicked()
                    {
                        self.list_view = list;
                    }
                }
            });
        });
        ui.add_space(3.);
        self.status_line(ui, busy);
        if assets.is_empty() && self.task.is_none() {
            ui.label(
                RichText::new("No matching resources. Try a different category or search.")
                    .size(12.)
                    .color(p.text_muted),
            );
            return if selecting_frames { self.create_footer(ui,&id,busy) } else { None };
        }
        let width = ui.available_width();
        let cols = if self.list_view {
            if width >= 900. {
                2
            } else {
                1
            }
        } else if width < 620. {
            if width >= 275. {
                2
            } else {
                1
            }
        } else {
            ((width / 205.).floor() as usize).clamp(2, 6)
        };
        let gap = 10.;
        let cell = ((width - gap * (cols - 1) as f32) / cols as f32).max(1.);
        let mut result = None;
        let asset_height = if selecting_frames { (ui.available_height()-68.).max(40.) } else { ui.available_height().max(40.) };
        egui::ScrollArea::vertical()
            .max_height(asset_height)
            .id_salt(("offline-pack-assets", if is_2d {self.filter.label()} else {""},self.group_filter.as_deref().unwrap_or("")))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for row in assets.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (meta, path, kind) in row {
                            ui.allocate_ui_with_layout(
                                Vec2::new(cell, 1.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    if let Some(choice) = self.asset_card(
                                        ui, &id, &version, meta, path, *kind, cell, in_3d, busy,
                                    ) {
                                        result = Some(choice);
                                    }
                                },
                            );
                        }
                    });
                    ui.add_space(gap);
                }
            });
        if selecting_frames {
            ui.add_space(4.);
            if let Some(choice)=self.create_footer(ui,&id,busy) { return Some(choice); }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_image() -> egui::ColorImage {
        egui::ColorImage::from_rgba_unmultiplied(
            [2, 2],
            &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255],
        )
    }

    #[test]
    fn cached_thumbnails_remain_pinned_when_clipped_cards_are_laid_out() {
        let ctx = egui::Context::default();
        let mut packs = Packs::default();
        let cover = thumb_key("qa", "1", "@cover");
        let walk = thumb_key("qa", "1", "00-walk.gif");
        let run = thumb_key("qa", "1", "01-run.gif");
        packs.store_preview(&ctx, cover.clone(), test_image());
        packs.store_preview(&ctx, walk.clone(), test_image());
        for i in 0..MAX_THUMBS - 2 {
            packs.store_preview(&ctx, thumb_key("qa", "1", &format!("offscreen-{i}")), test_image());
        }
        assert_eq!(packs.thumbs.len(), MAX_THUMBS);
        let cover_id = packs.thumbs[&cover].id();
        let walk_id = packs.thumbs[&walk].id();

        // The missing second visible GIF is already decoding when the full
        // native shelf is laid out (many clipped rows below the viewport).
        let (tx, rx) = mpsc::sync_channel(1);
        packs.thumb = Some(ThumbTask { key: run.clone(), rx });
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(360., 780.));
        let render = |packs: &mut Packs| {
            let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                packs.begin_visible_pass(ui);
                let rect = |x, y| egui::Rect::from_min_size(egui::pos2(x, y), Vec2::new(80., 80.));
                packs.art(ui, rect(12., 16.), "qa", "1", "@cover", Some(Preview::Cover), Icon::Template);
                packs.art(ui, rect(12., 170.), "qa", "1", "00-walk.gif", Some(Preview::Image), Icon::Media);
                packs.art(ui, rect(110., 170.), "qa", "1", "01-run.gif", Some(Preview::Image), Icon::Media);
                for i in 0..76 {
                    packs.art(ui, rect(12., 900. + i as f32 * 100.), "qa", "1",
                        &format!("offscreen-{i}"), Some(Preview::Image), Icon::Media);
                }
            });
            out.drop_without_applying_deltas();
        };
        render(&mut packs);
        assert_eq!(packs.visible_thumbs, HashSet::from([cover.clone(), walk.clone(), run.clone()]));
        assert_eq!(packs.lru.back(), Some(&walk));
        tx.send(Ok(test_image())).unwrap();
        render(&mut packs);
        let run_id = packs.thumbs[&run].id();
        for _ in 0..90 {
            render(&mut packs);
            assert_eq!(packs.thumbs[&cover].id(), cover_id);
            assert_eq!(packs.thumbs[&walk].id(), walk_id);
            assert_eq!(packs.thumbs[&run].id(), run_id);
            assert_eq!(packs.thumbs.len(), MAX_THUMBS);
            assert!(packs.thumb.is_none(), "A stationary viewport must not keep regenerating thumbnails");
        }
    }

    #[test]
    fn fully_visible_cache_does_not_evict_live_images_for_late_offscreen_result() {
        let ctx = egui::Context::default();
        let mut packs = Packs::default();
        for i in 0..MAX_THUMBS {
            let key = format!("visible/{i}");
            packs.store_preview(&ctx, key.clone(), test_image());
            packs.visible_thumbs.insert(key);
        }
        let before = packs.thumbs.iter().map(|(key, tex)| (key.clone(), tex.id())).collect::<HashMap<_, _>>();
        packs.store_preview(&ctx, "late/offscreen".into(), test_image());
        let after = packs.thumbs.iter().map(|(key, tex)| (key.clone(), tex.id())).collect::<HashMap<_, _>>();
        assert_eq!(before, after);
        assert_eq!(packs.thumbs.len(), MAX_THUMBS);
    }

    #[test]
    fn private_pack_mobile_preview_stays_visible_across_many_frames() {
        crate::server::with_temporary_library(|| {
            let supplied = std::env::var_os("EXOMOTION_SONIC_PACK_FIXTURE").map(std::path::PathBuf::from);
            let row = if let Some(path) = supplied.as_ref() {
                crate::server::template_import_local_path(path).unwrap()
            } else {
                crate::server::seed_private_capture_pack().unwrap()
            };
            let id = row["id"].as_str().unwrap().to_owned();
            let name = row["name"].as_str().unwrap().to_owned();
            let version = row["installedVersion"].as_str().unwrap().to_owned();
            let assets = crate::server::template_action("template_asset_list", &json!({"id":id})).unwrap();
            if supplied.is_none() {
                let authored = assets["assets"].as_array().unwrap().iter()
                    .find(|item| item["path"] == "characters/qa/robot-run.gif").unwrap();
                assert_eq!(authored["action"], "run");
                assert_eq!(authored["displayName"], "Robot Run");
            }
            let (group, walk, run) = if supplied.is_some() {
                ("characters/sonic", "characters/sonic/animations/00-walk.gif", "characters/sonic/animations/01-run.gif")
            } else {
                ("characters/qa", "characters/qa/robot-walk.gif", "characters/qa/robot-run.gif")
            };
            let keys = [thumb_key(&id, &version, "@cover"), thumb_key(&id, &version, walk), thumb_key(&id, &version, run)];
            let mut packs = Packs {
                rows: Some(vec![row]),
                selected: Some((id.clone(), name, version)),
                files: assets["assets"].as_array().unwrap().clone(),
                filter: Filter::Characters,
                group_filter: Some(group.into()),
                ..Default::default()
            };
            let ctx = egui::Context::default();
            ctx.set_os(egui::os::OperatingSystem::Android);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(360., 780.));
            let mut time = 0.;
            let mut render = |packs: &mut Packs, events: Vec<egui::Event>| {
                time += 0.12;
                let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() }, |ui| {
                    packs.render(ui, false, false);
                });
                let labels = out.shapes.iter().filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                        rect.intersects(shape.clip_rect).then(||(text.galley.text().to_owned(), rect.intersect(shape.clip_rect).center()))
                    }
                    _ => None,
                }).collect::<Vec<_>>();
                out.drop_without_applying_deltas();
                labels
            };
            for _ in 0..240 {
                render(&mut packs, vec![]);
                if keys.iter().all(|k| packs.thumbs.contains_key(k)) { break; }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(keys.iter().all(|k| packs.thumbs.contains_key(k)), "Cover and both actual GIF preview textures must be loaded");
            let ids = keys.iter().map(|k| packs.thumbs[k].id()).collect::<Vec<_>>();
            for _ in 0..90 {
                render(&mut packs, vec![]);
                assert!(keys.iter().zip(&ids).all(|(k, tex)| packs.thumbs.get(k).is_some_and(|v| v.id() == *tex)),
                    "Visible cover or GIF preview disappeared during the stationary native shelf");
                assert!(packs.thumbs.len() <= MAX_THUMBS);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            println!("Mobile resource preview: cover and both real GIF textures remained stable for 90 frames");
            let mut tap = |packs: &mut Packs, label: &str| {
                let pos = render(packs, vec![]).into_iter().find(|(name, _)| name == label)
                    .unwrap_or_else(|| panic!("Missing sprite action menu item: {label}")).1;
                for pressed in [true, false] {
                    render(packs, vec![egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary,
                            pressed, modifiers: egui::Modifiers::NONE }]);
                }
                render(packs, vec![]);
            };
            // Exercise the real action filter on both the generated fixture
            // and a supplied large owner-side pack. Count actual Run resources
            // in the chosen character folder, rather than guessing pose count.
            let run_count = packs.files.iter().filter(|meta| {
                meta["path"].as_str().is_some_and(|path| {
                    resource_group(path) == Some(group)
                        && ResourceKind::from_path(path).is_some_and(|kind| is_sprite_resource(path, kind))
                        && sprite_action(meta, path) == SpriteAction::Run
                })
            }).count();
            assert!(run_count > 0);
            tap(&mut packs, "All actions");
            tap(&mut packs, &format!("Run  ·  {run_count}"));
            assert_eq!(packs.action_filter, SpriteAction::Run);
            let labels = render(&mut packs, vec![]);
            assert!(labels.iter().any(|(name, _)| name == &format!("{run_count} assets")));
            if supplied.is_none() {
                assert!(labels.iter().any(|(name, _)| name == "Robot Run"));
                assert!(!labels.iter().any(|(name, _)| name == "Robot Walk"));
            }
            // In the expanded real pack, exact source filenames stay
            // unchanged even when their earlier descriptions were wrong.
            let old_push = packs.files.iter().find(|v| v["path"] == "characters/sonic/animations/04-spin-dash.gif");
            let true_dash = packs.files.iter().find(|v| v["path"] == "characters/sonic/animations/09-animation-09.gif");
            if old_push.is_some_and(|v| v["displayName"].is_string()) {
                let push = old_push.unwrap();
                let dash = true_dash.unwrap();
                assert_eq!(push["displayName"], "Push");
                assert_eq!(push["action"], "other");
                assert_eq!(dash["action"], "dash");
                assert!(sprite_matches_query(dash, dash["path"].as_str().unwrap(), "spin dash"));
                assert!(!sprite_matches_query(push, push["path"].as_str().unwrap(), "spin dash"));
                let dash_name = dash["displayName"].as_str().unwrap().to_owned();
                packs.action_filter = SpriteAction::All;
                packs.query = "spin dash".into();
                let labels = render(&mut packs, vec![]);
                assert!(labels.iter().any(|(name, _)| name == &dash_name));
                assert!(!labels.iter().any(|(name, _)| name == "Push"));
            }
        });
    }

    #[test]
    fn sprite_action_filter_and_search_honor_verified_labels_over_legacy_filenames() {
        let legacy = "characters/sonic/animations/04-spin-dash.gif";
        let generic = "characters/sonic/animations/09-animation-09.gif";
        let push = json!({"action":"other","displayName":"Push"});
        let dash = json!({"action":"dash","displayName":"Spin Dash"});
        assert_eq!(sprite_action(&Value::Null, legacy), SpriteAction::Dash);
        assert_eq!(sprite_action(&Value::Null, generic), SpriteAction::Other);
        assert_eq!(sprite_action(&push, legacy), SpriteAction::Other);
        assert_eq!(sprite_action(&dash, generic), SpriteAction::Dash);
        assert_eq!(sprite_title(&push, legacy), "Push");
        assert!(sprite_matches_query(&dash, generic, "sonic spin dash"));
        assert!(sprite_matches_query(&push, legacy, "sonic push"));
        assert!(!sprite_matches_query(&push, legacy, "spin dash"));
        assert!(sprite_matches_query(&Value::Null, "characters/sonic/animations/01-run.gif", "running"));
        assert!(SpriteAction::Combat.includes(SpriteAction::Roll));
        assert!(SpriteAction::Combat.includes(SpriteAction::Hurt));
        assert!(!SpriteAction::Combat.includes(SpriteAction::Run));
    }

    #[test]
    fn private_2d_folder_labels_filters_and_sizes_preserve_exact_identity() {
        let sonic = "characters/sonic/animations/00-walk.gif";
        let knuckles = "characters/knuckles/animations/00-walk.gif";
        let stage = "worlds/emerald-hill-z00a1/background-overview.webp";
        let duplicate = "worlds/emerald-hill-internal-slot-01-z01a2/foreground-overview.webp";
        let special = "special-stages/special-07/reference.webp";
        let sound = "audio/original-sfx/impact.m4a";
        assert_eq!(resource_group(sonic), Some("characters/sonic"));
        assert_ne!(resource_group(sonic), resource_group(knuckles));
        assert_eq!(group_label(resource_group(sonic).unwrap()), "Sonic");
        assert_eq!(group_label(resource_group(knuckles).unwrap()), "Knuckles");
        assert_eq!(group_label(resource_group(stage).unwrap()), "Emerald Hill · Z00A1");
        assert_eq!(group_label(resource_group(duplicate).unwrap()), "Emerald Hill Internal Slot 01 · Z01A2");
        assert_eq!(group_label(resource_group(special).unwrap()), "Special Stage 07");
        assert_eq!(group_label(resource_group(sound).unwrap()), "Original SFX");
        assert_eq!(resource_group("props/ring.webp"),Some("props"));
        assert_eq!(resource_group("docs/guide.md"),None);
        assert!(Filter::Worlds.includes_2d(special,ResourceKind::Visual));
        assert_eq!(ResourceKind::from_path("worlds/qa/world.exoworld"),Some(ResourceKind::World));
        assert!(Filter::Worlds.includes_2d("worlds/qa/world.exoworld",ResourceKind::World));
        assert!(!Filter::Images.includes_2d("worlds/qa/world.exoworld",ResourceKind::World));
        assert!(!Filter::Worlds.includes(special,ResourceKind::Visual));
        assert!(matches_resource_query(sonic,"sonic walk",true));
        assert!(matches_resource_query("characters/sonic/animations/04-spin-dash.gif","spin-dash",true));
        assert!(!matches_resource_query(knuckles,"sonic walk",true));
        assert!(matches_resource_query(stage,"emerald hill background",true));
        assert!(matches_resource_query(special,"special stage 07",true));
        assert!(matches_resource_query(sound,"original sfx",true));
        assert_eq!(resource_size(850),"850 B");
        assert_eq!(resource_size(2_048),"2.0 KB");
        assert_eq!(resource_size(48_215),"48.2 KB");
        assert_eq!(resource_size(1_250_000),"1.25 MB");
    }

    #[test]
    fn only_installed_indexed_packs_are_shown_and_filters_are_typed() {
        let rows = installed(&json!({"templates":[
          {"id":"a","status":"installed","installedHasAssets":true,"packReady":true},
          {"id":"b","status":"update_available","installedHasAssets":true,"packReady":true},
          {"id":"c","status":"available","installedHasAssets":true,"packReady":false},
          {"id":"d","status":"installed","installedHasAssets":false,"packReady":false},
          {"id":"e","status":"installed","installedHasAssets":true,"packReady":false}
        ]}));
        assert_eq!(rows.len(), 2);
        assert!(Filter::Characters.includes("characters/a.glb", ResourceKind::Model));
        assert!(!Filter::Characters.includes("characters/previews/a.jpg", ResourceKind::Visual));
        assert!(Filter::Images.includes("worlds/textures/a.webp", ResourceKind::Visual));
        assert!(!Filter::Worlds.includes("worlds/a.jpg", ResourceKind::Visual));
        assert!(ResourceKind::from_path("scripts/no.py").is_none());
        assert_eq!(ResourceKind::from_path("characters/sonic.exojoint"),Some(ResourceKind::Rig));
        assert!(Filter::Characters.includes_2d("characters/run.gif",ResourceKind::Visual));
        assert!(Filter::Characters.includes_2d("characters/sonic.exojoint",ResourceKind::Rig));
        assert!(Filter::Worlds.includes_2d("worlds/greenhill/background.png",ResourceKind::Visual));
        assert!(Filter::Audio.includes_2d("audio/sfx/ring.m4a",ResourceKind::Audio));
        assert!(only_2d(&json!({"tags":["2d","skills","animation"]})));
        assert!(!only_2d(&json!({"tags":["2d","3d"]})));
        assert_eq!(
            glb_counterpart("props/desk/desk.blend").as_deref(),
            Some("props/desk/desk.glb")
        );
        assert!(Filter::Sources.includes("props/desk/desk.blend", ResourceKind::Model));
        assert!(!Filter::Sources.includes("props/desk/desk.glb", ResourceKind::Model));
    }
}
