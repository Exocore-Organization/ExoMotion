//! Native panel for installed source effects and a real WGSL test editor.
use super::syntax::{code_editor, CodeLanguage};
use super::*;
use crate::{theme, widgets};
use eframe::egui;
use widgets::Icon;
#[derive(Clone)]
struct Studio {
    manifest: String,
    shaders: BTreeMap<String, String>,
    selected: String,
    feedback: String,
    preview: Option<egui::TextureHandle>,
    before: Option<egui::TextureHandle>,
    original_id: Option<String>,
    tab: StudioTab,
    error: bool,
    dirty: bool,
    confirm_back: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    Details,
    Shader,
    Json,
}

impl Studio {
    fn from_source(s: Source, existing: bool) -> Self {
        let selected = s.manifest.passes[0].shader.clone();
        Self {
            manifest: serde_json::to_string_pretty(&s.manifest).unwrap_or_default(),
            shaders: s
                .files
                .iter()
                .filter(|(n, _)| n.ends_with(".wgsl"))
                .filter_map(|(n, b)| String::from_utf8(b.clone()).ok().map(|s| (n.clone(), s)))
                .collect(),
            selected,
            feedback: String::new(),
            preview: None,
            before: None,
            original_id: existing.then_some(s.manifest.id),
            tab: StudioTab::Details,
            error: false,
            dirty: !existing,
            confirm_back: false,
        }
    }
    fn draft(&self) -> Result<Source, String> {
        let mut files = BTreeMap::from([("effect.json".into(), self.manifest.as_bytes().to_vec())]);
        files.extend(
            self.shaders
                .iter()
                .map(|(n, s)| (n.clone(), s.as_bytes().to_vec())),
        );
        if let Some(id) = &self.original_id {
            if let Ok(source) = lookup_cached(id) {
                if let Some(t) = source.manifest.thumbnail {
                    if let Some(b) = source.files.get(&t) {
                        files.insert(t, b.clone());
                    }
                }
            }
        }
        let s = decode(files)?;
        if self
            .original_id
            .as_ref()
            .is_some_and(|id| id != &s.manifest.id)
        {
            return Err("Keep the permanent effect ID when updating".into());
        }
        Ok(s)
    }
}
fn starter() -> Studio {
    let manifest = include_str!("../../../ExoMotion/effects/rgb_split/effect.json");
    let shader = include_str!("../../../ExoMotion/effects/rgb_split/shader.wgsl");
    let mut s = Studio::from_source(
        decode(BTreeMap::from([
            ("effect.json".into(), manifest.as_bytes().to_vec()),
            ("shader.wgsl".into(), shader.as_bytes().to_vec()),
        ]))
        .expect("SDK starter"),
        false,
    );
    let mut m: Value = serde_json::from_str(&s.manifest).unwrap();
    let unique = crate::state::unique_id("fx").replace('-', "_");
    m["id"] = json!(format!("local.exomotion.{unique}"));
    m["folderName"] = json!(unique);
    m["name"] = json!("My RGB Split");
    m["author"] = json!("Local creator");
    m["createdBy"] = json!("user");
    s.manifest = serde_json::to_string_pretty(&m).unwrap();
    s.tab = StudioTab::Shader;
    s
}
fn mapped(cat: &str) -> &str {
    match cat {
        "color" => "color_light",
        "drawing" => "drawing_edge",
        "distort" => "distortion_warp",
        "move" => "move_transform",
        "key" => "matte_mask_key",
        "opacity" => "opacity_visibility",
        "3d" => "perspective_3d",
        _ => cat,
    }
}

#[cfg(target_os = "android")]
static IMPORT: std::sync::Mutex<Option<std::sync::mpsc::Receiver<Result<Vec<String>, String>>>> =
    std::sync::Mutex::new(None);
