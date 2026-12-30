//! Native panel for installed source effects and a real WGSL test editor.
use super::*;
use eframe::egui;
#[derive(Clone)]
struct Studio {
    manifest: String,
    shaders: BTreeMap<String, String>,
    selected: String,
    feedback: String,
    preview: Option<egui::TextureHandle>,
    before: Option<egui::TextureHandle>,
    original_id: Option<String>,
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
pub(crate) fn browser(ui: &mut egui::Ui, state: &mut crate::state::EditorState) {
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
    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Create effect").clicked() {
            studio = Some(starter());
        }
        if ui.button("Refresh").clicked() {
            invalidate();
        }
        #[cfg(target_os = "android")]
        {
            if ui.button("Choose effects folder").clicked() {
                if let Err(e) = crate::android::effects_choose_folder() {
                    state.status = Some(e)
                }
                invalidate();
            }
            if ui.button("Import .exoplugins").clicked() {
                if let Err(e) = start_import() {
                    state.status = Some(e)
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        if ui.button("Import .exoplugins").clicked() {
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
    });
    if let Ok(sources) = catalog_cached() {
        let cat_id = egui::Id::unique("custom-category-filter");
        let mut category = ui
            .ctx()
            .data(|d| d.get_temp::<String>(cat_id))
            .unwrap_or_default();
        if state.effect_browser_category.is_none() && !sources.is_empty() {
            egui::ComboBox::from_label("Custom category")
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
        ui.add_space(5.);
        ui.strong(format!("MY EFFECTS · {}", rows.len()));
        if rows.is_empty() {
            ui.small("Create or import editable WGSL effects.");
        }
        for source in rows {
            let m = &source.manifest;
            let key = format!("{PREFIX}{}", m.id);
            egui::Frame::group(ui.style())
                .corner_radius(8.)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(t) = m.thumbnail.as_ref().and_then(|t| source.files.get(t)) {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(72., 45.), egui::Sense::hover());
                            if ui.is_rect_visible(rect) {
                                let key =
                                    egui::Id::unique(("sdk-thumbnail", &m.id, m.version_code));
                                let handle = ui
                                    .ctx()
                                    .data(|d| d.get_temp::<egui::TextureHandle>(key))
                                    .or_else(|| {
                                        image::load_from_memory_with_format(
                                            t,
                                            image::ImageFormat::Png,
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
                                            ui.ctx().data_mut(|d| {
                                                d.insert_temp(key, tex.clone());
                                            });
                                            tex
                                        })
                                    });
                                if let Some(tex) = handle {
                                    ui.painter().image(
                                        tex.id(),
                                        rect,
                                        egui::Rect::from_min_max(
                                            egui::Pos2::ZERO,
                                            egui::pos2(1., 1.),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                }
                            }
                        }
                        ui.vertical(|ui| {
                            ui.strong(&m.name);
                            ui.small(format!("{} · v{} · {}", m.author, m.version, m.category));
                        });
                        if ui
                            .button(
                                if crate::inspector::effect_browser::favorite(state, &key, None) {
                                    "★"
                                } else {
                                    "☆"
                                },
                            )
                            .clicked()
                        {
                            crate::inspector::effect_browser::star(state, &key, "");
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Apply").clicked() {
                            state.status = Some(match apply_to_layer(state, &m.id) {
                                Ok(_) => {
                                    state.tab = crate::state::InspectorTab::Effects;
                                    format!("{} applied", m.name)
                                }
                                Err(e) => e,
                            });
                        }
                        if ui.button("Source").clicked() {
                            studio = Some(Studio::from_source(source.clone(), true));
                        }
                        #[cfg(target_os = "android")]
                        if ui.button("Export / Share").clicked() {
                            state.status = Some(
                                match package(&[source.clone()]).and_then(|b| {
                                    crate::android::effects_export(
                                        &b,
                                        &format!("{}.exoplugins", m.folder_name),
                                    )
                                }) {
                                    Ok(()) => "Choose where to save the effect package".into(),
                                    Err(e) => e,
                                },
                            );
                        }
                        #[cfg(not(target_os = "android"))]
                        if ui.button("Export").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(format!("{}.exoplugins", m.folder_name))
                                .save_file()
                            {
                                state.status = Some(
                                    match package(&[source.clone()]).and_then(|b| {
                                        std::fs::write(path, b).map_err(|e| e.to_string())
                                    }) {
                                        Ok(()) => "Effect package exported".into(),
                                        Err(e) => e,
                                    },
                                );
                            }
                        }
                    });
                });
        }
    } else {
        ui.small("Effects directory unavailable. Check storage permissions.");
    }
    if let Some(mut draft) = studio.take() {
        let mut opened = true;
        egui::Window::new("Effect Studio / WGSL").open(&mut opened).resizable(true).default_width(640.).show(ui.ctx(),|ui|{
            ui.small("Edit metadata and fragment source. Test renders real pixels; Save installs validated source.");
            ui.horizontal_wrapped(|ui|{
                if ui.button("Compile & preview").clicked(){
                    draft.preview=None;draft.before=None;
                    let start=std::time::Instant::now();
                    let result=draft.draft().and_then(|s|{let src=sample();let out=render(&s,&src,&s.manifest.instance(),13.,30.,1.)?;Ok((src,out))});
                    match result{Ok((before,out))=>{
                        let texture=|label,img:&RgbaImage|ui.ctx().load_texture(label,egui::ColorImage::from_rgba_premultiplied([img.width() as usize,img.height() as usize],img.as_raw()),egui::TextureOptions::LINEAR);
                        draft.preview=Some(texture("Effect test",&out));draft.before=Some(texture("Before",&before));draft.feedback=format!("Rendered in {:.1} ms",start.elapsed().as_secs_f64()*1000.);
                    },Err(e)=>draft.feedback=e}
                }
                if ui.button("Save effect").clicked(){draft.feedback=match draft.draft().and_then(|s|install(&[s],draft.original_id.is_some())){Ok(v)=>{draft.original_id=v.first().cloned();format!("Installed {}",v.join(", "))},Err(e)=>e};}
            });
            if draft.original_id.is_some(){ui.small("For updates, increment versionCode and preserve parameter IDs.");}
            ui.label(&draft.feedback);
            if let(Some(before),Some(after))=(&draft.before,&draft.preview){ui.horizontal(|ui|{let w=(ui.available_width()/2.-8.).max(60.);for (name,tex) in [("BEFORE",before),("AFTER",after)]{ui.vertical(|ui|{ui.small(name);ui.image((tex.id(),egui::vec2(w,w*0.625)));});}});}
            egui::ScrollArea::vertical().max_height(450.).show(ui,|ui|{
                ui.strong("effect.json");ui.add(egui::TextEdit::multiline(&mut draft.manifest).code_editor().desired_rows(12).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui|{for n in draft.shaders.keys(){ui.selectable_value(&mut draft.selected,n.clone(),n);}});
                if let Some(src)=draft.shaders.get_mut(&draft.selected){ui.add(egui::TextEdit::multiline(src).code_editor().desired_width(f32::INFINITY).desired_rows(10));}
            });
        });
        if opened {
            studio = Some(draft);
        }
    }
    ui.ctx().data_mut(|d| {
        if let Some(s) = studio {
            d.insert_temp(id, s);
        } else {
            d.remove::<Studio>(id);
        }
    });
    ui.separator();
}
