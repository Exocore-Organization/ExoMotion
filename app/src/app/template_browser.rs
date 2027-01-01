//! On-demand community template browser. All network/ZIP work stays off the UI thread.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use egui::{pos2, vec2, Rect, Sense, Stroke, Ui};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};

type Reply = Result<Value, String>;
struct Task {
    op: &'static str,
    id: Option<String>,
    previous_serial: Option<u64>,
    rx: Receiver<Reply>,
}
struct ThumbnailTask {
    id: String,
    version: String,
    rx: Receiver<Result<egui::ColorImage, String>>,
}
/// Real staged bytes reported by the whole-pack transaction. On compact
/// screens the two lines keep the phase and byte counter readable.
fn download_progress(ui: &mut Ui, status: &Value) {
    let p = theme::palette();
    let phase = status["phase"].as_str().unwrap_or("preparing");
    let n = status["downloadedBytes"].as_u64().unwrap_or(0);
    let total = status["totalBytes"].as_u64();
    let pct = status["percent"].as_u64();
    let title = match phase {
        "verifying" => "Verifying pack…",
        "installing" => "Installing verified pack…",
        "complete" => "Pack ready offline",
        "failed" => "Download or installation failed",
        "downloading" => "Downloading full pack…",
        _ => "Preparing download…",
    };
    ui.label(RichText::new(title).size(13.).color(p.text));
    if let (Some(total), Some(percent)) = (total.filter(|n| *n > 0), pct) {
        ui.label(
            RichText::new(format!(
                "{percent}%  ·  {:.2} / {:.2} MB downloaded",
                n as f64 / 1_000_000.,
                total as f64 / 1_000_000.
            ))
            .size(12.)
            .color(p.text_muted),
        );
        ui.add(
            egui::ProgressBar::new(percent as f32 / 100.)
                .desired_width(ui.available_width().max(1.))
                .fill(p.accent_dark),
        );
    } else {
        ui.horizontal_wrapped(|ui| {
            if !matches!(phase, "complete" | "failed") {
                ui.spinner();
            }
            let label = if total == Some(0) {
                "No new download needed; using verified files.".to_owned()
            } else if n > 0 {
                format!(
                    "{:.2} MB downloaded · calculating total",
                    n as f64 / 1_000_000.
                )
            } else {
                "Waiting for verified pack size…".to_owned()
            };
            ui.label(RichText::new(label).size(12.).color(p.text_muted));
        });
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum CatalogFilter {
    #[default]
    All,
    Skills,
    Resources,
}
impl CatalogFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Skills => "Skills only",
            Self::Resources => "Skills + resources",
        }
    }
    fn includes(self, row: &Value) -> bool {
        self == Self::All || (self == Self::Skills) == is_skill(row)
    }
}
fn is_skill(row: &Value) -> bool {
    row["kind"] == "skills"
}
fn tag_label(tag: &str) -> Option<&'static str> {
    match tag {
        "animation" => Some("Animation"),
        "skills" => Some("Skills"),
        "2d" => Some("2D"),
        "3d" => Some("3D"),
        _ => None,
    }
}
fn tags(row: &Value) -> Vec<&'static str> {
    let v = row["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| tag_label(v.as_str()?))
        .collect::<Vec<_>>();
    if v.is_empty() {
        if is_skill(row) {
            vec!["Skills"]
        } else {
            vec!["Animation", "Skills"]
        }
    } else {
        v
    }
}
fn matches_query(row: &Value, query: &str) -> bool {
    query.split_whitespace().all(|word| {
        ["name", "description", "author", "templateId", "source"]
            .iter()
            .any(|k| {
                row[*k]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(word)
            })
            || tags(row).iter().any(|t| t.to_lowercase().contains(word))
            || (is_skill(row) && ("skills only mcp guide".contains(word)))
    })
}
fn draw_badges(ui: &mut Ui, row: &Value) {
    let p = theme::palette();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5., 4.);
        for tag in tags(row) {
            let tint = if tag == "Skills" {
                p.accent_dark
            } else {
                p.text_muted
            };
            egui::Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1., p.border))
                .corner_radius(5)
                .inner_margin(egui::Margin::symmetric(7, 3))
                .show(ui, |ui| {
                    ui.label(RichText::new(tag).size(11.).color(tint));
                });
        }
    });
}
// Copy only complete installed guides, never publisher-supplied prompts,
// URLs or file paths. IDs are the source-qualified MCP IDs from template_list.
fn copy_ready(row: &Value) -> bool {
    matches!(
        row["status"].as_str(),
        Some("installed" | "update_available")
    ) && row["packReady"] == true
        && row["id"].as_str().is_some_and(|id| {
            id.len() <= 201
                && id.split('/').count() == 2
                && id.split('/').all(|part| {
                    !part.is_empty()
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                })
        })
}
fn ids_text<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    ids.into_iter().collect::<Vec<_>>().join("\n")
}
fn ai_prompt<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    let ids = ids
        .into_iter()
        .map(|id| format!("- {id}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("Can you read these ExoMotion skills using MCP?\n\n{ids}\n\nUse template_skill_read for each ID. Read and combine all the guides before editing my project. If I already have a project, continue it instead of creating a new one.")
}
fn copy_to_clipboard(ctx: &egui::Context, text: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = ctx;
        crate::android::copy_text(&text)
    }
    #[cfg(not(target_os = "android"))]
    {
        ctx.copy_text(text);
        Ok(())
    }
}
fn held_on_card(response: &egui::Response) -> bool {
    if response.long_touched() {
        return true;
    }
    // A stationary single touch becomes a selection, not a scroll or drag.
    if !response.is_pointer_button_down_on() {
        return false;
    }
    let elapsed = response.ctx.input(|i| {
        if !i.pointer.primary_down() || i.multi_touch().is_some() {
            return None;
        }
        let still = i
            .pointer
            .press_origin()
            .zip(i.pointer.interact_pos())
            .is_some_and(|(a, b)| response.rect.contains(a) && a.distance(b) < 6.);
        still
            .then(|| i.pointer.press_start_time().map(|t| i.time - t))
            .flatten()
    });
    if let Some(elapsed) = elapsed {
        if elapsed >= 0.45 {
            return true;
        }
        response
            .ctx
            .request_repaint_after(std::time::Duration::from_secs_f64(0.45 - elapsed));
    }
    false
}
#[derive(Default)]
pub(super) struct Browser {
    started: bool,
    last_refresh: Option<std::time::Instant>,
    refresh_after_cache: bool,
    rows: Vec<Value>,
    task: Option<Task>,
    thumb: Option<ThumbnailTask>,
    thumbnails: HashMap<String, (String, egui::TextureHandle)>,
    failed_images: HashSet<String>,
    expanded: Option<String>,
    confirm_delete: Option<(String, String)>,
    notice: String,
    filter: CatalogFilter,
    query: String,
    guide: Option<(String, String)>,
    selected_guides: BTreeSet<String>,
    held_guide: Option<String>,
}