#[cfg(target_os = "android")]
fn start_import() -> Result<(), String> {
    let mut slot = IMPORT.lock().map_err(|_| "Import worker unavailable")?;
    if slot.is_some() {
        return Err("Finish current import first".into());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("effect-import".into())
        .spawn(move || {
            let result = (|| -> Result<Vec<String>, String> {
                let files = crate::android::pick("effects", false)?;
                let Some(file) = files.first() else {
                    return Err("Import cancelled".into());
                };
                if std::fs::metadata(&file.path)
                    .map_err(|e| e.to_string())?
                    .len()
                    > 16 * 1024 * 1024
                {
                    return Err("Package too large".into());
                }
                let bytes = std::fs::read(&file.path).map_err(|e| e.to_string())?;
                install(&unpack(&bytes)?, false)
            })();
            let _ = tx.send(result);
            crate::server::repaint_window();
        })
        .map_err(|e| e.to_string())?;
    *slot = Some(rx);
    Ok(())
}
// Keep navigation and thumbnails in the native theme, without an additional UI runtime.
fn panel_button(ui: &mut egui::Ui, title: &str, active: bool, width: f32) -> egui::Response {
    let p = theme::palette();
    let color = if active { p.accent } else { p.text_muted };
    ui.add_sized(
        [width.max(1.), 34.],
        egui::Button::new(egui::RichText::new(title).color(color).size(12.).strong())
            .fill(if active {
                p.accent.gamma_multiply(0.13)
            } else {
                p.effect_surface
            })
            .stroke(egui::Stroke::new(
                1.,
                if active {
                    p.accent.gamma_multiply(0.65)
                } else {
                    p.effect_border
                },
            ))
            .corner_radius(7.)
            .truncate(),
    )
}
fn action_button(ui: &mut egui::Ui, title: &str, primary: bool, width: f32) -> egui::Response {
    let p = theme::palette();
    ui.add_sized(
        [width.max(1.), 40.],
        egui::Button::new(
            egui::RichText::new(title)
                .size(12.)
                .strong()
                .color(if primary { p.accent_text } else { p.text }),
        )
        .fill(if primary { p.accent } else { p.effect_surface })
        .stroke(egui::Stroke::new(
            1.,
            if primary { p.accent } else { p.effect_border },
        ))
        .corner_radius(8.)
        .truncate(),
    )
}
#[cfg(target_os = "android")]
fn request_storage(ui: &egui::Ui, state: &mut crate::state::EditorState) {
    if let Err(e) = crate::android::effects_ensure_access() {
        state.status = Some(e);
    }
    invalidate();
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(2));
}
fn card_frame() -> egui::Frame {
    let p = theme::palette();
    egui::Frame::NONE
        .fill(p.effect_card)
        .stroke(egui::Stroke::new(1., p.effect_border))
        .corner_radius(9.)
        .inner_margin(8.)
}
fn heading(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    let p = theme::palette();
    ui.label(egui::RichText::new(title).size(15.).strong().color(p.text));
    ui.label(
        egui::RichText::new(subtitle)
            .size(11.)
            .color(p.effect_text_muted),
    );
}
fn thumbnail(ui: &mut egui::Ui, source: &Source, rect: egui::Rect) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let m = &source.manifest;
    let p = theme::palette();
    ui.painter().rect_filled(rect, 5., p.effect_surface);
    let Some(bytes) = m.thumbnail.as_ref().and_then(|t| source.files.get(t)) else {
        widgets::paint_icon(
            ui.painter(),
            Icon::Effects,
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(26.)),
            p.text_muted,
        );
        return;
    };
    let key = egui::Id::unique(("sdk-thumbnail", &m.id));
    let handle = ui
        .ctx()
        .data(|d| d.get_temp::<(u32, egui::TextureHandle)>(key))
        .filter(|(version, _)| *version == m.version_code)
        .map(|(_, texture)| texture)
        .or_else(|| {
            image::load_from_memory_with_format(
                bytes,
                thumbnail_format(m.thumbnail.as_deref().unwrap_or(""))
                    .unwrap_or(image::ImageFormat::WebP),
            )
            .ok()
            .map(|im| {
                let px = im.thumbnail(160, 100).to_rgba8();
                let tex = ui.ctx().load_texture(
                    "Custom effect thumbnail",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [px.width() as usize, px.height() as usize],
                        px.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                );
                ui.ctx().data_mut(|d| d.insert_temp(key, tex.clone()));
                tex
            })
        });
    if let Some(tex) = handle {
        // Fit rather than stretch the supplied artwork.
        let scale =
            (rect.width() / tex.resolution_vec2().x).min(rect.height() / tex.resolution_vec2().y);
        let fitted = egui::Rect::from_center_size(rect.center(), tex.resolution_vec2() * scale);
        ui.painter().image(
            tex.id(),
            fitted,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum LibraryView {
    #[default]
    All,
    Mine,
    BuiltIn,
}
fn columns(width: f32) -> usize {
    if width < 245. {
        1
    } else {
        ((width + 8.) / 152.).floor().clamp(2., 4.) as usize
    }
}
fn category_name(id: &str) -> &str {
    CATEGORIES
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, n)| *n)
        .unwrap_or("Other")
}

