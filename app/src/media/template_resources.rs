//! Installed-template resources. Catalog/index I/O is asynchronous; no bulk downloads.
use super::picker::ResourceKind;
use crate::{
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, RichText, Vec2};
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone)]
pub(super) struct Choice {
    pub id: String,
    pub path: String,
    pub kind: ResourceKind,
    pub downloaded: bool,
}
#[derive(Default)]
pub(super) struct Packs {
    rows: Option<Vec<Value>>,
    selected: Option<(String, String)>,
    files: Vec<Value>,
    query: String,
    filter: Filter,
    saved_only: bool,
    page_limit: usize,
    task: Option<Receiver<Result<Value, String>>>,
    error: String,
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
        })
        .cloned()
        .collect()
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
            .name("exo-resource-packs".into())
            .spawn(move || {
                let result = crate::server::template_action(op, &args);
                let _ = tx.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => self.task = Some(rx),
            Err(e) => self.error = format!("Could not load packs: {e}"),
        }
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        self.selected = None;
        self.files.clear();
        self.query.clear();
        self.filter = Filter::All;
        self.saved_only = false;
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
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(task) = self.task.take() else {
            return;
        };
        match task.try_recv() {
            Ok(Ok(v)) => {
                if v["templates"].is_array() {
                    self.rows = Some(installed(&v));
                } else if self
                    .selected
                    .as_ref()
                    .is_some_and(|(id, _)| v["id"] == id.as_str())
                {
                    self.files = v["assets"].as_array().cloned().unwrap_or_default();
                    self.page_limit = 24;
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
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
            Err(TryRecvError::Disconnected) => {
                self.error = "Pack reader stopped. Refresh to retry.".into();
            }
        }
    }
    pub(super) fn render(&mut self, ui: &mut egui::Ui, in_3d: bool, busy: bool) -> Option<Choice> {
        let ctx = ui.ctx().clone();
        let p = theme::palette();
        self.poll(&ctx);
        if self.rows.is_none() && self.task.is_none() && !cfg!(test) {
            self.refresh(&ctx);
        }
        ui.horizontal_wrapped(|ui| {
            if self.selected.is_some()
                && ui
                    .add_enabled(self.task.is_none() && !busy, egui::Button::new("‹ Packs"))
                    .clicked()
            {
                self.selected = None;
                self.files.clear();
                self.query.clear();
                self.error.clear();
                self.filter = Filter::All;
            }
            let heading = self
                .selected
                .as_ref()
                .map(|(_, n)| n.as_str())
                .unwrap_or("Installed packs");
            ui.label(RichText::new(heading).strong().size(15.).color(p.text));
            if ui
                .add_enabled(self.task.is_none() && !busy, egui::Button::new("Refresh"))
                .clicked()
            {
                self.refresh(&ctx);
            }
        });
        if self.task.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading pack index…");
            });
        }
        if !self.error.is_empty() {
            ui.label(RichText::new(&self.error).size(12.).color(p.text_muted));
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Preparing selected resource…");
            });
        }
        if self.selected.is_none() {
            let rows = self.rows.clone().unwrap_or_default();
            if self.task.is_none() && rows.is_empty() {
                ui.label(
                    RichText::new("No resource packs installed")
                        .strong()
                        .color(p.text),
                );
                ui.label(RichText::new("Download a folder-based template from Home → Templates, then return here. Only selected files are downloaded.").size(12.).color(p.text_muted));
            }
            for r in rows {
                let (Some(id), Some(name)) = (r["id"].as_str(), r["name"].as_str()) else {
                    continue;
                };
                egui::Frame::new()
                    .fill(p.panel)
                    .corner_radius(8)
                    .inner_margin(9)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(name).strong().color(p.text));
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  v{}",
                                r["author"].as_str().unwrap_or("Community"),
                                r["installedVersion"].as_str().unwrap_or("?")
                            ))
                            .size(12.)
                            .color(p.text_muted),
                        );
                        if ui
                            .add_enabled(
                                self.task.is_none() && !busy,
                                egui::Button::new("Browse resources")
                                    .min_size(Vec2::new(118., 32.)),
                            )
                            .clicked()
                        {
                            self.selected = Some((id.to_owned(), name.to_owned()));
                            self.files.clear();
                            self.page_limit = 24;
                            self.start(&ctx, "template_asset_list", json!({"id":id}));
                        }
                    });
                ui.add_space(4.);
            }
            return None;
        }
        if in_3d && self.filter == Filter::Audio {
            self.filter = Filter::All;
        }
        ui.add_space(6.);
        ui.add_sized(
            [ui.available_width(), 34.],
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search assets…")
                .desired_width(ui.available_width()),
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
                        .corner_radius(7)
                        .min_size(Vec2::new(44., 30.)),
                    )
                    .clicked()
                {
                    self.filter = filter;
                    self.page_limit = 24;
                }
            }
        });
        ui.checkbox(&mut self.saved_only, "Saved only");
        let query = self.query.trim().to_lowercase();
        let mut assets: Vec<_> = self
            .files
            .iter()
            .filter_map(|r| {
                let path = r["path"].as_str()?;
                let kind = ResourceKind::from_path(path)?;
                if (in_3d && kind == ResourceKind::Audio)
                    || !self.filter.includes(path, kind)
                    || (self.saved_only && r["downloaded"] != true)
                    || !path.to_lowercase().contains(&query)
                {
                    return None;
                }
                Some((r, path, kind))
            })
            .collect();
        // Prefer runtime-ready GLB over editable source BLEND, then alphabetical.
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
                *path,
            )
        });
        ui.label(
            RichText::new(format!(
                "{} resources • download only what you use",
                assets.len()
            ))
            .size(11.)
            .color(p.text_muted),
        );
        let mut choice = None;
        for (r, path, kind) in assets.iter().take(self.page_limit.max(24)) {
            let saved = r["downloaded"] == true;
            let file = path.rsplit('/').next().unwrap_or(path);
            let ext = file.rsplit('.').next().unwrap_or("").to_ascii_uppercase();
            let label = match kind {
                ResourceKind::Model => {
                    if in_3d {
                        "Add model"
                    } else {
                        "Open 3D"
                    }
                }
                ResourceKind::Visual => {
                    if in_3d {
                        "Add plane"
                    } else {
                        "Add image/media"
                    }
                }
                ResourceKind::Audio => "Add audio",
            };
            egui::Frame::new()
                .fill(p.panel)
                .stroke(egui::Stroke::new(1., p.border))
                .corner_radius(10)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(36.), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 8, p.surface);
                        widgets::paint_icon(
                            ui.painter(),
                            match kind {
                                ResourceKind::Model => Icon::Polygon,
                                ResourceKind::Visual => Icon::Media,
                                ResourceKind::Audio => Icon::Music,
                            },
                            rect.shrink(7.),
                            if saved { p.accent } else { p.text_muted },
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(file).strong().size(13.).color(p.text))
                                .on_hover_text(*path);
                            ui.label(
                                RichText::new(format!(
                                    "{ext} · {:.2} MB · {}",
                                    r["sizeBytes"].as_u64().unwrap_or_default() as f64 / 1_000_000.,
                                    if saved { "Saved" } else { "Available" }
                                ))
                                .size(11.)
                                .color(p.text_muted),
                            );
                        });
                    });
                    if path.contains("/previews/")
                        || (*kind == ResourceKind::Visual
                            && path.starts_with("worlds/")
                            && !path.contains("/textures/"))
                    {
                        ui.label(
                            RichText::new("Reference image, not a rig or 3D world")
                                .size(11.)
                                .color(p.text_muted),
                        );
                    }
                    let action = if saved { label } else { "Download & add" };
                    let fits = *kind == ResourceKind::Model
                        || r["sizeBytes"].as_u64().unwrap_or(u64::MAX)
                            <= crate::media::LIMIT as u64;
                    if !fits {
                        ui.label(
                            RichText::new("Exceeds the 20 MiB media import limit")
                                .size(11.)
                                .color(p.text_muted),
                        );
                    }
                    if ui
                        .add_enabled(
                            !busy && self.task.is_none() && fits,
                            egui::Button::new(RichText::new(action).color(if saved {
                                p.upload_fg
                            } else {
                                p.text
                            }))
                            .fill(if saved { p.upload_bg } else { p.surface })
                            .corner_radius(7)
                            .min_size(Vec2::new(110., 34.)),
                        )
                        .on_hover_text(*path)
                        .clicked()
                    {
                        choice = Some(Choice {
                            id: self.selected.as_ref().unwrap().0.clone(),
                            path: (*path).to_owned(),
                            kind: *kind,
                            downloaded: saved,
                        });
                    }
                });
            ui.add_space(6.);
        }
        if assets.len() > self.page_limit.max(24) && ui.button("Show more").clicked() {
            self.page_limit += 24;
        }
        if assets.is_empty() && self.task.is_none() {
            ui.label(
                RichText::new(
                    "No matching resources in this pack. Try another filter or clear Saved only.",
                )
                .size(12.)
                .color(p.text_muted),
            );
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_installed_indexed_packs_are_shown_and_filters_are_typed() {
        let rows = installed(&json!({"templates":[
            {"id":"a","status":"installed","installedHasAssets":true},
            {"id":"b","status":"update_available","installedHasAssets":true},
            {"id":"c","status":"available","installedHasAssets":true},
            {"id":"d","status":"installed","installedHasAssets":false}]}));
        assert_eq!(rows.len(), 2);
        assert!(Filter::Characters.includes("characters/a.glb", ResourceKind::Model));
        assert!(!Filter::Characters.includes("characters/previews/a.jpg", ResourceKind::Visual));
        assert!(Filter::Images.includes("worlds/textures/a.webp", ResourceKind::Visual));
        assert!(!Filter::Worlds.includes("worlds/a.jpg", ResourceKind::Visual));
        assert!(ResourceKind::from_path("scripts/no.py").is_none());
        assert!(ResourceKind::from_path("docs/guide.md").is_none());
    }
}