impl Browser {
    fn toggle_guide(&mut self, id: &str) {
        if !self
            .rows
            .iter()
            .any(|row| row["id"] == id && copy_ready(row))
        {
            return;
        }
        if !self.selected_guides.remove(id) {
            self.selected_guides.insert(id.to_owned());
        }
    }
    fn copy_feedback(&mut self, ctx: &egui::Context, text: String, success: String) {
        if text.is_empty() {
            return;
        }
        self.notice = match copy_to_clipboard(ctx, text) {
            Ok(()) => success,
            Err(e) => format!("Clipboard unavailable: {e}"),
        };
    }
    fn card_selection(&mut self, response: &egui::Response, id: &str) {
        // Consume a hold once until the pointer is released, so the release
        // click cannot undo the selection. Ctrl/Shift/right click work on PC.
        if self.held_guide.as_deref() == Some(id) {
            return;
        }
        if held_on_card(response) {
            self.toggle_guide(id);
            self.held_guide = Some(id.to_owned());
        } else if response.secondary_clicked()
            || (response.clicked()
                && (!self.selected_guides.is_empty()
                    || response
                        .ctx
                        .input(|i| i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift)))
        {
            self.toggle_guide(id);
        }
    }
    fn start(&mut self, ctx: &egui::Context, op: &'static str, args: Value) {
        if self.task.is_some() {
            return;
        }
        if op == "template_refresh" {
            self.last_refresh = Some(std::time::Instant::now());
        }
        let id = args["id"].as_str().map(str::to_owned);
        let previous_serial = id
            .as_ref()
            .and_then(|id| crate::server::template_download_status(id)["serial"].as_u64());
        let (tx, rx) = mpsc::sync_channel(1);
        let repaint = ctx.clone();
        let result = std::thread::Builder::new()
            .name("exo-template".into())
            .spawn(move || {
                let _ = tx.send(crate::server::template_action(op, &args));
                repaint.request_repaint();
            });
        match result {
            Ok(_) => {
                self.task = Some(Task {
                    op,
                    id,
                    previous_serial,
                    rx,
                });
                ctx.request_repaint();
            }
            Err(error) => self.notice = format!("Could not start: {error}"),
        }
    }

    fn import_private(&mut self, ctx: &egui::Context, folder: bool) {
        if self.task.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let repaint = ctx.clone();
        let result = std::thread::Builder::new()
            .name("exo-template-import".into())
            .spawn(move || {
                let result = (|| -> Reply {
                    #[cfg(target_os = "android")]
                    {
                        let _ = folder;
                        let files = crate::android::pick("zip", false)?;
                        if let Some(file) = files.first() {
                            crate::server::template_import_local_path(&file.path)
                        } else {
                            Ok(json!({"cancelled":true}))
                        }
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let path = if folder {
                            rfd::FileDialog::new().pick_folder()
                        } else {
                            rfd::FileDialog::new()
                                .add_filter("Private template pack", &["zip"])
                                .pick_file()
                        };
                        if let Some(path) = path {
                            crate::server::template_import_local_path(&path)
                        } else {
                            Ok(json!({"cancelled":true}))
                        }
                    }
                })();
                let _ = tx.send(result);
                repaint.request_repaint();
            });
        match result {
            Ok(_) => self.task = Some(Task {
                op: "template_import_local",
                id: None,
                previous_serial: None,
                rx,
            }),
            Err(error) => self.notice = format!("Could not open private pack picker: {error}"),
        }
        ctx.request_repaint();
    }

    fn thumbnail_key(row: &Value) -> &str {
        row["thumbnailKey"]
            .as_str()
            .or_else(|| row["version"].as_str())
            .unwrap_or("")
    }
    fn rows_from(&mut self, result: &Value) {
        if let Some(rows) = result["templates"].as_array() {
            self.failed_images.retain(|id| {
                let old = self.rows.iter().find(|r| r["id"] == *id);
                let new = rows.iter().find(|r| r["id"] == *id);
                old.zip(new)
                    .is_some_and(|(a, b)| Self::thumbnail_key(a) == Self::thumbnail_key(b))
            });
            self.rows = rows.clone();
            self.selected_guides
                .retain(|id| rows.iter().any(|row| row["id"] == *id && copy_ready(row)));
            self.thumbnails.retain(|id, (key, _)| {
                rows.iter()
                    .any(|row| row["id"] == *id && Self::thumbnail_key(row) == key)
            });
        }
    }

