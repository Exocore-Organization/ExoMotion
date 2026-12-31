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
    rx: Receiver<Reply>,
}
struct ThumbnailTask {
    id: String,
    version: String,
    rx: Receiver<Result<egui::ColorImage, String>>,
}
#[derive(Default)]
pub(super) struct Browser {
    started: bool,
    refresh_after_cache: bool,
    rows: Vec<Value>,
    task: Option<Task>,
    thumb: Option<ThumbnailTask>,
    thumbnails: HashMap<String, (String, egui::TextureHandle)>,
    failed_images: HashSet<String>,
    expanded: Option<String>,
    assets: Option<(String, Vec<Value>)>,
    asset_query: String,
    asset_limit: usize,
    confirm_delete: Option<(String, String)>,
    notice: String,
}

impl Browser {
    fn start(&mut self, ctx: &egui::Context, op: &'static str, args: Value) {
        if self.task.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let repaint = ctx.clone();
        let result = std::thread::Builder::new()
            .name("exo-template".into())
            .spawn(move || {
                let _ = tx.send(crate::server::template_action(op, &args));
                repaint.request_repaint();
            });
        match result {
            Ok(_) => self.task = Some(Task { op, rx }),
            Err(error) => self.notice = format!("Could not start: {error}"),
        }
    }

    fn rows_from(&mut self, result: &Value) {
        if let Some(rows) = result["templates"].as_array() {
            self.rows = rows.clone();
            self.thumbnails.retain(|id, (version, _)| {
                rows.iter()
                    .any(|row| row["id"] == *id && row["version"] == *version)
            });
        }
    }

