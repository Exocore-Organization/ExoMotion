//! On-demand community template browser. All network/ZIP work stays off the UI thread.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use egui::{pos2, vec2, Rect, Sense, Stroke, Ui};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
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
}

impl Browser {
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
                        } else {
                            match task.op {
                                "template_download" => {
                                    "Complete template pack verified and ready offline."
                                }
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
                    if task.op == "template_open" {
                        self.start(ctx, "template_list", json!({}));
                        return result["id"].as_str().map(str::to_owned);
                    }
                    if matches!(task.op, "template_download" | "template_delete") {
                        if let Some(id) = task.id.as_ref() {
                            self.thumbnails.remove(id);
                            self.failed_images.remove(id);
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
                let folder = row["folder"].as_str().unwrap();
                let thumb = row["thumbnail"].as_str().unwrap();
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
        ui.add_space(24.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            ui.label(
                RichText::new("Community templates")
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
                "Download a complete pack once. Its resources appear in both editors and work offline.",
            )
            .size(13.)
            .color(p.text_muted),
        );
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
                    "template_open" => "Preparing editable project...",
                    "template_delete" => "Removing download...",
                    "template_refresh" => "Checking template repositories...",
                    _ => "Refreshing your library...",
                });
            });
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).size(12.).color(p.text_muted));
        }
        ui.add_space(10.);
        let query = query.trim().to_lowercase();
        let visible: Vec<Value> = self
            .rows
            .iter()
            .filter(|row| {
                query.is_empty()
                    || ["name", "description", "author", "templateId", "source"]
                        .iter()
                        .any(|key| {
                            row[*key]
                                .as_str()
                                .unwrap_or_default()
                                .to_lowercase()
                                .contains(&query)
                        })
            })
            .cloned()
            .collect();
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
        for row in visible {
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
            let mut action = None;
            let mut force_download = false;
            let mut details = false;
            let mut delete = false;
            let label = match status {
                "installed" if !pack_ready => "Repair needed",
                "installed" if indexed && pack_ready => "Ready offline",
                "installed" => "Installed",
                "update_available" => "Update available",
                _ => "Available",
            };
            egui::Frame::new().fill(p.panel).stroke(Stroke::new(1., p.border)).corner_radius(12).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(10., 5.);
                let width = ui.available_width();
                let title_rect = ui.allocate_exact_size(vec2(width, 32.), Sense::hover()).0;
                let icon_rect = Rect::from_min_size(pos2(title_rect.right()-40., title_rect.top()), vec2(40.,32.));
                let title = super::truncate_project_title(ui, name, (width-48.).max(25.), theme::font_semibold(16.), p.text);
                ui.painter().text(title_rect.left_center(), egui::Align2::LEFT_CENTER, title, theme::font_semibold(16.), p.text);
                let menu = ui.place(icon_rect,egui::Button::new("").min_size(vec2(40.,32.)).frame(false)).on_hover_text("Template actions");
                let center=menu.rect.center();
                if menu.hovered(){ui.painter().rect_filled(menu.rect,7,p.surface);}
                for y in [-5.,0.,5.] {ui.painter().circle_filled(center+vec2(0.,y),1.7,p.text_muted);}
                egui::Popup::menu(&menu).width(168.).show(|ui| {
                    if ui.button("Details").clicked() { details = true; ui.close(); }
                    if ui.add_enabled(installed && self.task.is_none(),egui::Button::new("Verify / repair pack")).clicked() { action=Some("template_download");force_download=row["packageFormat"]=="zip";ui.close(); }
                    if ui.add_enabled(installed && self.task.is_none(),egui::Button::new("Redownload full pack")).clicked() { action=Some("template_download");force_download=true;ui.close(); }
                    if ui.add_enabled(installed && self.task.is_none(),egui::Button::new("Delete download")).clicked() { delete = true; ui.close(); }
                });
                ui.add_space(3.);
                let thumb_w = (width * 0.34).clamp(64., 168.);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x=12.;
                    let (rect, _) = ui.allocate_exact_size(vec2(thumb_w, thumb_w * 0.64), Sense::hover());
                    ui.painter().rect_filled(rect, 8, p.surface);
                    if let Some((_, tex)) = self.thumbnails.get(id) {
                        let scale = (rect.width()/tex.resolution_vec2().x).min(rect.height()/tex.resolution_vec2().y);
                        let image_rect = Rect::from_center_size(rect.center(), tex.resolution_vec2() * scale);
                        ui.painter().image(tex.id(), image_rect, Rect::from_min_max(pos2(0.,0.),pos2(1.,1.)), Color32::WHITE);
                    } else {
                        widgets::paint_icon(ui.painter(), widgets::Icon::Media, Rect::from_center_size(rect.center(), Vec2::splat(24.)), p.text_muted);
                        if ui.is_rect_visible(rect) { self.request_thumb(&ctx,id,Self::thumbnail_key(&row)); }
                    }
                    ui.vertical(|ui| {
                        ui.set_max_width((width-thumb_w-12.).max(60.));
                        ui.label(RichText::new(row["description"].as_str().unwrap_or("")).size(13.).color(p.text_muted));
                        ui.label(RichText::new(format!("Made by: {}",row["author"].as_str().unwrap_or("Unknown"))).size(12.).color(p.text_muted));
                        ui.label(RichText::new(format!("v{version}  ·  {label}")).size(12.).color(if installed { p.accent_dark } else {p.text_muted}));
                        ui.label(RichText::new(row["templateId"].as_str().unwrap_or(id)).size(11.).monospace().color(p.text_dim));
                    });
                });
                ui.add_space(9.);
                ui.separator();
                ui.add_space(3.);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    let btn=match status {
                        "installed" if !pack_ready=>("Repair pack","template_download"),
                        "installed"=>("Use template","template_open"),
                        "update_available" if indexed=>("Update full pack","template_download"),
                        "update_available"=>("Update","template_download"),
                        _ if indexed=>("Download full pack","template_download"),
                        _=>("Download","template_download"),
                    };
                    if ui.add_enabled(self.task.is_none(),egui::Button::new(RichText::new(btn.0).color(p.upload_fg)).fill(p.upload_bg).min_size(vec2(114.,38.)).corner_radius(8)).clicked() {action=Some(btn.1);}
                    if status=="installed" && pack_ready && ui.add_enabled(self.task.is_none(),egui::Button::new("Repair pack").min_size(vec2(100.,38.))).clicked() {
                        action=Some("template_download");force_download=row["packageFormat"]=="zip";
                    }
                    if status == "update_available" && row["installedVersion"]==row["version"] {
                        ui.label(RichText::new("Revised files · same version").size(12.).color(p.accent_dark));
                    }
                    if status == "update_available" && pack_ready && ui.add_enabled(self.task.is_none(),egui::Button::new("Use installed").min_size(vec2(102.,38.))).clicked() {
                        action=Some("template_open");
                    }
                    if indexed {
                        if let Some(bytes)=row["packBytes"].as_u64() {
                            ui.label(RichText::new(format!("{:.2} MB full pack",bytes as f64 / 1_000_000.)).size(12.).color(p.text_muted));
                        } else {
                            ui.label(RichText::new("All resources included").size(12.).color(p.text_muted));
                        }
                    } else if let Some(bytes)=row["sizeBytes"].as_u64() {
                        ui.label(RichText::new(format!("{:.2} MB",bytes as f64 / 1_000_000.)).size(12.).color(p.text_muted));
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
                    if let Some(installed) = row["installedVersion"].as_str() {
                        ui.label(RichText::new(format!("Installed version: {installed}")).size(12.).color(p.text_muted));
                    }
                    ui.label(RichText::new("Includes project and template-specific AI guidance. Review third-party instructions before following them.").size(12.).color(p.text_muted));
                    if row["packageFormat"] == "folder" {
                        ui.label(RichText::new("Folder pack • verified files (no ZIP)").color(p.text_muted).size(12.));
                    }
                    if indexed{
                        ui.label(RichText::new(if pack_ready{"All verified pack resources are ready in the 2D and 3D editor. No further downloads required."}else{"Complete the entire pack first. Its resources will not appear in the editor until the full download verifies."}).size(12.).color(p.text_muted));
                        if let Some(n)=row["packFiles"].as_u64(){ui.label(RichText::new(format!("{n} verified files")).color(p.text_muted).size(12.));}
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
