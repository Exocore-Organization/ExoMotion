//! Fully installed resource packs, with bounded local thumbnail generation.
use super::picker::ResourceKind;
use crate::{
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, RichText, Vec2};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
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
}
#[derive(Clone, Copy)]
enum Preview {
    Cover,
    Image,
    Model,
}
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
    task: Option<Receiver<Result<Value, String>>>,
    error: String,
    thumbs: HashMap<String, egui::TextureHandle>,
    lru: VecDeque<String>,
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
        }
    }
    fn includes(self, path: &str, kind: ResourceKind) -> bool {
        match self {
            Self::All => true,
            Self::Characters => kind == ResourceKind::Model && path.starts_with("characters/"),
            Self::Worlds => kind == ResourceKind::Model && path.starts_with("worlds/"),
            Self::Props => kind == ResourceKind::Model && path.starts_with("props/"),
            Self::Images => kind == ResourceKind::Visual,
            Self::Audio => kind == ResourceKind::Audio,
        }
    }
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
        .replace('_', " ")
        .replace('-', " ")
}
fn reference(path: &str, kind: ResourceKind) -> bool {
    kind == ResourceKind::Visual
        && (path.contains("/previews/")
            || (path.starts_with("worlds/") && !path.contains("/textures/")))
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
        self.selected = None;
        self.files.clear();
        self.query.clear();
        self.filter = Filter::All;
        self.start(ctx, "template_list", json!({}));
    }
    pub(super) fn reset(&mut self) {
        if self.task.is_none() {
            self.rows = None;
            self.selected = None;
            self.files.clear();
            self.query.clear();
            self.error.clear();
            self.filter = Filter::All;
        }
    }
    #[cfg(test)]
    pub(super) fn clear_previews_for_capture(&mut self) {
        self.thumbs.clear();
        self.lru.clear();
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
                    const MAX_THUMBS: usize = 18;
                    while self.thumbs.len() >= MAX_THUMBS {
                        if let Some(old) = self.lru.pop_front() {
                            self.thumbs.remove(&old);
                        } else {
                            break;
                        }
                    }
                    let tex = ctx.load_texture(
                        format!("Pack preview {}", task.key),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.lru.push_back(task.key.clone());
                    self.thumbs.insert(task.key, tex);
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
        let p = theme::palette();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 7, p.input_bg);
        let key = thumb_key(id, version, path);
        if let Some(tex) = self.thumbs.get(&key) {
            self.lru.retain(|k| k != &key);
            self.lru.push_back(key);
            let size = tex.resolution_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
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
            if ui.is_rect_visible(rect) {
                if let Some(source) = source {
                    self.request_preview(ui.ctx(), id, version, path, source);
                }
            }
        }
    }
    pub(super) fn render(&mut self, ui: &mut egui::Ui, in_3d: bool, busy: bool) -> Option<Choice> {
        let ctx = ui.ctx().clone();
        let p = theme::palette();
        self.poll(&ctx);
        if self.rows.is_none() && self.task.is_none() {
            self.refresh(&ctx);
        }
        if self.selected.is_none() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Installed packs")
                        .strong()
                        .size(16.)
                        .color(p.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!busy && self.task.is_none(), egui::Button::new("Refresh"))
                        .clicked()
                    {
                        self.refresh(&ctx);
                    }
                });
            });
            if self.rows.as_ref().is_some_and(|v| v.is_empty()) && self.task.is_none() {
                ui.label(RichText::new("No complete packs yet").strong());
                ui.label(RichText::new("Download an entire pack in Home → Templates. It will appear here automatically, ready for offline use.").size(13.).color(p.text_muted));
            }
            for row in self.rows.clone().unwrap_or_default() {
                let (Some(id), Some(name), Some(version)) = (
                    row["id"].as_str(),
                    row["name"].as_str(),
                    row["installedVersion"].as_str(),
                ) else {
                    continue;
                };
                egui::Frame::new()
                    .fill(p.panel)
                    .stroke(egui::Stroke::new(1., p.border))
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let width = ui.available_width();
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(width, (width * 0.46).clamp(96., 190.)),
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
                        ui.add_space(5.);
                        ui.label(RichText::new(name).strong().size(17.).color(p.text));
                        ui.label(
                            RichText::new(if let Some(n) = row["packFiles"].as_u64() {
                                format!("v{version}  •  {n} files  •  Ready offline")
                            } else {
                                format!("v{version}  •  Ready offline")
                            })
                            .size(12.)
                            .color(p.text_muted),
                        );
                        if ui
                            .add_enabled(
                                !busy && self.task.is_none(),
                                egui::Button::new(
                                    RichText::new("Open pack").strong().color(p.upload_fg),
                                )
                                .fill(p.upload_bg)
                                .corner_radius(8)
                                .min_size(Vec2::new(width, 38.)),
                            )
                            .clicked()
                        {
                            self.selected = Some((id.into(), name.into(), version.into()));
                            self.files.clear();
                            self.filter = Filter::All;
                            self.query.clear();
                            self.start(&ctx, "template_asset_list", json!({"id":id}));
                        }
                    });
                ui.add_space(9.);
            }
        }
        if self.task.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading installed pack…");
            });
        }
        if !self.error.is_empty() {
            ui.label(RichText::new(&self.error).color(p.text_muted));
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Preparing resource…");
            });
        }
        let Some((id, name, version)) = self.selected.clone() else {
            return None;
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && self.task.is_none(),
                    egui::Button::new("‹ All packs"),
                )
                .clicked()
            {
                self.selected = None;
                self.files.clear();
                self.query.clear();
                self.error.clear();
                return;
            }
            ui.label(RichText::new(&name).strong().size(15.).color(p.text));
        });
        if self.selected.is_none() {
            return None;
        }
        ui.label(
            RichText::new("Ready offline · add assets directly to your edit")
                .size(12.)
                .color(p.text_muted),
        );
        ui.add_space(5.);
        ui.add_sized(
            [ui.available_width(), 36.],
            egui::TextEdit::singleline(&mut self.query).hint_text("Search resources…"),
        );
        ui.horizontal_wrapped(|ui| {
            for filter in [
                Filter::All,
                Filter::Characters,
                Filter::Worlds,
                Filter::Props,
                Filter::Images,
                Filter::Audio,
            ] {
                if in_3d && filter == Filter::Audio {
                    continue;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new(filter.label()).size(12.).color(
                            if self.filter == filter {
                                p.upload_fg
                            } else {
                                p.text
                            },
                        ))
                        .fill(if self.filter == filter {
                            p.upload_bg
                        } else {
                            p.panel
                        })
                        .corner_radius(8)
                        .min_size(Vec2::new(44., 31.)),
                    )
                    .clicked()
                {
                    self.filter = filter;
                }
            }
        });
        let query = self.query.trim().to_lowercase();
        let mut assets: Vec<(Value, String, ResourceKind)> = self
            .files
            .iter()
            .filter_map(|row| {
                let path = row["path"].as_str()?;
                let kind = ResourceKind::from_path(path)?;
                if row["downloaded"] != true
                    || (in_3d && kind == ResourceKind::Audio)
                    || !self.filter.includes(path, kind)
                    || !(path.to_lowercase().contains(&query)
                        || name_for(path).to_lowercase().contains(&query))
                {
                    return None;
                }
                Some((row.clone(), path.to_owned(), kind))
            })
            .collect();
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
                    }
                },
                path.ends_with(".blend"),
                path.clone(),
            )
        });
        ui.label(
            RichText::new(format!("{} assets", assets.len()))
                .color(p.text_muted)
                .size(12.),
        );
        ui.add_space(4.);
        if assets.is_empty() && self.task.is_none() {
            ui.label(
                RichText::new("No matching editable resources. Try a different category.")
                    .size(12.)
                    .color(p.text_muted),
            );
            return None;
        }
        let width = ui.available_width();
        let cols = ((width / 168.).floor() as usize).clamp(1, 5);
        let gap = 8.;
        let cell = ((width - gap * (cols - 1) as f32) / cols as f32).max(1.);
        let mut result = None;
        for row in assets.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (meta, path, kind) in row {
                    ui.allocate_ui_with_layout(
                        Vec2::new(cell, 1.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(cell);
                            egui::Frame::new()
                                .fill(p.panel)
                                .stroke(egui::Stroke::new(1., p.border))
                                .inner_margin(8)
                                .corner_radius(10)
                                .show(ui, |ui| {
                                    ui.set_width((cell - 18.).max(1.));
                                    let w = ui.available_width();
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(w, (w * 0.72).clamp(86., 154.)),
                                        egui::Sense::hover(),
                                    );
                                    let ext =
                                        path.rsplit('.').next().unwrap_or("").to_ascii_uppercase();
                                    let source = match kind {
                                        ResourceKind::Model => Some(Preview::Model),
                                        ResourceKind::Visual if ext != "MP4" => {
                                            Some(Preview::Image)
                                        }
                                        _ => None,
                                    };
                                    let icon = match kind {
                                        ResourceKind::Model => Icon::Polygon,
                                        ResourceKind::Visual => Icon::Media,
                                        ResourceKind::Audio => Icon::Music,
                                    };
                                    self.art(ui, rect, &id, &version, path, source, icon);
                                    ui.label(
                                        egui::RichText::new(name_for(path))
                                            .strong()
                                            .size(13.)
                                            .color(p.text),
                                    )
                                    .on_hover_text(path);
                                    ui.label(
                                        RichText::new(format!(
                                            "{ext} · {:.2} MB",
                                            meta["sizeBytes"].as_u64().unwrap_or_default() as f64
                                                / 1_000_000.
                                        ))
                                        .size(11.)
                                        .color(p.text_muted),
                                    );
                                    if reference(path, *kind) {
                                        ui.label(
                                            RichText::new("Reference image")
                                                .size(10.)
                                                .color(p.text_muted),
                                        );
                                    }
                                    let action = match kind {
                                        ResourceKind::Model if in_3d => "Add model",
                                        ResourceKind::Model => "Open 3D",
                                        ResourceKind::Visual if in_3d => "Add plane",
                                        ResourceKind::Visual => "Add media",
                                        ResourceKind::Audio => "Add audio",
                                    };
                                    let fits = *kind == ResourceKind::Model
                                        || meta["sizeBytes"].as_u64().unwrap_or(u64::MAX)
                                            <= crate::media::LIMIT as u64;
                                    if ui
                                        .add_enabled(
                                            !busy && self.task.is_none() && fits,
                                            egui::Button::new(
                                                RichText::new(action).strong().color(p.upload_fg),
                                            )
                                            .fill(p.upload_bg)
                                            .corner_radius(7)
                                            .min_size(Vec2::new(w, 34.)),
                                        )
                                        .on_hover_text(if fits {
                                            "Insert from this installed pack"
                                        } else {
                                            "Media exceeds the existing 20 MiB import limit"
                                        })
                                        .clicked()
                                    {
                                        result = Some(Choice {
                                            id: id.clone(),
                                            path: path.clone(),
                                            kind: *kind,
                                        });
                                    }
                                });
                        },
                    );
                }
            });
            ui.add_space(gap);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    }
}