    fn poll(&mut self, ctx: &egui::Context) -> Option<String> {
        if let Some(task) = self.task.take() {
            match task.rx.try_recv() {
                Ok(Ok(result)) => {
                    self.rows_from(&result);
                    if task.op == "template_asset_list" {
                        self.assets = Some((
                            result["id"].as_str().unwrap_or_default().to_owned(),
                            result["assets"].as_array().cloned().unwrap_or_default(),
                        ));
                        self.asset_limit = 12;
                    } else if task.op == "template_asset_download" {
                        if let Some((id, assets)) = &mut self.assets {
                            if result["id"] == *id {
                                if let Some(asset) =
                                    assets.iter_mut().find(|a| a["path"] == result["path"])
                                {
                                    asset["downloaded"] = json!(true);
                                }
                            }
                        }
                    } else if matches!(
                        task.op,
                        "template_download" | "template_delete" | "template_refresh"
                    ) {
                        self.assets = None;
                    }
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
                        } else {
                            match task.op {
                                "template_refresh" => "Template catalog is up to date.",
                                "template_asset_list" => {
                                    "Optional assets are listed; files download individually."
                                }
                                "template_asset_download" => "Selected asset verified and saved.",
                                "template_download" => "Template saved on this device.",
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
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed_images.insert(task.id);
                }
                Err(mpsc::TryRecvError::Empty) => self.thumb = Some(task),
            }
        }
        None
    }

    fn request_thumb(&mut self, ctx: &egui::Context, id: &str, version: &str) {
        if self.thumb.is_some()
            || self.task.is_some()
            || self.failed_images.contains(id)
            || self.thumbnails.get(id).is_some_and(|(v, _)| v == version)
            || cfg!(test)
        {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let request = id.to_owned();
        let expected_version = version.to_owned();
        let repaint = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("exo-template-image".into())
            .spawn(move || {
                let decoded = (|| {
                    let data = crate::server::template_action(
                        "template_thumbnail",
                        &json!({"id":request}),
                    )?;
                    if data["version"].as_str() != Some(expected_version.as_str()) {
                        return Err("Thumbnail version changed; refresh catalog".into());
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
                version: version.to_owned(),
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
                "Download only the templates you want. Open a fresh editable copy anytime.",
            )
            .size(13.)
            .color(p.text_muted),
        );
        #[cfg(target_os = "android")]
        ui.label(RichText::new("Private downloads survive updates. Clearing app data or uninstalling removes them; export projects you want to keep.").size(12.).color(p.text_muted));
        if let Some(task) = self.task.as_ref() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(match task.op {
                    "template_download" => "Downloading and verifying...",
                    "template_asset_list" => "Reading asset index...",
                    "template_asset_download" => "Downloading selected asset...",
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
            let mut action = None;
            let mut asset_download = None;
            let mut details = false;
            let mut delete = false;
            let label = match status {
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
                        if ui.is_rect_visible(rect) { self.request_thumb(&ctx,id,version); }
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
                    let btn = match status {
                        "installed" => ("Use template","template_open"),
                        "update_available" => ("Update","template_download"),
                        _ => ("Download","template_download"),
                    };
                    if ui.add_enabled(self.task.is_none(),egui::Button::new(RichText::new(btn.0).color(p.upload_fg)).fill(p.upload_bg).min_size(vec2(114.,38.)).corner_radius(8)).clicked() {action=Some(btn.1);}
                    if status == "update_available" && ui.add_enabled(self.task.is_none(),egui::Button::new("Use installed").min_size(vec2(102.,38.))).clicked() {
                        action=Some("template_open");
                    }
                    if let Some(bytes)=row["sizeBytes"].as_u64() {
                        ui.label(RichText::new(format!("{:.2} MB",bytes as f64 / 1_000_000.)).size(12.).color(p.text_muted));
                    }
                });
                if self.expanded.as_deref() == Some(id) {
                    ui.separator();
                    ui.label(RichText::new(format!("Source: {}",row["source"].as_str().unwrap_or("Unknown"))).size(12.).color(p.text_muted));
                    if let Some(installed) = row["installedVersion"].as_str() {
                        ui.label(RichText::new(format!("Installed version: {installed}")).size(12.).color(p.text_muted));
                    }
                    ui.label(RichText::new("Includes project and template-specific AI guidance. Review third-party instructions before following them.").size(12.).color(p.text_muted));
                    if row["packageFormat"] == "folder" {
                        ui.label(RichText::new("Folder starter • verified individual files").color(p.text_muted).size(12.));
                    }
                    if row["installedHasAssets"].as_bool().unwrap_or(false) {
                        ui.add_space(6.);
                        if let Some((asset_id, assets)) = self.assets.as_ref().filter(|(asset_id,_)| asset_id == id) {
                            ui.label(RichText::new(format!("Optional assets • {}", assets.len())).strong().color(p.text));
                            ui.add(egui::TextEdit::singleline(&mut self.asset_query).hint_text("Search models, props, worlds...").desired_width(ui.available_width()));
                            let filter = self.asset_query.trim().to_lowercase();
                            let matching: Vec<_> = assets.iter().filter(|a| a["path"].as_str().is_some_and(|path| path.to_lowercase().contains(&filter))).collect();
                            for asset in matching.iter().take(self.asset_limit) {
                                let path = asset["path"].as_str().unwrap_or_default();
                                let saved = asset["downloaded"].as_bool().unwrap_or(false);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(path).size(12.).color(p.text));
                                    ui.label(RichText::new(format!("{:.2} MB",asset["sizeBytes"].as_u64().unwrap_or_default() as f64 / 1_000_000.)).size(11.).color(p.text_muted));
                                    if ui.add_enabled(!saved && self.task.is_none(), egui::Button::new(if saved {"Saved"} else {"Download"})).clicked() {
                                        asset_download = Some(path.to_owned());
                                    }
                                });
                            }
                            if matching.len() > self.asset_limit && ui.button("Show more").clicked() { self.asset_limit += 12; }
                            let _ = asset_id;
                        } else if ui.add_enabled(self.task.is_none(), egui::Button::new("Browse optional assets")).clicked() {
                            action = Some("template_asset_list");
                            self.asset_query.clear();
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
            if let Some(path) = asset_download {
                self.start(
                    &ctx,
                    "template_asset_download",
                    json!({"id":id,"path":path}),
                );
            }
            if let Some(op) = action {
                self.start(&ctx, op, json!({"id":id}));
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
