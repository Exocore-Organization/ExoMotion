//! Effect details and preset selection shared by the full-screen browser and sidebar.
mod trial;
use super::*;
use exomotion_shared::{
    effects::EffectDefinition,
    project::{Interpolation, Keyframe},
};
use serde_json::{json, Value};
pub(crate) use trial::Trial;

const STARS: &str = "exoalign.editor.favoritePresets";
pub(crate) fn favorite(s: &EditorState, key: &str, code: Option<&str>) -> bool {
    s.project
        .metadata
        .get(STARS)
        .and_then(Value::as_object)
        .and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .is_some_and(|a| match code {
            Some(c) => a.iter().any(|v| v == c),
            None => !a.is_empty(),
        })
}
pub(crate) fn star(s: &mut EditorState, key: &str, code: &str) {
    let mut map = s
        .project
        .metadata
        .get(STARS)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut a = map
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(i) = a.iter().position(|v| v == code) {
        a.remove(i);
    } else {
        a.push(code.into());
    }
    if a.is_empty() {
        map.remove(key);
    } else {
        map.insert(key.into(), a.into());
    }
    s.project.metadata.insert(STARS.into(), Value::Object(map));
    s.dirty = true;
}

#[derive(Clone, serde::Serialize)]
pub(crate) struct Preset {
    pub(crate) code: String,
    name: String,
    params: Value,
}
pub(crate) fn presets(d: &EffectDefinition, seconds: f32) -> Vec<Preset> {
    let mut list = vec![];
    let mut add = |code: &str, name: &str, params| {
        list.push(Preset {
            code: code.into(),
            name: name.into(),
            params,
        })
    };
    add("", "Standard Settings", json!({}));
    match d.key.as_str() {
        "brightnesscontrast" => add("BR", "Brighten", json!({"brightness":0.25,"contrast":0.0})),
        "flip" => {
            add(
                "FH",
                "Flip Horizontal",
                json!({"angle":0,"axis":0,"rotX":0,"rotY":180,"back":1}),
            );
            add(
                "FV",
                "Flip Vertical",
                json!({"angle":0,"axis":0,"rotY":0,"rotX":180,"back":1}),
            );
            let last = seconds.min(0.5);
            add(
                "TO",
                "Transition Out",
                json!({"angle":0,"axis":0,"rotX":0,"rotY":[[seconds-last,0],[seconds,90]]}),
            );
            add(
                "TI",
                "Transition In",
                json!({"angle":0,"axis":0,"rotX":0,"rotY":[[0,-90],[last,0]]}),
            );
        }
        _ => {}
    }
    if let Some(rows) = d.raw.get("presets").and_then(Value::as_array) {
        for (i, row) in rows.iter().enumerate() {
            if let Some(name) = row["name"].as_str() {
                add(&format!("{:02}", i + 1), name, row["params"].clone());
            }
        }
    }
    list
}

pub(crate) fn apply(s: &mut EditorState, key: &str, preset: &Preset) {
    let key = exomotion_shared::effects::resolve_key(key);
    let fps = s.fps();
    let Some(layer) = s.selected() else {
        return;
    };
    let last = ((layer.end_sec - layer.start_sec) * fps).round().max(1.) as u64 - 1;
    if let Some(e) = layer
        .effects
        .iter()
        .find(|e| crate::motion_effects::key(e) == key)
    {
        // Reopening Standard Settings must not destroy the user's existing keys.
        let id = e.id.clone();
        if !preset.code.is_empty() {
            s.record_history();
            let e = s
                .selected_mut()
                .unwrap()
                .effects
                .iter_mut()
                .find(|e| e.id == id)
                .unwrap();
            for k in preset.params.as_object().into_iter().flat_map(|p| p.keys()) {
                e.keyframes.remove(k);
            }
            s.dirty = true;
        }
        s.expanded_effect = Some(id);
    } else if !add_catalog_effect(s, key) {
        return;
    }
    let e = s
        .selected_mut()
        .unwrap()
        .effects
        .iter_mut()
        .find(|e| crate::motion_effects::key(e) == key)
        .unwrap();
    for (id, v) in preset.params.as_object().into_iter().flatten() {
        if let Some(rows) = v
            .as_array()
            .filter(|rows| rows.first().is_some_and(Value::is_array))
        {
            let mut keys = BTreeMap::new();
            for row in rows {
                let Some(t) = row[0].as_f64() else {
                    continue;
                };
                let frame = ((t * fps as f64).round() as u64).min(last);
                keys.insert(
                    frame,
                    Keyframe {
                        curve: None,
                        frame,
                        value: row[1].clone(),
                        interpolation: if row.get(2).is_some() {
                            Interpolation::Bezier
                        } else {
                            Interpolation::Linear
                        },
                    },
                );
            }
            if !keys.is_empty() {
                e.keyframes.insert(id.clone(), keys.into_values().collect());
            }
        } else {
            e.parameters.insert(id.clone(), v.clone());
        }
    }
    s.effect_detail = None;
    s.effect_guide = false;
    s.effect_browser_category = None;
    s.tab = InspectorTab::Effects;
}