    fn poll(&mut self, ctx: &egui::Context) -> Option<String> {
        if let Some(task) = self.task.take() {
            match task.rx.try_recv() {
                Ok(Ok(result)) => {
                    self.rows_from(&result);
                    let warnings = result["warnings"]
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(Value::as_str)
                                .take(3)
                                .collect::<Vec<_>>()
                                .join(" · ")
                        })
                        .unwrap_or_default();
                    if task.op != "template_list" || !warnings.is_empty() {
                        self.notice = if !warnings.is_empty() {
                            warnings
                        } else if task.op == "template_refresh" {
                            let count = self
                                .rows
                                .iter()
                                .filter(|r| r["status"] == "update_available")
                                .count();
                            if count == 0 {
                                "No pack updates available.".into()
                            } else {
                                format!(
                                    "{count} template {} available.",
                                    if count == 1 { "update" } else { "updates" }
                                )
                            }
                        } else if task.op == "template_import_local" && result["installedCount"].as_u64().is_some() {
                            format!("{} private packs verified and installed offline.", result["installedCount"].as_u64().unwrap_or(0))
                        } else {
                            match task.op {
                                "template_download" => {
                                    "Complete template pack verified and ready offline."
                                }
                                "template_import_local" if result["cancelled"] == true => "",
                                "template_import_local" => "Private template verified and installed offline.",
                                "template_delete" => {
                                    "Downloaded template removed. Your projects are unchanged."
                                }
                                _ => "",
                            }
                            .into()
                        };
                    }
                    if task.op == "template_list" && self.refresh_after_cache {
                        self.refresh_after_cache = false;
                        self.start(ctx, "template_refresh", json!({}));
                    }
                    if task.op == "template_skill_read" {
                        if let (Some(id), Some(text)) =
                            (task.id.clone(), result["markdown"].as_str())
                        {
                            self.expanded = Some(id.clone());
                            self.guide = Some((id, text.to_owned()));
                            self.notice =
                                "Guide ready. Use it as a reference for your chosen MCP task."
                                    .into();
                        }
                        self.start(ctx, "template_list", json!({}));
                    }
                    if task.op == "template_open" {
                        self.start(ctx, "template_list", json!({}));
                        return result["id"].as_str().map(str::to_owned);
                    }
                    if matches!(task.op, "template_download" | "template_delete" | "template_import_local") {
                        if let Some(id) = task.id.as_ref() {
                            self.thumbnails.remove(id);
                            self.failed_images.remove(id);
                            if self.guide.as_ref().is_some_and(|(g, _)| g == id) {
                                self.guide = None;
                            }
                            if self.thumb.as_ref().is_some_and(|t| &t.id == id) {
                                self.thumb = None;
                            }
                        }
                        self.start(ctx, "template_list", json!({}));
                    }
                }
                Ok(Err(error)) => {
                    self.notice = error;
                    if task.op == "template_list" && self.refresh_after_cache {
                        self.refresh_after_cache = false;
                        self.start(ctx, "template_refresh", json!({}));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => self.task = Some(task),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.notice = "Template task stopped. Please retry.".into()
                }
            }
        }
        if let Some(task) = self.thumb.take() {
            match task.rx.try_recv() {
                Ok(Ok(image)) => {
                    if !self
                        .rows
                        .iter()
                        .any(|row| row["id"] == task.id && Self::thumbnail_key(row) == task.version)
                    {
                        return None;
                    }
                    // Limit GPU memory even when a catalog contains hundreds of entries.
                    if self.thumbnails.len() >= 16 {
                        if let Some(key) = self.thumbnails.keys().next().cloned() {
                            self.thumbnails.remove(&key);
                        }
                    }
                    let texture =
                        ctx.load_texture("Community template", image, egui::TextureOptions::LINEAR);
                    self.thumbnails.insert(task.id, (task.version, texture));
                }
                Ok(Err(error)) => {
                    // Discard old-generation failures; otherwise a stale
                    // response can prevent downloading the newly advertised thumbnail.
                    if !error.contains("Another template operation")
                        && self.rows.iter().any(|row| {
                            row["id"] == task.id && Self::thumbnail_key(row) == task.version
                        })
                    {
                        self.failed_images.insert(task.id);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    if self
                        .rows
                        .iter()
                        .any(|row| row["id"] == task.id && Self::thumbnail_key(row) == task.version)
                    {
                        self.failed_images.insert(task.id);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => self.thumb = Some(task),
            }
        }
        None
    }

    fn request_thumb(&mut self, ctx: &egui::Context, id: &str, key: &str) {
        if self.thumb.is_some()
            || self.task.is_some()
            || self.failed_images.contains(id)
            || self.thumbnails.get(id).is_some_and(|(v, _)| v == key)
            || cfg!(test)
        {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let request = id.to_owned();
        let expected_key = key.to_owned();
        let repaint = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("exo-template-image".into())
            .spawn(move || {
                let decoded = (|| {
                    let data = crate::server::template_action(
                        "template_thumbnail",
                        &json!({"id":request}),
                    )?;
                    if data["thumbnailKey"]
                        .as_str()
                        .or_else(|| data["version"].as_str())
                        != Some(expected_key.as_str())
                    {
                        return Err("Thumbnail content changed; refresh catalog".into());
                    }
                    let url = data["data_url"].as_str().ok_or("No thumbnail")?;
                    let (_, encoded) = url.split_once(',').ok_or("Invalid thumbnail")?;
                    if encoded.len() > 3_000_000 {
                        return Err("Thumbnail too large".into());
                    }
                    let bytes = STANDARD.decode(encoded).map_err(|e| e.to_string())?;
                    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                        .with_guessed_format()
                        .map_err(|e| e.to_string())?;
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(2048);
                    limits.max_image_height = Some(2048);
                    limits.max_alloc = Some(32 * 1024 * 1024);
                    reader.limits(limits);
                    let picture = reader
                        .decode()
                        .map_err(|e| e.to_string())?
                        .thumbnail(480, 270)
                        .to_rgba8();
                    Ok(egui::ColorImage::from_rgba_unmultiplied(
                        [picture.width() as usize, picture.height() as usize],
                        picture.as_raw(),
                    ))
                })();
                let _ = tx.send(decoded);
                repaint.request_repaint();
            });
        if spawned.is_ok() {
            self.thumb = Some(ThumbnailTask {
                id: id.to_owned(),
                version: key.to_owned(),
                rx,
            });
        } else {
            self.failed_images.insert(id.to_owned());
        }
    }

    #[cfg(test)]
    pub(super) fn capture_installed(&mut self, ctx: &egui::Context) {
        self.rows_from(&crate::server::template_action("template_list", &json!({})).unwrap());
        self.started = true;
        for row in &self.rows {
            let id = row["id"].as_str().unwrap();
            if row["packReady"] != true || is_skill(row) {
                continue;
            }
            let thumb = crate::server::template_action("template_thumbnail", &json!({"id":id})).unwrap();
            let data = thumb["data_url"].as_str().unwrap().split_once(',').unwrap().1;
            let image = image::load_from_memory(&STANDARD.decode(data).unwrap()).unwrap().thumbnail(480, 270).to_rgba8();
            let tex = ctx.load_texture("Verified local pack cover", egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize,image.height() as usize],image.as_raw()),egui::TextureOptions::LINEAR);
            self.thumbnails.insert(id.to_owned(),(Self::thumbnail_key(row).to_owned(),tex));
        }
    }

    #[cfg(test)]
    pub(super) fn capture_manifest(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        let manifest: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        self.rows = manifest["templates"]
            .as_array()
            .unwrap()
            .iter()
            .cloned()
            .map(|mut row| {
                let template_id = row["id"].as_str().unwrap().to_owned();
                row["templateId"] = json!(template_id);
                row["id"] = json!(format!("ChoruOfficial/{template_id}"));
                row["source"] = json!("ChoruOfficial");
                row["status"] = json!("available");
                row["installedVersion"] = Value::Null;
                row["packageFormat"] = row["format"].as_str().unwrap_or("zip").into();
                row["hasAssets"] = json!(row.get("assetIndex").is_some());
                row["packReady"] = json!(false);
                let folder = row["folder"].as_str().unwrap();
                let Some(thumb) = row["thumbnail"].as_str().filter(|s| !s.is_empty()) else {
                    return row;
                };
                let picture = image::open(path.parent().unwrap().join(folder).join(thumb))
                    .unwrap()
                    .thumbnail(480, 270)
                    .to_rgba8();
                let tex = ctx.load_texture(
                    "Published-template capture",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [picture.width() as usize, picture.height() as usize],
                        picture.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                );
                self.thumbnails.insert(
                    row["id"].as_str().unwrap().to_owned(),
                    (row["version"].as_str().unwrap().to_owned(), tex),
                );
                row
            })
            .collect();
        self.started = true;
        if std::env::var_os("EXOMOTION_SKILL_COPY_CAPTURE").is_some() {
            self.filter = CatalogFilter::Skills;
            let targets = ["org.exocore.skill.portrait", "org.exocore.skill.sky"];
            for row in &mut self.rows {
                if targets.iter().any(|t| row["templateId"] == *t) {
                    row["status"] = json!("installed");
                    row["packReady"] = json!(true);
                    row["installedVersion"] = row["version"].clone();
                    self.selected_guides
                        .insert(row["id"].as_str().unwrap().to_owned());
                }
            }
        }
        if std::env::var("EXOMOTION_TEMPLATE_CAPTURE_FILTER")
            .ok()
            .as_deref()
            == Some("skills")
        {
            self.filter = CatalogFilter::Skills;
        } else if std::env::var("EXOMOTION_TEMPLATE_CAPTURE_FILTER")
            .ok()
            .as_deref()
            == Some("resources")
        {
            self.filter = CatalogFilter::Resources;
        }
    }

    pub(super) fn render(&mut self, ui: &mut Ui, query: &str) -> Option<String> {
        let ctx = ui.ctx().clone();
        let p = theme::palette();
        if let Some(project_id) = self.poll(&ctx) {
            return Some(project_id);
        }
        if !self.started {
            self.started = true;
            // Tests inject deterministic in-memory rows; never hit the network.
            if !cfg!(test) {
                self.refresh_after_cache = true;
                self.start(&ctx, "template_list", json!({}));
            }
        }
        // Poll metadata only while Templates is visible, at most every five
        // minutes; check-now remains available. No pack bytes are auto-fetched.
        if !cfg!(test) && self.task.is_none() {
            let interval = std::time::Duration::from_secs(300);
            if self.last_refresh.is_some_and(|at| at.elapsed() >= interval) {
                self.start(&ctx, "template_refresh", json!({}));
            }
            if let Some(at) = self.last_refresh {
                ctx.request_repaint_after(interval.saturating_sub(at.elapsed()));
            }
        }
        ui.add_space(13.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            ui.label(
                RichText::new("Templates & skills")
                    .font(theme::font_semibold(18.))
                    .color(p.text),
            );
            if ui
                .add_enabled(
                    self.task.is_none(),
                    egui::Button::new("Check updates")
                        .min_size(vec2(108., 32.))
                        .corner_radius(8.),
                )
                .clicked()
            {
                self.failed_images.clear();
                self.start(&ctx, "template_refresh", json!({}));
            }
        });
        ui.label(
            RichText::new(
                "Download a small MCP guide or a complete editable resource pack. Installed items work offline.",
            )
            .size(13.)
            .color(p.text_muted),
        );
        ui.horizontal_wrapped(|ui| {
            #[cfg(not(target_os = "android"))]
            if ui.add_enabled(self.task.is_none(), egui::Button::new("Import private folder")).clicked() {
                self.import_private(&ctx, true);
            }
            if ui.add_enabled(self.task.is_none(), egui::Button::new("Import ZIP / Collection")).clicked() {
                self.import_private(&ctx, false);
            }
        });
        ui.label(RichText::new("Offline imports are private. Reimport the same pack to repair or update it.").size(12.).color(p.text_muted));
        #[cfg(target_os = "android")]
        ui.label(RichText::new("Private downloads survive updates. Clearing app data or uninstalling removes them; export projects you want to keep.").size(12.).color(p.text_muted));
        let active_download = self
            .task
            .as_ref()
            .filter(|task| task.op == "template_download")
            .and_then(|task| {
                let id = task.id.clone()?;
                let mut status = crate::server::template_download_status(&id);
                if status["serial"].as_u64() == task.previous_serial {
                    status = json!({"phase":"preparing"});
                }
                // Up to 10 refreshes per second, only while a transfer is active.
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                Some((id, status))
            });
        if let Some(task) = self
            .task
            .as_ref()
            .filter(|task| task.op != "template_download")
        {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(match task.op {
                    "template_import_local" => "Selecting and verifying private pack...",
                    "template_open" => "Preparing editable project...",
                    "template_skill_read" => "Reading verified guide...",
                    "template_delete" => "Removing download...",
                    "template_refresh" => "Checking template repositories...",
                    _ => "Refreshing your library...",
                });
            });
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).size(12.).color(p.text_muted));
        }
        ui.add_space(8.);
        let input_id = egui::Id::unique("template-skill-search");
        ui.horizontal(|ui| {
            let search = ui.add(
                egui::Button::new("Search")
                    .min_size(vec2(65., 34.))
                    .corner_radius(8),
            );
            let clear_w = if self.query.is_empty() { 0. } else { 54. };
            let field_width = (ui.available_width() - clear_w).max(40.);
            ui.add_sized(
                [field_width, 34.],
                egui::TextEdit::singleline(&mut self.query)
                    .id(input_id)
                    .hint_text("Search skills or templates…"),
            );
            if search.clicked() {
                ui.memory_mut(|m| m.request_focus(input_id));
            }
            if !self.query.is_empty() && ui.button("Clear").clicked() {
                self.query.clear();
            }
        });
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6., 5.);
            for filter in [
                CatalogFilter::All,
                CatalogFilter::Skills,
                CatalogFilter::Resources,
            ] {
                let count = self.rows.iter().filter(|r| filter.includes(r)).count();
                let active = self.filter == filter;
                let label = format!("{} · {count}", filter.label());
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(12.).color(if active {
                            p.accent_dark
                        } else {
                            p.text
                        }))
                        .fill(if active { p.panel } else { p.surface })
                        .stroke(Stroke::new(
                            1.,
                            if active { p.accent_dark } else { p.border },
                        ))
                        .corner_radius(8)
                        .min_size(vec2(0., 32.)),
                    )
                    .clicked()
                {
                    self.filter = filter;
                }
            }
        });
        ui.add_space(12.);
        let query = format!("{} {}", query.trim(), self.query.trim())
            .trim()
            .to_lowercase();
        let mut visible: Vec<Value> = self
            .rows
            .iter()
            .filter(|row| self.filter.includes(row) && matches_query(row, &query))
            .cloned()
            .collect();
        // Preserve both packs at the top; a guide-only list never hides resource
        // entries in the same visual group or loads unnecessary image bytes.
        visible.sort_by_key(|row| is_skill(row));
        if self.selected_guides.is_empty() {
            if visible.iter().any(copy_ready) {
                ui.label(
                    RichText::new("Long-press a downloaded card to select multiple skills.")
                        .size(12.)
                        .color(p.text_muted),
                );
                ui.add_space(4.);
            }
        } else {
            egui::Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1., p.accent_dark))
                .corner_radius(10)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{} selected", self.selected_guides.len()))
                                .font(theme::font_semibold(14.))
                                .color(p.accent_dark),
                        );
                        if ui
                            .button("Select visible")
                            .on_hover_text("Add all downloaded visible guides")
                            .clicked()
                        {
                            self.selected_guides.extend(
                                visible
                                    .iter()
                                    .filter(|r| copy_ready(r))
                                    .filter_map(|r| r["id"].as_str().map(str::to_owned)),
                            );
                        }
                        if ui.button("Clear selection").clicked() {
                            self.selected_guides.clear();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !self.selected_guides.is_empty(),
                                egui::Button::new("Copy IDs").min_size(vec2(92., 34.)),
                            )
                            .clicked()
                        {
                            let n = self.selected_guides.len();
                            let text = ids_text(self.selected_guides.iter().map(String::as_str));
                            self.copy_feedback(&ctx, text, format!("{n} exact skill IDs copied."));
                        }
                        if ui
                            .add_enabled(
                                !self.selected_guides.is_empty(),
                                egui::Button::new(
                                    RichText::new("Copy AI prompt").color(p.accent_dark),
                                )
                                .stroke(Stroke::new(1., p.accent_dark))
                                .min_size(vec2(126., 34.)),
                            )
                            .clicked()
                        {
                            let n = self.selected_guides.len();
                            let text = ai_prompt(self.selected_guides.iter().map(String::as_str));
                            self.copy_feedback(
                                &ctx,
                                text,
                                format!("AI prompt with {n} skill IDs copied."),
                            );
                        }
                    });
                    ui.label(
                        RichText::new("Tap another downloaded card to add or remove it.")
                            .size(11.)
                            .color(p.text_muted),
                    );
                });
            ui.add_space(6.);
        }
        if let Some((id, status)) = &active_download {
            if !visible
                .iter()
                .any(|row| row["id"].as_str() == Some(id.as_str()))
            {
                download_progress(ui, status);
            }
        }
        if visible.is_empty() && self.task.is_none() {
            egui::Frame::new().fill(p.panel).corner_radius(10).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(if query.is_empty() {"No community templates loaded"} else {"No matching community templates"}).color(p.text));
                ui.label(RichText::new("Check updates to refresh the online catalog. Installed templates are available offline.").size(12.).color(p.text_muted));
            });
        }
        let mut previous_group: Option<bool> = None;
        for row in visible {
            let skill = is_skill(&row);
            if previous_group != Some(skill) {
                ui.add_space(4.);
                ui.label(
                    RichText::new(if skill {
                        "Skills only"
                    } else {
                        "Skills + resources"
                    })
                    .font(theme::font_semibold(15.))
                    .color(p.text),
                );
                ui.label(
                    RichText::new(if skill {
                        "MCP workflow guides · no media or project download"
                    } else {
                        "Complete editable packs · guides and artwork"
                    })
                    .size(12.)
                    .color(p.text_muted),
                );
                previous_group = Some(skill);
            }
            let Some(id) = row["id"].as_str() else {
                continue;
            };
            let name = row["name"].as_str().unwrap_or("Untitled template");
            let version = row["version"].as_str().unwrap_or("?");
            let status = row["status"].as_str().unwrap_or("available");
            let installed = matches!(status, "installed" | "update_available");
            let indexed = row["hasAssets"].as_bool().unwrap_or(false)
                || row["installedHasAssets"].as_bool().unwrap_or(false);
            let pack_ready = row["packReady"].as_bool().unwrap_or(!indexed && installed);
            let local = row["local"] == true;
            let ready_for_copy = copy_ready(&row);
            let selecting = !self.selected_guides.is_empty();
            let selected = self.selected_guides.contains(id);
            let mut action = None;
            let mut force_download = false;
            let mut details = false;
            let mut delete = false;
            let label = match status {
                "installed" if local && !pack_ready => "Reimport needed",
                "installed" if local => "Private · Offline",
                "installed" if !pack_ready => "Repair needed",
                "installed" if indexed && pack_ready => "Ready offline",
                "installed" => "Installed",
                "update_available" => "Update available",
                _ => "Available",
            };
            egui::Frame::new().fill(p.panel).stroke(Stroke::new(if selected{2.}else{1.},if selected{p.accent_dark}else{p.border})).corner_radius(12).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(10., 5.);
                let width = ui.available_width();
                let title_rect = ui.allocate_exact_size(vec2(width, 32.), Sense::hover()).0;
                let icon_rect = Rect::from_min_size(pos2(title_rect.right()-40., title_rect.top()), vec2(40.,32.));
                let inset=if selecting && ready_for_copy {24.}else{0.};
                if selecting && ready_for_copy {
                    let c=title_rect.left_center()+vec2(8.,0.);
                    ui.painter().circle_stroke(c,8.,Stroke::new(1.5,if selected{p.accent_dark}else{p.text_muted}));
                    if selected{ui.painter().circle_filled(c,5.,p.accent_dark);}
                }
                let title = super::truncate_project_title(ui, name, (width-48.-inset).max(25.), theme::font_semibold(16.), p.text);
                ui.painter().text(title_rect.left_center()+vec2(inset,0.), egui::Align2::LEFT_CENTER, title, theme::font_semibold(16.), p.text);
                if ready_for_copy {
                    let hit=ui.interact(Rect::from_min_max(title_rect.min,pos2(icon_rect.left(),title_rect.bottom())),ui.make_persistent_id(("skill-select-header",id)),Sense::click());
                    self.card_selection(&hit,id);
                }
                let menu = ui.place(icon_rect,egui::Button::new("").min_size(vec2(40.,32.)).frame(false)).on_hover_text("Template actions");
                let center=menu.rect.center();
                if menu.hovered(){ui.painter().rect_filled(menu.rect,7,p.surface);}
                for y in [-5.,0.,5.] {ui.painter().circle_filled(center+vec2(0.,y),1.7,p.text_muted);}
                egui::Popup::menu(&menu).width(168.).show(|ui| {
                    if ui.button("Details").clicked() { details = true; ui.close(); }
                    if ready_for_copy {
                        if ui.button("Copy ID").clicked(){self.copy_feedback(&ctx,id.to_owned(),"Exact MCP skill ID copied.".into());ui.close();}
                        if ui.button("Copy AI prompt").clicked(){self.copy_feedback(&ctx,ai_prompt([id]),"AI prompt copied.".into());ui.close();}
                        if ui.button(if selected{"Deselect"}else{"Select guide"}).clicked(){self.toggle_guide(id);ui.close();}
                    }
                    if ui.add_enabled(installed && !local && self.task.is_none(),egui::Button::new("Verify / repair pack")).clicked() { action=Some("template_download");force_download=row["packageFormat"]=="zip";ui.close(); }
                    if ui.add_enabled(installed && !local && self.task.is_none(),egui::Button::new("Redownload full pack")).clicked() { action=Some("template_download");force_download=true;ui.close(); }
                    if ui.add_enabled(installed && self.task.is_none(),egui::Button::new("Delete download")).clicked() { delete = true; ui.close(); }
                });
                ui.add_space(3.);
                draw_badges(ui,&row);
                ui.add_space(3.);
                let thumb_w = if skill {44.} else {(width * 0.34).clamp(64., 168.)};
                let body=ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x=12.;
                    let (rect, _) = ui.allocate_exact_size(vec2(thumb_w, thumb_w * 0.64), Sense::hover());
                    ui.painter().rect_filled(rect, 8, p.surface);
                    if skill {
                        widgets::paint_icon(ui.painter(),widgets::Icon::Bookmark,Rect::from_center_size(rect.center(),Vec2::splat(23.)),p.accent_dark);
                    } else if let Some((_, tex)) = self.thumbnails.get(id) {
                        let scale = (rect.width()/tex.resolution_vec2().x).min(rect.height()/tex.resolution_vec2().y);
                        let image_rect = Rect::from_center_size(rect.center(), tex.resolution_vec2() * scale);
                        ui.painter().image(tex.id(), image_rect, Rect::from_min_max(pos2(0.,0.),pos2(1.,1.)), Color32::WHITE);
                    } else {
                        widgets::paint_icon(ui.painter(), widgets::Icon::Media, Rect::from_center_size(rect.center(), Vec2::splat(24.)), p.text_muted);
                        if ui.is_rect_visible(rect) { self.request_thumb(&ctx,id,Self::thumbnail_key(&row)); }
                    }
                    ui.vertical(|ui| {
                        ui.set_max_width((width-thumb_w-12.).max(60.));
                        let desc=row["description"].as_str().unwrap_or("");
                        let short=if width<380. && desc.chars().count()>108 {format!("{}…",desc.chars().take(105).collect::<String>())}else{desc.to_owned()};
                        ui.label(RichText::new(short).size(13.).color(p.text_muted));
                        ui.label(RichText::new(format!("Made by: {}",row["author"].as_str().unwrap_or("Unknown"))).size(12.).color(p.text_muted));
                        ui.label(RichText::new(format!("v{version}  ·  {label}")).size(12.).color(if installed { p.accent_dark } else {p.text_muted}));
                        if width>=380. {ui.label(RichText::new(row["templateId"].as_str().unwrap_or(id)).size(11.).monospace().color(p.text_dim));}
                    });
                });
                if ready_for_copy {
                    let hit=ui.interact(body.response.rect,ui.make_persistent_id(("skill-select-body",id)),Sense::click());
                    self.card_selection(&hit,id);
                }
                ui.add_space(5.);
                ui.separator();
                ui.add_space(2.);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    let btn=match status {
                        "installed" if local && !pack_ready=>("Reimport ZIP","template_import_local"),
                        "installed" if !pack_ready=>("Repair pack","template_download"),
                        "installed" if skill=>("Read guide","template_skill_read"),
                        "installed"=>("Use template","template_open"),
                        "update_available" if indexed=>("Update full pack","template_download"),
                        "update_available"=>("Update","template_download"),
                        _ if skill=>("Download guide","template_download"),
                        _ if indexed=>("Download full pack","template_download"),
                        _=>("Download","template_download"),
                    };
                    if ui.add_enabled(self.task.is_none(),egui::Button::new(RichText::new(btn.0).color(p.upload_fg)).fill(p.upload_bg).min_size(vec2(114.,38.)).corner_radius(8)).clicked() {action=Some(btn.1);}
                    if ready_for_copy {
                        if ui.button("Copy ID").clicked(){self.copy_feedback(&ctx,id.to_owned(),"Exact MCP skill ID copied.".into());}
                        if ui.button(if selected{"Copy selected prompt"}else{"AI prompt"}).on_hover_text("Copy a ready-to-use AI prompt").clicked(){
                            let text=if selected{ai_prompt(self.selected_guides.iter().map(String::as_str))}else{ai_prompt([id])};
                            self.copy_feedback(&ctx,text,"AI prompt copied.".into());
                        }
                        if ui.button(if selected{"Deselect"}else{"Select"}).clicked(){self.toggle_guide(id);}
                    }
                    if !local && !skill && status=="installed" && pack_ready && ui.add_enabled(self.task.is_none(),egui::Button::new("Repair pack").min_size(vec2(100.,38.))).clicked() {
                        action=Some("template_download");force_download=row["packageFormat"]=="zip";
                    }
                    if status == "update_available" && row["installedVersion"]==row["version"] {
                        ui.label(RichText::new("Revised files · same version").size(12.).color(p.accent_dark));
                    }
                    if status == "update_available" && pack_ready && ui.add_enabled(self.task.is_none(),egui::Button::new(if skill {"Read installed"} else {"Use installed"}).min_size(vec2(102.,38.))).clicked() {
                        action=Some(if skill {"template_skill_read"} else {"template_open"});
                    }
                    if !skill && pack_ready && status=="installed" && ui.add_enabled(self.task.is_none(),egui::Button::new("Read guide").min_size(vec2(100.,38.))).clicked(){
                        action=Some("template_skill_read");
                    }
                    if indexed {
                        if let Some(bytes)=row["packBytes"].as_u64() {
                            ui.label(RichText::new(format!("{:.2} MB full pack",bytes as f64 / 1_000_000.)).size(12.).color(p.text_muted));
                        } else {
                            ui.label(RichText::new("All resources included").size(12.).color(p.text_muted));
                        }
                    } else if let Some(bytes)=row["sizeBytes"].as_u64() {
                        ui.label(RichText::new(if skill {format!("{:.1} KB · guide only",bytes as f64 / 1_000.)}else{format!("{:.2} MB",bytes as f64 / 1_000_000.)}).size(12.).color(p.text_muted));
                    }
                });
                if let Some((active,status))=&active_download {
                    if active == id {
                        ui.add_space(6.);
                        download_progress(ui,status);
                    }
                }
                if self.expanded.as_deref() == Some(id) {
                    ui.separator();
                    ui.label(RichText::new(format!("Source: {}",row["source"].as_str().unwrap_or("Unknown"))).size(12.).color(p.text_muted));
                    ui.label(RichText::new(row["templateId"].as_str().unwrap_or(id)).size(11.).monospace().color(p.text_dim));
                    ui.label(RichText::new(row["description"].as_str().unwrap_or("")).size(12.).color(p.text_muted));
                    if let Some(installed) = row["installedVersion"].as_str() {
                        ui.label(RichText::new(format!("Installed version: {installed}")).size(12.).color(p.text_muted));
                    }
                    ui.label(RichText::new(if skill {"MCP instructions only. No project or resources are created or downloaded. Review publisher guidance before using it."} else {"Includes project and template-specific AI guidance. Review third-party instructions before following them."}).size(12.).color(p.text_muted));
                    if row["packageFormat"] == "folder" {
                        ui.label(RichText::new("Folder pack • verified files (no ZIP)").color(p.text_muted).size(12.));
                    }
                    if indexed{
                        ui.label(RichText::new(if pack_ready{"All verified pack resources are ready in the 2D and 3D editor. No further downloads required."}else{"Complete the entire pack first. Its resources will not appear in the editor until the full download verifies."}).size(12.).color(p.text_muted));
                        if let Some(n)=row["packFiles"].as_u64(){ui.label(RichText::new(format!("{n} verified files")).color(p.text_muted).size(12.));}
                    }
                    if let Some((guide_id, markdown))=&self.guide {
                        if guide_id==id {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("MCP guide").font(theme::font_semibold(14.)).color(p.text));
                                if ui.button("Copy guide").clicked() {
                                    #[cfg(target_os="android")]
                                    { let _=crate::android::copy_text(markdown); }
                                    #[cfg(not(target_os="android"))]
                                    ctx.copy_text(markdown.clone());
                                }
                            });
                            ui.label(RichText::new("Publisher reference · review before using").size(12.).color(p.text_muted));
                            egui::ScrollArea::vertical().id_salt(("template-guide",id)).max_height(280.).show(ui,|ui|{
                                ui.add(egui::Label::new(RichText::new(markdown).size(13.).color(p.text)).wrap().selectable(true));
                            });
                        }
                    }
                }
            });
            if details {
                self.expanded = if self.expanded.as_deref() == Some(id) {
                    None
                } else {
                    Some(id.to_owned())
                };
            }
            if delete {
                self.confirm_delete = Some((id.to_owned(), name.to_owned()));
            }
            if let Some(op) = action {
                if op == "template_import_local" {
                    self.import_private(&ctx, false);
                    continue;
                }
                let args = if op == "template_download" && force_download {
                    json!({"id":id,"force":true})
                } else {
                    json!({"id":id})
                };
                self.start(&ctx, op, args);
            }
            ui.add_space(8.);
        }
        if let Some((id, name)) = self.confirm_delete.take() {
            let mut keep = true;
            let result = egui::Modal::new(egui::Id::unique("delete-community-template")).show(&ctx,|ui| {
                ui.set_width((ctx.content_rect().width()-60.).clamp(180.,360.));
                ui.heading("Remove downloaded template?");
                ui.label(&name);
                ui.label("This removes the downloaded copy only. Existing editable projects will not be deleted.");
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {keep=false;}
                    if ui.button(RichText::new("Delete").color(p.danger)).clicked() {
                        keep=false;
                        self.start(&ctx,"template_delete",json!({"id":id,"confirm_id":id}));
                    }
                });
            });
            if keep && !result.should_close() {
                self.confirm_delete = Some((id, name));
            }
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.held_guide = None;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_download_progress_labels_render_at_phone_and_desktop_widths() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for width in [360., 960.] {
            for (status, expected) in [
                (
                    json!({"phase":"downloading","downloadedBytes":16_890_000,"totalBytes":35_940_000,"percent":46}),
                    "46%  ·  16.89 / 35.94 MB downloaded",
                ),
                (
                    json!({"phase":"preparing","downloadedBytes":1_020_000}),
                    "1.02 MB downloaded · calculating total",
                ),
                (
                    json!({"phase":"verifying","downloadedBytes":35_940_000,"totalBytes":35_940_000,"percent":100}),
                    "Verifying pack…",
                ),
                (
                    json!({"phase":"installing","downloadedBytes":35_940_000,"totalBytes":35_940_000,"percent":100}),
                    "Installing verified pack…",
                ),
            ] {
                let output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 600.))),
                        ..Default::default()
                    },
                    |ui| {
                        download_progress(ui, &status);
                    },
                );
                assert!(
                    output.shapes.iter().any(
                        |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==expected)
                    ),
                    "missing {expected} at {width}"
                );
                output.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    fn revised_template_and_repair_actions_render_at_phone_and_desktop_widths() {
        let mut browser = Browser::default();
        browser.rows_from(&json!({"templates":[
            {"id":"source/revised","name":"Revised Pack","version":"2.0.0","installedVersion":"2.0.0","status":"update_available","hasAssets":true,"packReady":true,"thumbnailKey":"new"},
            {"id":"source/installed","name":"Installed Pack","version":"1.0.0","installedVersion":"1.0.0","status":"installed","hasAssets":true,"packReady":true,"thumbnailKey":"same"}
        ]}));
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for width in [360., 960.] {
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 1000.))),
                    ..Default::default()
                },
                |ui| {
                    browser.render(ui, "");
                },
            );
            for text in [
                "Update full pack",
                "Use installed",
                "Revised files · same version",
                "Repair pack",
            ] {
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==text)),
                    "missing {text} at {width}"
                );
            }
            output.drop_without_applying_deltas();
        }
    }

    #[test]
    fn skill_library_search_tags_and_native_cards() {
        let mut browser = Browser::default();
        let rows = json!({"templates":[
            {"id":"source/sky","name":"Sky Replacement","kind":"skills","tags":["skills","2d","3d"],"description":"Adaptive lighting","status":"available","version":"1.0.0","sizeBytes":4800},
            {"id":"source/rig","name":"Portrait rig","kind":"skills","tags":["skills","2d"],"status":"installed","version":"1.0.0","packReady":true},
            {"id":"source/film","name":"3D Animation","kind":"resources","tags":["animation","skills","3d"],"status":"available","version":"1.0.0","hasAssets":true}
        ]});
        browser.rows_from(&rows);
        browser.filter = CatalogFilter::Skills;
        assert!(matches_query(&browser.rows[0], "sky 3d"));
        assert!(!matches_query(&browser.rows[1], "3d"));
        assert!(!browser.filter.includes(&browser.rows[2]));
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for width in [360., 960.] {
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 1000.))),
                    ..Default::default()
                },
                |ui| {
                    browser.render(ui, "");
                },
            );
            let texts = output
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        Some(t.galley.text())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for expected in [
                "Search",
                "Skills only",
                "Sky Replacement",
                "Portrait rig",
                "Download guide",
                "Read guide",
                "2D",
                "3D",
            ] {
                assert!(texts.contains(&expected), "missing {expected} at {width}");
            }
            assert!(!texts.contains(&"3D Animation"));
            assert!(!texts.contains(&"Use template"));
            assert!(!texts.contains(&"Download full pack"));
            output.drop_without_applying_deltas();
        }
        browser.query = "sky 3d".into();
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(360., 800.))),
                ..Default::default()
            },
            |ui| {
                browser.render(ui, "");
            },
        );
        let texts = output
            .shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    Some(t.galley.text())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert!(texts.contains(&"Sky Replacement"));
        assert!(!texts.contains(&"Portrait rig"));
        output.drop_without_applying_deltas();
    }

    #[test]
    fn skill_copy_text_is_source_qualified_and_multiple_selection_stable() {
        let mut browser = Browser::default();
        let a = "ChoruOfficial/org.exocore.skill.portrait";
        let b = "ChoruOfficial/org.exocore.skill.sky";
        let c = "ChoruOfficial/org.exocore.skill.effects";
        let rows = json!({"templates":[
            {"id":a,"name":"Portrait","kind":"skills","status":"installed","packReady":true},
            {"id":b,"name":"Sky","kind":"skills","status":"update_available","packReady":true},
            {"id":c,"name":"Effects","kind":"skills","status":"available","packReady":false}
        ]});
        browser.rows_from(&rows);
        browser.toggle_guide(a);
        browser.toggle_guide(b);
        browser.toggle_guide(c);
        assert_eq!(browser.selected_guides.len(), 2);
        assert_eq!(
            ids_text(browser.selected_guides.iter().map(String::as_str)),
            format!("{a}\n{b}")
        );
        assert_eq!(ai_prompt(browser.selected_guides.iter().map(String::as_str)),format!("Can you read these ExoMotion skills using MCP?\n\n- {a}\n- {b}\n\nUse template_skill_read for each ID. Read and combine all the guides before editing my project. If I already have a project, continue it instead of creating a new one."));
        browser.query = "sky".into();
        assert_eq!(browser.selected_guides.len(), 2);
        let mut damaged = rows.clone();
        damaged["templates"][0]["packReady"] = json!(false);
        browser.rows_from(&damaged);
        assert_eq!(browser.selected_guides, BTreeSet::from([b.to_owned()]));
        browser.rows_from(&json!({"templates":[]}));
        assert!(browser.selected_guides.is_empty());
    }

    #[test]
    fn skill_phone_long_press_select_and_copy_multiple_native() {
        let mut browser = Browser::default();
        let a = "ChoruOfficial/org.exocore.skill.portrait";
        let b = "ChoruOfficial/org.exocore.skill.sky";
        browser.rows_from(&json!({"templates":[
            {"id":a,"name":"Portrait Guide","kind":"skills","tags":["skills","2d"],"status":"installed","version":"1.0.0","packReady":true},
            {"id":b,"name":"Sky Guide","kind":"skills","tags":["skills","2d","3d"],"status":"installed","version":"1.0.0","packReady":true}
        ]}));
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply(&ctx);
        let size = vec2(360., 1100.);
        let frame = |browser: &mut Browser, time: f64, events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), size)),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    browser.render(ui, "");
                },
            )
        };
        let locate = |out: &egui::FullOutput, label: &str| -> egui::Pos2 {
            out.shapes
                .iter()
                .find_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("Missing {label}"))
        };
        let out = frame(&mut browser, 1., vec![]);
        out.drop_without_applying_deltas();
        let init = frame(&mut browser, 1.1, vec![]);
        let p = locate(&init, "Portrait Guide");
        init.drop_without_applying_deltas();
        let btn = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            &mut browser,
            1.2,
            vec![egui::Event::PointerMoved(p), btn(p, true)],
        )
        .drop_without_applying_deltas();
        frame(&mut browser, 1.9, vec![]).drop_without_applying_deltas();
        assert!(
            browser.selected_guides.contains(a),
            "long press should select the downloaded guide"
        );
        frame(&mut browser, 2.0, vec![btn(p, false)]).drop_without_applying_deltas();
        assert_eq!(browser.selected_guides.len(), 1);
        let out = frame(&mut browser, 2.1, vec![]);
        let p = locate(&out, "Sky Guide");
        out.drop_without_applying_deltas();
        frame(
            &mut browser,
            2.2,
            vec![egui::Event::PointerMoved(p), btn(p, true)],
        )
        .drop_without_applying_deltas();
        frame(&mut browser, 2.3, vec![btn(p, false)]).drop_without_applying_deltas();
        assert_eq!(browser.selected_guides.len(), 2);
        let out = frame(&mut browser, 2.4, vec![]);
        let p = locate(&out, "Copy AI prompt");
        out.drop_without_applying_deltas();
        frame(
            &mut browser,
            2.5,
            vec![egui::Event::PointerMoved(p), btn(p, true)],
        )
        .drop_without_applying_deltas();
        let out = frame(&mut browser, 2.6, vec![btn(p, false)]);
        #[cfg(not(target_os = "android"))]
        assert!(
            out.platform_output.commands.iter().any(
                |cmd| matches!(cmd,egui::OutputCommand::CopyText(text) if text == &ai_prompt([a,b]))
            ),
            "expected native clipboard prompt"
        );
        out.drop_without_applying_deltas();
    }

    #[test]
    fn catalog_rows_are_filtered_and_render_real_metadata() {
        let mut browser = Browser::default();
        browser.rows_from(&json!({"templates":[{
            "id":"ChoruOfficial/org.exocore.animation","templateId":"org.exocore.animation",
            "source":"ChoruOfficial","name":"Exocore Animation",
            "description":"Native 3D scene","author":"Exocore Organization","version":"1.0.0",
            "status":"available","sizeBytes":123456
        }]}));
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for width in [360., 960.] {
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 600.))),
                    ..Default::default()
                },
                |ui| {
                    browser.render(ui, "exocore");
                },
            );
            for expected in [
                "Exocore Animation",
                "Download",
                "Check updates",
                "Made by: Exocore Organization",
            ] {
                assert!(
                    output.shapes.iter().any(
                        |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==expected)
                    ),
                    "missing {expected} at {width}"
                );
            }
            output.drop_without_applying_deltas();
        }
        let output = ctx.run_ui(Default::default(), |ui| {
            browser.render(ui, "not listed");
        });
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="No matching community templates")));
        output.drop_without_applying_deltas();
    }
}