pub(crate) fn browser(ui: &mut egui::Ui, state: &mut crate::state::EditorState) -> bool {
    #[cfg(target_os = "android")]
    if let Ok(mut slot) = IMPORT.lock() {
        if let Some(rx) = slot.as_ref() {
            if let Ok(result) = rx.try_recv() {
                state.status = Some(match result {
                    Ok(ids) => format!("Installed {} effects", ids.len()),
                    Err(e) => e,
                });
                *slot = None;
            }
        }
    }
    let id = egui::Id::unique("custom-fx-studio");
    let mut studio = ui.ctx().data(|d| d.get_temp::<Studio>(id));
    let view_id = egui::Id::unique("fx-library-view");
    let mut view = ui
        .ctx()
        .data(|d| d.get_temp::<LibraryView>(view_id))
        .unwrap_or_default();
    if state.effect_browser_category.is_none() {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
            for (v, label) in [
                (LibraryView::All, "All"),
                (LibraryView::Mine, "My effects"),
                (LibraryView::BuiltIn, "Built-in"),
            ] {
                if panel_button(ui, label, view == v, w).clicked() {
                    view = v;
                }
            }
        });
    } else if view == LibraryView::Mine {
        view = LibraryView::All;
    }
    ui.ctx().data_mut(|d| d.insert_temp(view_id, view));
    let show_custom = view != LibraryView::BuiltIn;
    if show_custom {
        ui.add_space(6.);
        let show_actions = view == LibraryView::Mine
            || (state.effect_browser_category.is_none()
                && state.effect_search.trim().is_empty()
                && !state.effect_favorites_only);
        if show_actions {
            ui.horizontal(|ui| {
                let width =
                    ((ui.available_width() - 42. - 2. * ui.spacing().item_spacing.x) / 2.).max(40.);
                if action_button(ui, "+ Create", true, width).clicked() {
                    studio = Some(starter());
                    ui.ctx().request_repaint();
                }
                #[cfg(target_os = "android")]
                if action_button(ui, "Import", false, width).clicked() {
                    match catalog_cached() {
                        Ok(_) => {
                            if let Err(e) = start_import() {
                                state.status = Some(e);
                            }
                        }
                        Err(e) if e.contains("EFFECTS_ACCESS_REQUIRED") => {
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::unique("effects-pending-import"),
                                    std::time::Instant::now(),
                                )
                            });
                            request_storage(ui, state);
                        }
                        Err(e) => state.status = Some(e),
                    }
                }
                #[cfg(not(target_os = "android"))]
                if action_button(ui, "Import", false, width).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("ExoMotion effects", &["exoplugins", "zip"])
                        .pick_file()
                    {
                        state.status = Some(
                            match std::fs::metadata(&path)
                                .map_err(|e| e.to_string())
                                .and_then(|m| {
                                    if m.len() > 16 * 1024 * 1024 {
                                        Err("Archive too large".into())
                                    } else {
                                        std::fs::read(path).map_err(|e| e.to_string())
                                    }
                                })
                                .and_then(|b| unpack(&b))
                                .and_then(|s| install(&s, false))
                            {
                                Ok(ids) => format!("Installed {} custom effects", ids.len()),
                                Err(e) => e,
                            },
                        );
                    }
                }
                if widgets::icon_button(ui, Icon::Loop, false, "Refresh installed effects")
                    .clicked()
                {
                    invalidate();
                }
            });
        }
        let catalog = catalog_cached();
        #[cfg(target_os = "android")]
        if catalog.is_ok()
            && ui
                .ctx()
                .data(|d| {
                    d.get_temp::<std::time::Instant>(egui::Id::unique("effects-pending-import"))
                })
                .is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(120))
        {
            ui.ctx().data_mut(|d| {
                d.remove::<std::time::Instant>(egui::Id::unique("effects-pending-import"))
            });
            if let Err(e) = start_import() {
                state.status = Some(e);
            }
        }
        if let Ok(sources) = catalog {
            let cat_id = egui::Id::unique("custom-category-filter");
            let mut category = ui
                .ctx()
                .data(|d| d.get_temp::<String>(cat_id))
                .unwrap_or_default();
            if view == LibraryView::Mine
                && state.effect_browser_category.is_none()
                && !sources.is_empty()
            {
                egui::ComboBox::from_id_salt("custom_category")
                    .width(ui.available_width().min(170.))
                    .selected_text(
                        CATEGORIES
                            .iter()
                            .find(|(id, _)| *id == category)
                            .map(|(_, name)| *name)
                            .unwrap_or("All custom effects"),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut category, String::new(), "All custom effects");
                        for (id, name) in CATEGORIES {
                            ui.selectable_value(&mut category, id.to_string(), *name);
                        }
                    });
                ui.ctx().data_mut(|d| {
                    d.insert_temp(cat_id, category.clone());
                });
            }
            let query = state.effect_search.trim().to_ascii_lowercase();
            let rows = sources
                .into_iter()
                .filter(|s| {
                    let m = &s.manifest;
                    state
                        .effect_browser_category
                        .as_deref()
                        .is_none_or(|c| mapped(c) == m.category)
                        && (state.effect_browser_category.is_some()
                            || view != LibraryView::Mine
                            || category.is_empty()
                            || category == m.category)
                        && (!state.effect_favorites_only
                            || crate::inspector::effect_browser::favorite(
                                state,
                                &format!("{PREFIX}{}", m.id),
                                None,
                            ))
                        && (query.is_empty()
                            || format!("{} {} {} {}", m.name, m.author, m.id, m.description)
                                .to_ascii_lowercase()
                                .contains(&query))
                })
                .collect::<Vec<_>>();
            ui.add_space(8.);
            let total = rows.len();
            let overview = view == LibraryView::All
                && query.is_empty()
                && state.effect_browser_category.is_none()
                && !state.effect_favorites_only;
            let visible = if overview {
                total.min(columns(ui.available_width()))
            } else {
                total
            };
            if total > 0 || overview || view == LibraryView::Mine {
                heading(
                    ui,
                    "My effects",
                    &format!(
                        "{total} {} · Editable WGSL",
                        if query.is_empty()
                            && category.is_empty()
                            && !state.effect_favorites_only
                            && state.effect_browser_category.is_none()
                        {
                            "installed"
                        } else {
                            "matching"
                        }
                    ),
                );
                if rows.is_empty() {
                    card_frame().show(ui, |ui| {
                        ui.label(if query.is_empty() {
                            "Your custom effects appear here."
                        } else {
                            "No custom effects match."
                        });
                        ui.small("Create a shader or import an .exoplugins package.");
                    });
                }
            }
            let cols = columns(ui.available_width());
            let spacing = 8.;
            let width =
                ((ui.available_width() - (cols - 1) as f32 * spacing) / cols as f32).max(1.);
            for chunk in rows[..visible].chunks(cols) {
                ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x=spacing;
                for source in chunk {
                    let m=&source.manifest;
                    let key=format!("{PREFIX}{}",m.id);
                    ui.push_id(&m.id, |ui| {
                        ui.allocate_ui_with_layout(egui::vec2(width, 0.), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_max_width(width);
                            card_frame().show(ui, |ui| {
                                let inner=(width-18.).max(1.);
                                ui.set_width(inner);
                                let h=(inner*0.625).clamp(52.,102.);
                                let (rect, res)=ui.allocate_exact_size(egui::vec2(inner,h),egui::Sense::click());
                                thumbnail(ui,source,rect);
                                if res.clicked() { studio=Some(Studio::from_source(source.clone(),true)); }
                                res.on_hover_text(&m.description);
                                ui.add_space(3.);
                                ui.add(egui::Label::new(egui::RichText::new(&m.name).size(12.).strong()).truncate()).on_hover_text(&m.name);
                                ui.add(egui::Label::new(egui::RichText::new(format!("{} · v{}",category_name(&m.category),m.version)).size(10.).color(theme::palette().effect_text_muted)).truncate());
                                ui.add(egui::Label::new(egui::RichText::new(&m.author).size(10.).color(theme::palette().text_muted)).truncate()).on_hover_text(&m.author);
                                ui.horizontal(|ui| {
                                    let starred=crate::inspector::effect_browser::favorite(state,&key,None);
                                    let w=(ui.available_width()-36.-ui.spacing().item_spacing.x).max(1.);
                                    if panel_button(ui,"Apply",true,w).clicked(){
                                        state.status=Some(match apply_to_layer(state,&m.id){
                                            Ok(_)=>{state.tab=crate::state::InspectorTab::Effects;format!("{} applied",m.name)},Err(e)=>e,
                                        });
                                    }
                                    if widgets::icon_button(ui, Icon::Star, starred, "Favorite").clicked(){
                                        crate::inspector::effect_browser::star(state,&key,"");
                                    }
                                });
                                ui.horizontal(|ui| {
                                    let w=(ui.available_width()-ui.spacing().item_spacing.x)/2.;
                                    if ui.add_sized([w,30.],egui::Button::new("Edit")).clicked(){studio=Some(Studio::from_source(source.clone(),true));}
                                    if ui.add_sized([w,30.],egui::Button::new("Share")).clicked(){
                                        #[cfg(target_os="android")]
                                        {state.status=Some(match package(&[source.clone()]).and_then(|b|crate::android::effects_export(&b,&format!("{}.exoplugins",m.folder_name))){
                                            Ok(())=>"Choose where to save the effect package".into(),Err(e)=>e,
                                        });}
                                        #[cfg(not(target_os="android"))]
                                        if let Some(path)=rfd::FileDialog::new().set_file_name(format!("{}.exoplugins",m.folder_name)).save_file(){
                                            state.status=Some(match package(&[source.clone()]).and_then(|b|std::fs::write(path,b).map_err(|e|e.to_string())){
                                                Ok(())=>"Effect package exported".into(),Err(e)=>e,
                                            });
                                        }
                                    }
                                });
                            });
                        });
                    });
                }
            });
                ui.add_space(6.);
            }
            if visible < total
                && panel_button(
                    ui,
                    &format!("View all {total} custom effects"),
                    false,
                    ui.available_width(),
                )
                .clicked()
            {
                view = LibraryView::Mine;
                ui.ctx().data_mut(|d| d.insert_temp(view_id, view));
            }
        } else if let Err(error) = catalog {
            #[cfg(target_os = "android")]
            if error.contains("EFFECTS_ACCESS_REQUIRED") {
                let requested = egui::Id::unique("effects-storage-requested");
                let already = ui
                    .ctx()
                    .data(|d| d.get_temp::<bool>(requested))
                    .unwrap_or(false);
                if show_actions && !already {
                    ui.ctx().data_mut(|d| d.insert_temp(requested, true));
                    request_storage(ui, state);
                }
                card_frame().show(ui,|ui|{
                    ui.label(egui::RichText::new("Enable custom effects").strong());
                    ui.small("One-time storage access. Missing ExoMotion/effects folders are created automatically.");
                    if action_button(ui,"Allow storage",true,ui.available_width()).clicked(){request_storage(ui,state);}
                });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(2));
            } else {
                ui.small(error);
            }
            #[cfg(not(target_os = "android"))]
            ui.small(error);
        }
    }
    if view != LibraryView::Mine {
        ui.add_space(10.);
        ui.separator();
        ui.add_space(6.);
    }
    ui.ctx().data_mut(|d| {
        if let Some(s) = studio {
            d.insert_temp(id, s);
        } else {
            d.remove::<Studio>(id);
        }
    });
    view != LibraryView::Mine
}
/// Full native workspace; browser state remains underneath, but is not rendered.
pub(crate) fn studio_workspace(root: &mut egui::Ui, state: &mut crate::state::EditorState) -> bool {
    let ctx = root.ctx().clone();
    let id = egui::Id::unique("custom-fx-studio");
    let Some(mut draft) = ctx.data(|d| d.get_temp::<Studio>(id)) else {
        return false;
    };
    state.playing = false;
    let p = theme::palette();
    let mut close = false;
    let system_back = ctx
        .input(|i| i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape))
        && !egui::Popup::is_any_open(&ctx);
    let mut wants_back = system_back;
    egui::Panel::top("fx-studio-header")
        .default_size(54.)
        .size_range(54.0..=54.0)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(p.effect_header)
                .inner_margin(egui::Margin::symmetric(10, 7)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                if widgets::icon_button(ui, Icon::ArrowLeft, false, "Back to Effect Browser")
                    .clicked()
                {
                    wants_back = true;
                }
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Effect Studio")
                            .size(17.)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(if draft.dirty {
                            "Unsaved source"
                        } else {
                            "Editable source"
                        })
                        .size(10.)
                        .color(p.text_muted),
                    );
                });
            });
        });
    if wants_back {
        ctx.memory_mut(|m| m.stop_text_input());
        if draft.dirty {
            draft.confirm_back = true;
        } else {
            close = true;
        }
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.effect_panel)).show(root,|ui|{
      egui::ScrollArea::vertical().id_salt("studio-workspace").auto_shrink([false,false]).show(ui,|ui|{
        let pad=if ui.available_width()<500.{10.}else{22.};
        ui.add_space(7.);
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(pad as i8, 8)).show(ui,|ui|{
          if draft.confirm_back {
            card_frame().show(ui,|ui|{
              ui.colored_label(p.danger,"Discard unsaved source changes?");
              ui.horizontal(|ui|{
                if ui.button("Keep editing").clicked(){draft.confirm_back=false;}
                if ui.button("Discard & back").clicked(){close=true;}
              });
            });
          }
                let name=serde_json::from_str::<Manifest>(&draft.manifest).ok().map(|m|m.name)
                    .unwrap_or_else(||"Untitled effect".into());
                heading(ui,&name,if draft.original_id.is_some(){"EDIT INSTALLED EFFECT · WGSL"}else{"NEW EFFECT · WGSL"});
                ui.add_space(6.);
                card_frame().show(ui, |ui| {
                    ui.set_width((ui.available_width()-2.).max(1.));
                    ui.horizontal(|ui|{
                        ui.label(egui::RichText::new("PREVIEW").size(11.).strong().color(p.text_muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                            ui.label(egui::RichText::new("320 × 200").size(10.).color(p.text_muted));
                        });
                    });
                    if let (Some(before),Some(after))=(&draft.before,&draft.preview){
                        ui.horizontal_top(|ui|{
                            let w=((ui.available_width()-ui.spacing().item_spacing.x)/2.).min(240.).max(40.);
                            let spare=(ui.available_width()-w*2.-ui.spacing().item_spacing.x).max(0.);
                            if spare>2. {ui.add_space(spare/2.);}
                            for (label,tex) in [("Original",before),("Effect",after)] {
                                ui.vertical(|ui| {
                                    ui.set_width(w);
                                    ui.image((tex.id(),egui::vec2(w,w*0.625)));
                                    ui.label(egui::RichText::new(label).size(11.).color(p.text_muted));
                                });
                            }
                        });
                    } else {
                        let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),66.),egui::Sense::hover());
                        ui.painter().rect_filled(r,6.,p.effect_surface);
                        ui.painter().text(r.center(),egui::Align2::CENTER_CENTER,"Compile to render a real preview",egui::FontId::proportional(11.),p.text_muted);
                    }
                    ui.add_space(4.);
                    ui.horizontal(|ui|{
                        let w=(ui.available_width()-ui.spacing().item_spacing.x)/2.;
                        if action_button(ui,"Compile & preview",false,w).clicked(){
                            draft.preview=None;draft.before=None;
                            let start=std::time::Instant::now();
                            let result=draft.draft().and_then(|s|{let src=sample();let out=render(&s,&src,&s.manifest.instance(),13.,30.,1.)?;Ok((src,out))});
                            match result {
                                Ok((before,out))=>{
                                    let texture=|label,img:&RgbaImage|ui.ctx().load_texture(label,egui::ColorImage::from_rgba_premultiplied([img.width() as usize,img.height() as usize],img.as_raw()),egui::TextureOptions::LINEAR);
                                    draft.preview=Some(texture("Effect test",&out));
                                    draft.before=Some(texture("Before",&before));
                                    draft.feedback=format!("Rendered in {:.1} ms",start.elapsed().as_secs_f64()*1000.);
                                    draft.error=false;
                                },
                                Err(e)=> {draft.feedback=e;draft.error=true;}
                            }
                        }
                        if action_button(ui,"Save effect",true,w).clicked(){
                            match draft.draft().and_then(|s|install(&[s],draft.original_id.is_some())){
                                Ok(v)=>{draft.original_id=v.first().cloned();draft.feedback=format!("Installed {}",v.join(", "));draft.error=false;draft.dirty=false;draft.confirm_back=false;},
                                Err(e)=>{
                                    #[cfg(target_os="android")]
                                    if e.contains("EFFECTS_ACCESS_REQUIRED"){request_storage(ui,state);}
                                    draft.feedback=if e.contains("EFFECTS_ACCESS_REQUIRED"){"Allow storage once, then Save effect again. Your draft is preserved.".into()}else{e};draft.error=true;
                                }
                            }
                        }
                    });
                    if !draft.feedback.is_empty(){
                        ui.add(egui::Label::new(egui::RichText::new(&draft.feedback).size(11.).color(if draft.error{p.danger}else{p.accent})).wrap());
                    }
                });
                ui.add_space(8.);
                ui.horizontal(|ui|{
                    let w=(ui.available_width()-2.*ui.spacing().item_spacing.x)/3.;
                    for (t,label) in [(StudioTab::Details,"Controls"),(StudioTab::Shader,"Shader"),(StudioTab::Json,"Metadata")]{
                        if panel_button(ui,label,draft.tab==t,w).clicked(){draft.tab=t;}
                    }
                });
                ui.add_space(5.);
                let mut changed=false;
                card_frame().show(ui,|ui|{
                    match draft.tab {
                        StudioTab::Details => {
                            if let Ok(mut m)=serde_json::from_str::<Manifest>(&draft.manifest){
                                heading(ui,"Effect details","Name, category and initial parameters");
                                ui.label("Name");changed|=ui.text_edit_singleline(&mut m.name).changed();
                                ui.label("Author");changed|=ui.text_edit_singleline(&mut m.author).changed();
                                ui.label("Category");
                                let old=m.category.clone();
                                egui::ComboBox::from_id_salt("studio-category").width(ui.available_width().min(220.))
                                    .selected_text(category_name(&m.category)).show_ui(ui,|ui|{
                                        for(id,n) in CATEGORIES{ui.selectable_value(&mut m.category,id.to_string(),*n);}
                                    });
                                changed|=old!=m.category;
                                if draft.original_id.is_some(){
                                    ui.label("Version");
                                    changed|=ui.text_edit_singleline(&mut m.version).changed();
                                    ui.horizontal(|ui|{
                                        ui.label("Version code");
                                        changed|=ui.add(egui::DragValue::new(&mut m.version_code).range(1..=u32::MAX)).changed();
                                    });
                                    ui.small("Increase version code when upgrading. Keep permanent parameter IDs.");
                                }
                                ui.separator();
                                heading(ui,"Initial values","Used when applying a new instance");
                                for p in &m.parameters {
                                    if matches!(p.kind.as_str(),"float"|"angle"|"percentage"){
                                        let mut n=m.new_instance_values.get(&p.id).unwrap_or(&p.default).as_f64().unwrap_or(0.)as f32;
                                        ui.label(&p.name);
                                        if ui.add(egui::Slider::new(&mut n,p.min..=p.max).step_by(p.step as f64)).changed(){m.new_instance_values.insert(p.id.clone(),json!(n));changed=true;}
                                    }
                                }
                                if changed {draft.manifest=serde_json::to_string_pretty(&m).unwrap_or_else(|_|draft.manifest.clone());}
                            } else {
                                ui.colored_label(p.danger,"Invalid JSON. Fix Metadata before editing controls.");
                            }
                        },
                        StudioTab::Shader=>{
                            heading(ui,"Shader source","Native GPU fragment program");
                            ui.horizontal_wrapped(|ui|{for n in draft.shaders.keys(){ui.selectable_value(&mut draft.selected,n.clone(),n);}});
                            if let Some(src)=draft.shaders.get_mut(&draft.selected){
                                changed |= code_editor(ui, src, CodeLanguage::Wgsl);
                            }
                        },
                        StudioTab::Json=>{
                            heading(ui,"effect.json","Stable SDK metadata and parameters");
                            changed|=ui.add(egui::TextEdit::multiline(&mut draft.manifest).code_editor().desired_rows(10).desired_width(f32::INFINITY)).changed();
                        }
                    }
                });
                if changed {
                    // Do not display an out-of-date successful preview after an edit.
                    draft.preview=None; draft.before=None; draft.error=false; draft.dirty=true;
                    draft.feedback="Source changed. Compile to refresh the preview.".into();
                }

          ui.add_space(20.);
        });
      });
    });
    ctx.data_mut(|d| {
        if close {
            d.remove::<Studio>(id);
        } else {
            d.insert_temp(id, draft);
        }
    });
    if close {
        ctx.request_repaint();
    }
    true
}
#[cfg(test)]
pub(crate) fn captured_library(ctx: &egui::Context, mine: bool) {
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::unique("fx-library-view"),
            if mine {
                LibraryView::Mine
            } else {
                LibraryView::All
            },
        )
    });
}
#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn responsive_effect_grid_fits_available_width() {
        for w in [180., 250., 280., 320., 420., 640., 1000.] {
            let c = columns(w);
            let card = (w - (c - 1) as f32 * 8.) / c as f32;
            assert!(card >= 115.);
            assert!(card * c as f32 + (c - 1) as f32 * 8. <= w + 0.01);
        }
        assert_eq!(columns(320.), 2);
        assert_eq!(columns(200.), 1);
    }
}
#[cfg(test)]
pub(crate) fn captured_studio(ctx: &egui::Context, source: Source) {
    let start = std::time::Instant::now();
    let src = sample();
    let out = render(&source, &src, &source.manifest.instance(), 13., 30., 1.).unwrap();
    let mut draft = Studio::from_source(source, true);
    let texture = |label, img: &RgbaImage| {
        ctx.load_texture(
            label,
            egui::ColorImage::from_rgba_premultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        )
    };
    draft.tab = StudioTab::Shader;
    draft.preview = Some(texture("SDK compiled", &out));
    draft.before = Some(texture("SDK before", &src));
    draft.feedback = format!(
        "Compiled · rendered in {:.1} ms",
        start.elapsed().as_secs_f64() * 1000.
    );
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique("custom-fx-studio"), draft);
    });
}