fn description(d: &EffectDefinition) -> (&str, Vec<&str>) {
    match d.key.as_str(){
        "brightnesscontrast"=>("Adjusts the brightness or contrast of the layer.",vec!["Color","Color Grading","Raster"]),
        "bumpmap"=>("Uses a height map to model bumps or perturbations in the surface of the layer, then applies simulated lighting and shading.",vec!["Lighting","Raster","Texture"]),
        "flip"=>("Flips the layer in 3D along a specified axis.",vec!["3D","Lighting","Raster"]),
        _=>(&d.description,vec![effect_category_label(&d.category).unwrap_or(&d.category),if d.native{"Native"}else{"Raster"}])
    }
}

pub(super) fn sheet(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let Some(key) = s.effect_detail.clone() else {
        return;
    };
    let Some(def) = s.effect_catalog.as_ref().and_then(|c| c.get(&key)) else {
        s.effect_detail = None;
        return;
    };
    let p = theme::palette();
    let layer_secs = s.selected().map_or(1., |l| l.end_sec - l.start_sec);
    let issue = crate::motion_effects::project_problem(s, &key);
    let options = presets(def, layer_secs);
    let (desc, mut tags) = description(def);
    if issue.is_none() && exomotion_shared::effect_runtime::experimental(&key) {
        tags.insert(0, "Experimental");
    }
    let w = area.width();
    if w < 100. || area.height() < 110. {
        return;
    }
    let pad = (w * 0.045).clamp(10., 18.);
    let font = (w / 23.).clamp(12., 16.);
    let title = ui.painter().layout(
        def.name.clone(),
        theme::font_bold(font + 4.),
        Color32::WHITE,
        w - pad * 2.,
    );
    let desc = ui.painter().layout(
        desc.into(),
        theme::font_regular(font),
        Color32::WHITE,
        w - pad * 2.,
    );
    let row = (w * 0.2).clamp(54., 70.);
    let hero = (title.size().y + desc.size().y + 97.)
        .max(if options.len() > 2 {
            225.
        } else if key == "bumpmap" {
            288.
        } else {
            270.
        })
        .min((area.height() - row).max(48.));
    let rows = if s.effect_guide { 3 } else { options.len() };
    let top = (area.bottom() - hero - row * rows as f32).max(area.top());
    let sheet = Rect::from_min_max(Pos2::new(area.left(), top), area.max);
    let close_rect = Rect::from_min_max(area.min, sheet.right_top());
    let close = ui
        .interact(
            close_rect,
            ui.make_persistent_id("dismiss-effect"),
            Sense::click(),
        )
        .clicked()
        || ui.input(|i| i.key_pressed(egui::Key::Escape));
    ui.painter()
        .rect_filled(area, 0., Color32::from_black_alpha(36));
    ui.painter().rect_filled(sheet, 9., p.card);
    ui.interact(sheet, ui.make_persistent_id("effect-sheet"), Sense::click());
    let banner = Rect::from_min_size(sheet.min, Vec2::new(w, hero));
    let pack = crate::gallery::local::installed(ui.ctx());
    let has_tile = pack.as_ref().is_none_or(|pack| pack.contains(&key));
    if has_tile {
        crate::gallery::detail(ui, banner, &key);
    } else {
        ui.painter()
            .rect_filled(banner, 8., Color32::from_rgb(23, 27, 50));
    }
    let mut mesh = egui::Mesh::default();
    for (y, alpha) in [(banner.top(), 113), (banner.bottom(), 207)] {
        for x in [area.left(), area.right()] {
            mesh.colored_vertex(
                Pos2::new(x, y),
                Color32::from_rgba_unmultiplied(23, 27, 50, alpha),
            );
        }
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    if close {
        s.effect_detail = None;
        s.effect_guide = false;
        return;
    }
    let mut preview = None;
    if issue.is_none() && key != "textblips" {
        let try_rect = Rect::from_min_size(
            banner.min + Vec2::new(10., 6.),
            Vec2::new((w - 96.).clamp(20., 134.), 32.),
        );
        ui.painter()
            .rect_filled(try_rect, 8., Color32::from_black_alpha(178));
        ui.painter().text(
            try_rect.center(),
            Align2::CENTER_CENTER,
            if try_rect.width() < 110. {
                "Preview"
            } else {
                "Try on layer"
            },
            theme::font_semibold(13.),
            Color32::WHITE,
        );
        if ui
            .interact(try_rect, ui.make_persistent_id("try-layer"), Sense::click())
            .clicked()
        {
            preview = Some(0);
        }
    }
    let guide = Rect::from_min_size(sheet.right_top() - Vec2::X * 76., Vec2::new(76., 44.));
    ui.painter().text(
        guide.center(),
        Align2::CENTER_CENTER,
        if s.effect_guide { "Presets" } else { "Guide" },
        theme::font_bold(13.),
        Color32::WHITE,
    );
    if ui
        .interact(guide, ui.make_persistent_id("guide"), Sense::click())
        .clicked()
    {
        s.effect_guide = !s.effect_guide;
    }
    let mut cursor = banner.left_bottom() + Vec2::new(pad, -42.);
    for tag in tags.into_iter().filter(|_| hero >= 118.) {
        let text =
            ui.painter()
                .layout_no_wrap(tag.into(), theme::font_regular(11.), Color32::WHITE);
        let r = Rect::from_min_size(cursor, Vec2::new(text.size().x + 22., 22.));
        if r.right() > area.right() - 4. {
            break;
        }
        ui.painter().rect(
            r,
            11.,
            Color32::from_rgb(48, 53, 79),
            Stroke::new(1., Color32::from_black_alpha(186)),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(r.center() - text.size() * 0.5, text, Color32::WHITE);
        cursor.x = r.right() + 6.;
    }
    let at = banner.left_bottom() + Vec2::new(pad, -49. - desc.size().y);
    let pos = at - Vec2::Y * (title.size().y + 4.);
    if pos.y >= banner.top() + 40. {
        ui.painter().galley(pos, title, Color32::WHITE);
        ui.painter().galley(at, desc, Color32::WHITE);
    } else {
        ui.painter()
            .galley(banner.min + Vec2::new(pad, 46.), title, Color32::WHITE);
    }
    let list = Rect::from_min_max(banner.left_bottom(), area.max);
    let mut add = None;
    let mut toggle = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(list),|ui|{
        ui.set_clip_rect(list.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing=Vec2::ZERO;
        egui::ScrollArea::vertical().id_salt(("effect-presets",&key,s.effect_guide)).show(ui,|ui|{
            if let Some(reason)=issue{
                ui.add_space(9.);
                ui.horizontal_wrapped(|ui|{ui.add_space(8.);ui.strong(reason);});
                ui.add_space(8.);
                ui.label(&def.description);
                return;
            }
            if s.effect_guide{
                ui.add_space(10.);
                ui.vertical(|ui|{
                    ui.spacing_mut().item_spacing=Vec2::splat(7.);
                    ui.set_width(w-20.);
                    ui.label(&def.description);
                    ui.label("Choose a setting to apply it. Drag a ruler to adjust a value. Tap the diamond to animate the selected control.");
                    if key=="pyramid"{ui.label("Choose Orientation or Rotation, then swipe on the preview. Select an axis to edit it with the ruler.");}
                    for param in def.params.iter().filter(|p|!p.hidden){
                        ui.label(format!("{}   {}",param.label,param.default));
                    }
                });
                return;
            }
            for (i,opt) in options.iter().enumerate(){
                let (r,_)=ui.allocate_exact_size(Vec2::new(w,row),Sense::hover());
                let mut button=r;button.max.x-=48.;
                let star=Rect::from_min_max(button.right_top(),r.max);
                let can_preview = key != "textblips" && options.len() > 1 && r.width() >= 238.;
                let mut apply_rect = button;
                if can_preview { apply_rect.min.x += 54.; }
                let res=ui.interact(apply_rect,ui.make_persistent_id(("apply",i)),Sense::click());
                let liked=favorite(s,&key,Some(&opt.code));
                ui.painter().rect_filled(r,0.,if res.hovered(){p.accent_soft}else if i%2==0{p.surface_hover}else{p.card});
                ui.painter().hline(r.x_range(),r.top(),Stroke::new(1.,p.panel));
                ui.painter().vline(star.left(),star.shrink(10.).y_range(),Stroke::new(1.,p.panel));
                let mut art = format!("{key}@{}", opt.code);
                if pack.is_some() || (opt.code.is_empty() && !crate::gallery::has_art(&art)) {
                    art=key.clone();
                }
                let inset = if has_tile && crate::gallery::has_art(&art) {
                    let side = (r.height()-10.).clamp(24.,42.);
                    let rect = Rect::from_center_size(r.left_center()+Vec2::X*(side*0.5+7.),Vec2::splat(side));
                    crate::gallery::tile(ui,rect,&art,&def.category,false);
                    side+16.
                } else {
                    ui.painter().text(r.left_center()+Vec2::X*22.,Align2::CENTER_CENTER,"+",theme::font_regular(26.),p.text);
                    42.
                };
                if can_preview {
                    let thumb=Rect::from_min_max(r.min,apply_rect.left_bottom());
                    let icon=Rect::from_center_size(thumb.right_bottom()-Vec2::new(12.,14.),Vec2::splat(15.));
                    ui.painter().circle_filled(icon.center(),10.,Color32::from_black_alpha(192));
                    widgets::paint_icon(ui.painter(),Icon::Eye,icon,Color32::WHITE);
                    if ui.interact(thumb,ui.make_persistent_id(("try-preset",i)),Sense::click()).on_hover_text("Try on layer").clicked(){preview=Some(i);}
                }
                let mut origin=button.left_center()+Vec2::X*inset;
                if i>0{
                    ui.painter().text(origin-Vec2::Y*11.,Align2::LEFT_CENTER,format!("PRESET: {}",opt.code),theme::font_regular(10.),p.text);
                    origin.y+=8.;
                }
                let label=ui.painter().layout(opt.name.clone(),theme::font_bold(font+1.),p.text,(button.width()-inset-3.).max(1.));
                ui.painter().galley(origin-Vec2::Y*(label.size().y*0.5),label,p.text);
                widgets::paint_icon(ui.painter(),Icon::Star,Rect::from_center_size(star.center(),Vec2::splat(24.)),if liked{p.accent}else{p.text_muted});
                if ui.interact(star,ui.make_persistent_id(("star",i)),Sense::click()).on_hover_text("Favorite preset").clicked(){toggle=Some(i);}
                if res.clicked(){add=Some(i);}
            }
        });
    });
    if let Some(i) = preview {
        s.playing = false;
        s.effect_trial = Some(Trial::start(ui.ctx(), s, &key, options[i].clone()));
    }
    if let Some(i) = toggle {
        star(s, &key, &options[i].code);
    }
    if let Some(i) = add {
        apply(s, &key, &options[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exomotion_shared::project::{FrameRate, Project};

    #[test]
    fn fx_sheet_all_catalog_presets_and_flip_timing() {
        let mut p = Project::new(
            "fx",
            "Presets",
            360,
            640,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 120;
        let mut s = EditorState::new(p, None);
        s.add_layer(LayerKind::Shape, "Guide", "Ellipse", Color32::WHITE);
        s.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::WHITE);
        let keys: Vec<_> = s
            .effect_catalog
            .as_ref()
            .unwrap()
            .definitions
            .iter()
            .map(|d| d.key.clone())
            .collect();
        let mut total = 0;
        for key in keys {
            use exomotion_shared::effect_runtime::{stage, Stage};
            let layer = s.selected_mut().unwrap();
            layer.kind = match stage(&key) {
                Some(Stage::Transform) if matches!(key.as_str(), "facetrack" | "stabilizer") => {
                    layer.shape = "Video".into();
                    LayerKind::Media
                }
                Some(Stage::Text) => LayerKind::Text,
                Some(Stage::Raster) => LayerKind::Media,
                _ => LayerKind::Shape,
            };
            layer.stroke_enabled = true;
            if key == "fontweight" {
                layer.text_style.face = crate::text_tool::Face::Lora;
            }
            if stage(&key).is_none() {
                assert!(!add_catalog_effect(&mut s, &key));
                assert_eq!(
                    s.status.as_deref(),
                    crate::motion_effects::project_problem(&s, &key)
                );
                assert!(s.selected().unwrap().effects.is_empty());
                // Existing projects can still carry preset data for unavailable effects.
                assert!(crate::inspector::insert_effect_instance(&mut s, &key));
            }
            let def = s.effect_catalog.as_ref().unwrap().get(&key).unwrap();
            let options = presets(def, 4.);
            for option in &options {
                if !option.code.is_empty() {
                    let tile = format!("{key}@{}", option.code);
                    assert!(crate::gallery::has_art(&tile), "Missing preset tile {tile}");
                }
                let id = if key == "flip" {
                    "com.alightcreative.effects.flip3"
                } else {
                    &key
                };
                if key == "flip" && option.code == "FH" {
                    s.selected_mut().unwrap().effects[0]
                        .parameters
                        .insert("angle".into(), 53.into());
                }
                apply(&mut s, id, option);
                let stack = &s.selected().unwrap().effects;
                assert_eq!(stack.len(), 1, "{key}");
                assert_eq!(crate::motion_effects::key(&stack[0]), key);
                if key == "flip" && option.code == "FH" {
                    assert_eq!(stack[0].parameters["angle"], 0);
                }
                total += 1;
                if key == "flip" && matches!(option.code.as_str(), "TI" | "TO") {
                    let keys = &stack[0].keyframes["rotY"];
                    let range = if option.code == "TI" {
                        [0, 15]
                    } else {
                        [105, 119]
                    };
                    assert_eq!([keys[0].frame, keys[1].frame], range);
                    assert_eq!(stack[0].parameters["rotX"], 0);
                }
            }
            s.selected_mut().unwrap().effects.clear();
        }
        assert!(total >= 283);
    }
}
