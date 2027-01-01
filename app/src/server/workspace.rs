//! MCP operations that use the same selection, timeline, effects and export logic as the UI.
mod shots;
use super::*;
use crate::inspector::effect_browser as browser;
use crate::state::{EditorState, Layer, LayerAlignment};
use base64::{engine::general_purpose::STANDARD, Engine};
use exomotion_shared::project::{Effect, Keyframe};

fn parse<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn summary(p: &Project) -> Value {
    json!({"id":p.id,"title":p.title,"width":p.width,"height":p.height,"frame_rate":p.frame_rate,"duration_frames":p.duration_frames,"frame":p.metadata.get(PLAYHEAD_KEY).and_then(Value::as_u64).unwrap_or(0)})
}
fn tree(layers: &[Layer]) -> Vec<Value> {
    layers.iter().map(|l|json!({"id":l.id,"name":l.name,"kind":l.kind,"visible":l.visible,"start_sec":l.start_sec,"end_sec":l.end_sec,"parent_id":l.binding.as_ref().and_then(|b|b.parent_id.as_ref()),"children":tree(&l.children),"effects":l.effects.iter().map(|e|json!({"id":e.id,"key":crate::motion_effects::key(e),"enabled":e.enabled})).collect::<Vec<_>>() })).collect()
}
fn camera(s: &EditorState) -> Value {
    json!({"fov":s.fov,"camera_distance":s.camera_distance,"focus_blur":s.focus_blur,"focus_distance":s.focus_distance,"depth_of_field":s.depth_of_field,"blur_strength":s.blur_strength,"fog":s.fog,"fog_settings":s.fog_settings})
}

pub(super) fn embedded_only(p: &Project) -> Result<(), String> {
    fn check(v: &Value) -> bool {
        match v {
            Value::Array(a) => a.iter().all(check),
            Value::Object(o) => o.iter().all(|(k, v)| match k.as_str() {
                "source" | "fill_media_source" => {
                    v.is_null()
                        || v.as_str().is_some_and(|s| {
                            s.starts_with("data:image/")
                                || (k == "source" && crate::media::embedded(s))
                                || (k == "fill_media_source" && s.starts_with("builtin:"))
                        })
                }
                _ => check(v),
            }),
            _ => true,
        }
    }
    if p.media.iter().any(|m| match m.kind {
        exomotion_shared::project::MediaKind::Video => {
            !crate::media::embedded(&m.uri) && !m.uri.starts_with("data:image/")
        }
        exomotion_shared::project::MediaKind::Audio => !crate::audio::embedded(&m.uri),
        exomotion_shared::project::MediaKind::Generated
            if m.uri.starts_with("generated://") || m.uri.starts_with("builtin:") =>
        {
            false
        }
        _ => !m.uri.starts_with("data:image/"),
    }) || !p.metadata.values().all(check)
    {
        return Err(
            "Embed images, video and audio as data URLs before importing or previewing.".into(),
        );
    }
    Ok(())
}

pub(super) fn editor(p: Project) -> Result<EditorState, String> {
    let s = EditorState::new(p, None);
    if let Some(error) = &s.status {
        return Err(error.clone());
    }
    Ok(s)
}

pub(super) fn save(mut s: EditorState) -> Result<(), String> {
    let duration = s.project.duration_frames;
    let unchanged = (s.duration_sec - duration as f32 / s.fps()).abs() < 0.0001;
    s.set_group_path(vec![]);
    // Preserve the editor's short f32 representation across MCP calls. Direct
    // to_value widens 0.65_f32 to 0.6499999761581421 in unrelated keyframes.
    let layers = serde_json::to_vec(&s.layers)
        .and_then(|bytes| serde_json::from_slice(&bytes))
        .map_err(|e| e.to_string())?;
    s.sync_project_with_layers(layers)?;
    if unchanged {
        s.project.duration_frames = duration;
    }
    store_project(&s.project)
}

fn project_settings(a: &Value) -> Result<Value, String> {
    if a.as_object().unwrap().is_empty() {
        return Err("provide at least one project setting".into());
    }
    let mut p = checked_active_project(a)?;
    if let Some(title) = a["title"].as_str() {
        if title.trim().is_empty() {
            return Err("empty title".into());
        }
        p.title = title.trim().into();
    }
    if let Some(n) = a["width"].as_u64() {
        p.width = n as u32
    }
    if let Some(n) = a["height"].as_u64() {
        p.height = n as u32
    }
    if let Some(n) = a["fps"].as_u64() {
        let ratio = n as f64 * p.frame_rate.denominator as f64 / p.frame_rate.numerator as f64;
        p.duration_frames = (p.duration_frames as f64 * ratio).round().max(1.) as u64;
        p.frame_rate = FrameRate {
            numerator: n as u32,
            denominator: 1,
        };
    }
    if let Some(n) = a["duration_frames"].as_u64() {
        p.duration_frames = n
    }
    if let Some(frame) = p.metadata.get_mut(PLAYHEAD_KEY) {
        *frame = json!(frame.as_u64().unwrap_or(0).min(p.duration_frames))
    }
    store_project(&p)?;
    Ok(summary(&p))
}

// Check the saved layer structure, not the rendered pixels. A still image
// may be intentional, so this only adds guidance and never rejects media.
fn image_only_design(project: &Project) -> bool {
    fn scan(rows: &[Value], found: &mut bool) -> bool {
        for row in rows {
            if row["visible"] == false {
                continue;
            }
            match row["kind"].as_str() {
                Some("camera" | "null") => continue,
                Some("group") => {
                    if let Some(children) = row["children"].as_array() {
                        if !scan(children, found) {
                            return false;
                        }
                    }
                    continue;
                }
                Some("media") => {
                    let source = row["source"].as_str().unwrap_or_default();
                    if source.starts_with("data:audio/") {
                        continue;
                    }
                    if !source.starts_with("data:image/") {
                        return false;
                    }
                }
                Some("shape")
                    if row["fill_mode"] == "media"
                        && row["fill_media_source"]
                            .as_str()
                            .is_some_and(|s| s.starts_with("data:image/")) => {}
                _ => return false,
            }
            *found = true;
        }
        true
    }
    let mut found = false;
    project
        .metadata
        .get(LAYERS_KEY)
        .and_then(Value::as_array)
        .is_some_and(|layers| scan(layers, &mut found))
        && found
}

fn preview(a: &Value, image: bool) -> Result<Value, String> {
    let mut p = checked_active_project(a)?;
    embedded_only(&p)?;
    let current = p
        .metadata
        .get(PLAYHEAD_KEY)
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let frame = a["frame"].as_u64().unwrap_or_else(|| {
        // The editor can park at the exclusive end, one past the last image.
        current.min(p.duration_frames.saturating_sub(1))
    });
    if frame >= p.duration_frames {
        return Err("frame outside project, use 0 through duration_frames - 1".into());
    }
    p.metadata.insert(PLAYHEAD_KEY.into(), frame.into());
    let limit = a["max_size"]
        .as_u64()
        .unwrap_or(if image { 720 } else { 1024 });
    let scale = (limit as f64 / p.width.max(p.height) as f64).min(1.);
    let width = (p.width as f64 * scale).round().max(1.) as u32;
    let height = (p.height as f64 * scale).round().max(1.) as u32;
    let mut result = json!({"frame":frame,"width":width,"height":height});
    if image {
        result["project_id"] = json!(p.id);
        if image_only_design(&p) {
            result["editing_hint"] = json!("Only image-based artwork found. For editable motion design read skill_read, separate the layout into native layers, use real text, animate and verify effects. Retain intentional source assets.");
        }
    }
    let bytes = if let Some(id) = a["compare_layer_id"].as_str() {
        let (bytes, changed) = crate::export::compare_layer_fx(p, (width, height), id)?;
        result["effect_check"] = json!({"layer_id":id,"changed_pixels":changed,
            "hint": if changed==0 {"No pixel change. Check the active interval, occlusion, keyframes and preview support."} else {"Inspect the image and the settled frame for readability."}});
        bytes
    } else {
        crate::export::preview_png(p, (width, height))?
    };
    if image {
        result["image"] = json!({"type":"image","mimeType":"image/png"});
        result["image"]["data"] = Value::String(STANDARD.encode(bytes));
    } else {
        let mut url = String::from("data:image/png;base64,");
        STANDARD.encode_string(bytes, &mut url);
        result["data_url"] = Value::String(url);
    }
    Ok(result)
}

fn home(a: &Value) -> Result<Value, String> {
    let mut result = list_projects()?;
    let rows = result["projects"].as_array_mut().unwrap();
    let query = a["query"].as_str().unwrap_or("").to_lowercase();
    rows.retain(|r| {
        r["title"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .contains(&query)
    });
    match a["sort"].as_str() {
        Some("name") => {
            rows.sort_by_cached_key(|r| r["title"].as_str().unwrap_or("").to_lowercase())
        }
        Some("fps") => rows.sort_by_key(|r| std::cmp::Reverse(crate::app::project_fps(r))),
        _ => (),
    }
    result["templates"] = super::templates::call("template_list", &json!({}))
        .map(|v| v["templates"].clone())
        .unwrap_or_else(|_| json!([]));
    result["lessons"] = json!(crate::app::LESSONS);
    result["tutorials"] = json!(crate::app::TUTORIALS);
    result["pages"] = json!(["home", "projects", "templates", "tutorials", "editor"]);
    result["ui"] = view::status();
    Ok(result)
}

// Metadata-only discovery: no cover renders, media payloads, project creation,
// or selection changes. The legacy empty-argument response stays compatible.
fn project_catalog(a: &Value) -> Result<Value, String> {
    if a.as_object().is_some_and(|v| v.is_empty()) {
        return list_projects();
    }
    let compact = a["compact"].as_bool().unwrap_or(true);
    let mut result = list_projects_mode(!compact)?;
    let query = a["query"].as_str().unwrap_or("").trim().to_lowercase();
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let limit = a["limit"].as_u64().unwrap_or(100) as usize;
    for (key, total_key, next_key) in [
        ("projects", "total", "next_offset"),
        ("trash", "trash_total", "trash_next_offset"),
    ] {
        let rows = result[key]
            .as_array_mut()
            .ok_or("Library result missing rows")?;
        rows.retain(|r| {
            query.is_empty()
                || r["title"]
                    .as_str()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&query)
                || r["id"]
                    .as_str()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&query)
        });
        let total = rows.len();
        *rows = std::mem::take(rows)
            .into_iter()
            .skip(offset)
            .take(limit)
            .collect();
        let next = offset.saturating_add(rows.len());
        result[total_key] = json!(total);
        result[next_key] = if next < total {
            json!(next)
        } else {
            Value::Null
        };
    }
    Ok(result)
}

pub(super) fn existing_project(id: &str) -> Result<Project, String> {
    if id.is_empty() || library::trash_path(id)?.is_file() {
        return Err(
            "Project is missing or in Trash. List saved projects, then select an existing ID."
                .into(),
        );
    }
    if project_path().is_file() {
        if let Ok(p) = load_project(&project_path()) {
            if p.id == id && !library::placeholder(&p) {
                return Ok(p);
            }
        }
    }
    let path = project_file_path(id)?;
    let p=load_project(&path).map_err(|_| "Project ID not found. List projects and ask the user which project to continue; do not create a replacement.".to_owned())?;
    if p.id != id || library::placeholder(&p) {
        return Err("Project ID does not identify a saved project.".into());
    }
    Ok(p)
}

fn inspect_layers(
    layers: &[Layer],
    path: &mut Vec<String>,
    offset: usize,
    limit: usize,
    total: &mut usize,
    out: &mut Vec<Value>,
) {
    for l in layers {
        let index = *total;
        *total += 1;
        if index >= offset && out.len() < limit {
            let effects=l.effects.iter().map(|e|json!({"id":e.id,"type":crate::motion_effects::key(e),"enabled":e.enabled,"strength":e.strength,"keyframe_count":e.keyframes.values().map(Vec::len).sum::<usize>()})).collect::<Vec<_>>();
            out.push(json!({"index":index,"id":l.id,"name":l.name,"kind":l.kind,"group_path":path,"is_group":l.is_group,"parent_id":l.binding.as_ref().and_then(|b|b.parent_id.as_ref()),"visible":l.visible,
                "start_sec":l.start_sec,"end_sec":l.end_sec,"position":l.position,"scale":l.scale,"rotation":l.rotation,"z":l.z,"opacity":l.opacity,"blend_mode":l.blend_mode,"text":l.text.chars().take(512).collect::<String>(),
                "has_media":l.source.is_some()||l.fill_media_source.is_some(),"media_name":l.fill_media_name,"muted_audio":l.muted_audio,"volume":l.volume,"speed":l.speed,
                "keyframes":{"transform":l.transform_keyframes.len(),"opacity":l.opacity_keyframes.len(),"color":l.color_keyframes.len(),"border_shadow":l.border_shadow_keyframes.len(),"speed":l.speed_keyframes.len(),"volume":l.volume_keyframes.len()},
                "effects":effects,"native_3d":l.model.as_ref().map(|m|crate::spatial::bridge::stats(m)),
                "sky_replacement":l.sky_replacement,
                "world_scroll":l.media_display.world_scroll,
                "portrait_rig":l.portrait.as_ref().map(|r|json!({"points":r.points,"keyframe_count":r.keys.len(),"idle":r.idle})),
                "child_count":l.children.len()}));
        }
        path.push(l.id.clone());
        inspect_layers(&l.children, path, offset, limit, total, out);
        path.pop();
    }
}

fn inspection(p: Project, a: &Value) -> Result<Value, String> {
    let s = editor(p)?;
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let limit = a["limit"].as_u64().unwrap_or(32) as usize;
    let mut layers = Vec::new();
    let mut total = 0usize;
    inspect_layers(
        &s.layers,
        &mut Vec::new(),
        offset,
        limit,
        &mut total,
        &mut layers,
    );
    let end = offset.saturating_add(layers.len());
    let audio=s.project.tracks.iter().filter(|t|t.kind==exomotion_shared::project::TrackKind::Audio).take(64).map(|t|json!({"id":t.id,"name":t.name,"muted":t.muted,"hidden":t.hidden,"clip_count":t.clips.len()})).collect::<Vec<_>>();
    Ok(
        json!({"project":summary(&s.project),"layers":layers,"total_layers":total,"offset":offset,"next_offset":if end<total{json!(end)}else{Value::Null},
        "audio_tracks":audio,"audio_track_total":s.project.tracks.iter().filter(|t|t.kind==exomotion_shared::project::TrackKind::Audio).count(),
        "media_total":s.project.media.len(),"markers_sec":s.markers.iter().take(256).collect::<Vec<_>>(),"marker_total":s.markers.len(),"camera":camera(&s),
        "guidance":"Read each remaining inspection page before editing. Use layer_get for actual detailed keyframes, media_list for assets, scene3d_list/get for native scenes and project_preview before changing the existing project. No new project is required."}),
    )
}

pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    let p = match name {
        "project_list" => return project_catalog(a),
        "project_inspect" => {
            return inspection(existing_project(a["project_id"].as_str().unwrap())?, a)
        }
        "project_resume" => {
            let id = a["project_id"].as_str().unwrap();
            // Validate first: an unknown ID must never trigger project creation.
            existing_project(id)?;
            let p = open_project_from_library(id)?;
            view::send(json!({"page":"editor"}), Some(&p.id));
            return inspection(p, a);
        }
        "project_archive_import" => {
            let url = a["data_url"].as_str().unwrap();
            let raw = url
                .strip_prefix("data:application/zip;base64,")
                .or_else(|| url.strip_prefix("data:application/xml;base64,"))
                .ok_or("Expected a base64 ZIP or XML file")?;
            let data = STANDARD.decode(raw).map_err(|e| e.to_string())?;
            let mut p = crate::archive::read(&data)?;
            if data.starts_with(b"PK\x03\x04") {
                p.metadata
                    .insert(crate::archive::UNPACK.into(), true.into());
            }
            embedded_only(&p)?;
            import_project(editor(p)?.project)?
        }
        "project_manage" => return library::manage(a),
        "home_get" => return home(a),
        "home_navigate" => return Ok(view::send(a.clone(), None)),
        "project_settings" => return project_settings(a),
        "project_create" => create_project(a)?,
        "project_open" => {
            let id = a["id"].as_str().unwrap();
            let p = active_project()?;
            if p.id == id {
                p
            } else {
                open_project_from_library(id)?
            }
        }
        "project_import" => {
            let p: Project = parse(&a["project"])?;
            embedded_only(&p)?;
            let s = editor(p)?;
            import_project(s.project)?
        }
        "project_duplicate" => {
            let mut p = active_project()?;
            p.title = a["title"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{} Copy", p.title));
            if p.title.trim().is_empty() {
                return Err("empty title".into());
            }
            import_project(p)?
        }
        "frame_preview" | "project_preview" => return preview(a, name == "project_preview"),
        _ => return edit(name, a),
    };
    view::send(json!({"page":"editor"}), Some(&p.id));
    Ok(summary(&p))
}

fn edit(name: &str, a: &Value) -> Result<Value, String> {
    let mut s = editor(checked_active_project(a)?)?;
    let id = a["layer_id"].as_str().unwrap_or("");
    if a.get("layer_id").is_some() && a.get("layer_ids").is_some() {
        return Err("choose layer_id or layer_ids".into());
    }
    if a.get("layer_id").is_some() {
        s.select_siblings(vec![id.into()])?
    }
    if a.get("layer_ids").is_some() {
        s.select_siblings(parse(&a["layer_ids"])?)?
    }
    let index = a["index"].as_u64().unwrap_or(0) as usize;
    let result = match name {
        "scene_cut" => shots::cut(&mut s, a)?,
        "timeline_review" => return Ok(shots::review(&s, true)),
        "editor_get" => {
            let audio_tracks=s.project.tracks.iter().filter(|t|t.kind==exomotion_shared::project::TrackKind::Audio)
                .map(|t|json!({"layer_id":t.id,"name":t.name,"muted":t.muted,"hidden":t.hidden,"clips":t.clips})).collect::<Vec<_>>();
            return Ok(
                json!({"project":summary(&s.project),"editing_review":shots::review(&s,false),"layers":tree(&s.layers),"audio_tracks":audio_tracks,"fonts":crate::fonts::names(&s.project),"markers_sec":s.markers,"camera":camera(&s),"presets":s.layer_presets.iter().map(|p|&p.name).collect::<Vec<_>>(),"ui":view::status()}),
            );
        }
        "layer_select" => {
            return Ok(view::send(
                json!({"page":"editor","layer_ids":s.selected_ids}),
                Some(&s.project.id),
            ));
        }
        "layer_locate" => {
            let layer = s.selected().ok_or("Layer missing")?;
            let index = s
                .active_layers()
                .iter()
                .position(|l| l.id == id)
                .ok_or("Layer missing")?;
            let start = s.frame(layer.start_sec);
            let end = s.frame(layer.end_sec);
            let frame = s.frame(s.playhead_sec);
            let mut pose = layer.clone();
            pose.sample_transform(s.playhead_sec);
            return Ok(
                json!({"layer_id":id,"name":layer.name,"group_path":s.group_path,"index":index,
                "start_frame":start,"end_frame":end,"frame":frame,"in_range":(start..end).contains(&frame),
                "visible":layer.visible,"position":pose.position,"scale":pose.scale,"rotation":pose.rotation,"orbit":pose.orbit,"z":pose.z}),
            );
        }
        "editor_view" => {
            if a["open_studio"] == true
                && (a["layer_id"].as_str().is_none()
                    || s.selected().and_then(|l| l.model.as_ref()).is_none())
            {
                return Err("open_studio requires a native scene layer_id".into());
            }
            if let Some(key) = a["effect_type"].as_str() {
                definition(&s, key)?;
            }
            if let Some(eid) = a["effect_id"].as_str() {
                if !s
                    .selected()
                    .is_some_and(|l| l.effects.iter().any(|e| e.id == eid))
                {
                    return Err("effect_id requires the owning layer_id".into());
                }
            }
            let mut req = a.clone();
            req["page"] = json!("editor");
            return Ok(view::send(req, Some(&s.project.id)));
        }
        "layer_list" => return Ok(json!({"layers":tree(&s.layers)})),
        "layer_get" => return Ok(json!(s.selected())),
        "layer_move" => {
            let from = s.active_layers().iter().position(|l| l.id == id).unwrap();
            if index >= s.active_layers().len() {
                return Err("index outside sibling list".into());
            }
            s.reorder_active_layer(id, index + usize::from(index > from));
            json!({"layer_id":id,"index":index})
        }
        "layer_group" => {
            let mode = if a.get("mode").is_some() {
                parse(&a["mode"])?
            } else {
                Default::default()
            };
            if !s.create_group_from_selection(mode) {
                return Err("cannot group selection".into());
            }
            json!(s.selected())
        }
        "layer_ungroup" => {
            if !s.ungroup_selected() {
                return Err("select a group to ungroup".into());
            }
            json!({"layers":tree(s.active_layers())})
        }
        "layer_parent" => {
            if !s.bind_selected(
                a["parent_id"].as_str(),
                a["locked"].as_bool().unwrap_or(false),
            ) {
                return Err(s.status.unwrap_or("invalid parent".into()));
            }
            json!(s.selected())
        }
        "layer_align" => {
            let align = parse(&a["alignment"])?;
            let min = if matches!(
                align,
                LayerAlignment::DistributeH | LayerAlignment::DistributeV
            ) {
                3
            } else {
                2
            };
            if s.selected_ids.len() < min {
                return Err(format!("select at least {min} layers"));
            }
            s.align_selected(align);
            json!({"layer_ids":s.selected_ids})
        }
        "layer_timing" => {
            s.apply_multi_timing(parse(&a["action"])?);
            json!({"layers":tree(s.active_layers())})
        }
        "layer_preset_save" => {
            s.save_selected_preset();
            json!({"index":s.layer_presets.len()-1,"name":s.layer_presets.last().unwrap().name})
        }
        "layer_preset_apply" => {
            if s.layer_presets
                .get(index)
                .is_none_or(|p| p.layers.is_empty())
            {
                return Err("missing or empty preset".into());
            }
            s.apply_layer_preset(index);
            json!({"layer_ids":s.selected_ids})
        }
        "layer_copy" | "layer_cut" => {
            if name == "layer_copy" {
                s.duplicate_selected_layers();
            }
            if let Some(frame) = a["frame"].as_i64() {
                let ids: std::collections::HashSet<_> = s.selected_ids.iter().cloned().collect();
                let start = s
                    .active_layers()
                    .iter()
                    .filter(|l| ids.contains(&l.id))
                    .map(|l| s.frame(l.start_sec))
                    .min()
                    .ok_or("No layers selected")?;
                let delta = (frame - start) as f32 / s.fps();
                let mut end = 0.0_f32;
                for layer in s
                    .active_layers_mut()
                    .iter_mut()
                    .filter(|l| ids.contains(&l.id))
                {
                    layer.shift_time(delta);
                    end = end.max(layer.end_sec);
                }
                let start = frame as f32 / s.fps();
                let mut ancestors = &mut s.layers;
                for group_id in &s.group_path {
                    let group = ancestors
                        .iter_mut()
                        .find(|l| &l.id == group_id)
                        .ok_or("Group missing")?;
                    group.start_sec = group.start_sec.min(start);
                    group.end_sec = group.end_sec.max(end);
                    ancestors = &mut group.children;
                }
                s.duration_sec = s.duration_sec.max(end);
            }
            json!({"layer_ids":s.selected_ids,"group_path":s.group_path})
        }
        "layer_trim" => {
            let action = a["action"].as_str().unwrap();
            s.align_to_frame(
                action.ends_with("start"),
                action.starts_with("move"),
                a["frame"].as_i64().unwrap(),
            );
            if let Some(error) = s.status.take() {
                return Err(error);
            }
            let layer = s.selected().ok_or("Layer missing")?;
            json!({"layer_id":id, "start_frame":s.frame(layer.start_sec),"end_frame":s.frame(layer.end_sec)})
        }
        "layer_delete_many" => {
            let result = json!({"deleted_ids":s.selected_ids,"project_id":s.project.id});
            s.delete_selected_layers();
            result
        }
        "layer_delete" => {
            let result = json!({"deleted":s.selected(),"project_id":s.project.id});
            s.delete_selected_layers();
            result
        }
        "layer_duplicate" | "layer_split" => {
            let from = s.active_layers().iter().position(|l| l.id == id).unwrap();
            if name == "layer_duplicate" {
                s.duplicate_selected_layers()
            } else {
                let old = s.playhead_sec;
                if let Some(n) = a["frame"].as_u64() {
                    s.playhead_sec = n as f32 / s.fps()
                }
                s.split_at_playhead();
                s.playhead_sec = old;
                if s.selected_layer.as_deref() == Some(id) {
                    return Err("split point must be inside this layer".into());
                }
            }
            let added = s.selected_layer.clone().unwrap();
            s.reorder_active_layer(&added, from + 2);
            if name == "layer_duplicate" {
                json!(s.selected())
            } else {
                json!({"left":s.active_layers()[from],"right":s.selected()})
            }
        }
        "media_action" => {
            let op = a["action"].as_str().unwrap();
            if op == "save_element" {
                let l = s.selected().ok_or("Select a layer")?;
                return exports::element_locked(crate::app::element(&s.project, l)?);
            }
            crate::media_actions::apply(&mut s, op)?;
            json!({"layer_id":s.selected_layer})
        }
        "font_add" => {
            let url = a["data_url"].as_str().unwrap();
            let payload = url
                .strip_prefix("data:font/ttf;base64,")
                .or_else(|| url.strip_prefix("data:font/otf;base64,"))
                .ok_or("Use a TTF or OTF data URL")?;
            if payload.len() > 16 * 1024 * 1024 {
                return Err("Choose a font up to 12 MiB".into());
            }
            let bytes = STANDARD.decode(payload).map_err(|e| e.to_string())?;
            let font = crate::fonts::add(&mut s, a["name"].as_str().unwrap(), bytes, id)?;
            json!({"layer_id":id,"font":font})
        }
        "audio_extract" => {
            let audio = crate::audio::extract(&mut s)?;
            transfer::assets::receipt(&s.project, &audio)?
        }
        "audio_add" => {
            let frame = a["frame"]
                .as_u64()
                .unwrap_or_else(|| (s.playhead_sec * s.fps()).round() as u64);
            let data = crate::audio::bytes(a["data_url"].as_str().unwrap())?;
            let layer_id = crate::audio::insert(&mut s, a["name"].as_str().unwrap(), data, frame)?;
            transfer::assets::receipt(&s.project, &layer_id)?
        }
        "image_add" | "video_add" => {
            let url = a["data_url"].as_str().ok_or("missing data URL")?;
            if (name == "video_add" && !crate::media::embedded(url))
                || (name == "image_add" && !url.starts_with("data:image/"))
            {
                return Err("Provide the corresponding base64 image or MP4 data URL".into());
            }
            let asset =
                crate::media::Asset::from_url(a["name"].as_str().ok_or("missing name")?, url)?;
            let id = asset.insert(&eframe::egui::Context::default(), &mut s)?;
            transfer::assets::receipt(&s.project, &id)?
        }
        "timeline_markers" | "marker_add" | "marker_remove" => {
            let mut frames: Vec<u64> = if name == "timeline_markers" {
                parse(&a["frames"])?
            } else {
                let at = a["frame"]
                    .as_u64()
                    .unwrap_or_else(|| s.frame(s.playhead_sec) as u64);
                if at > s.project.duration_frames {
                    return Err("marker outside project".into());
                }
                let mut frames: Vec<_> = s
                    .markers
                    .iter()
                    .map(|&t| s.frame(t) as u64)
                    .filter(|&f| f != at)
                    .collect();
                if name == "marker_add" {
                    frames.push(at)
                }
                frames
            };
            frames.sort_unstable();
            if frames
                .last()
                .is_some_and(|f| *f > s.project.duration_frames)
            {
                return Err("marker outside project".into());
            }
            s.markers = frames.iter().map(|f| *f as f32 / s.fps()).collect();
            json!({"frames":frames})
        }
        "camera_settings" => {
            macro_rules! patch {($($field:ident),*)=>{$(if let Some(v)=a.get(stringify!($field)){s.$field=parse(v)?;})*}}
            patch!(
                fov,
                camera_distance,
                focus_blur,
                focus_distance,
                depth_of_field,
                blur_strength,
                fog,
                fog_settings
            );
            let f = &s.fog_settings;
            if f.near < 0. || f.far < f.near + 1. || f.far > 10000. {
                return Err("fog requires 0 <= near < far <= 10000".into());
            }
            camera(&s)
        }
        "effect_list" | "effect_get" => return effect_info(&s, a, name),
        "effect_favorite" | "layer_effect_add" | "layer_effect_update" | "layer_effect_remove" => {
            effect_edit(&mut s, a, name)?
        }
        _ => return Err(format!("unknown tool: {name}")),
    };
    save(s)?;
    Ok(result)
}

fn definition<'a>(s: &'a EditorState, key: &str) -> Result<&'a EffectDefinition, String> {
    s.effect_catalog
        .as_ref()
        .and_then(|c| c.get(key.strip_prefix("absent.").unwrap_or(key)))
        .ok_or_else(|| format!("unknown effect: {key}"))
}
fn supported(key: &str) -> bool {
    exomotion_shared::effect_runtime::stage(key).is_some()
}
fn capabilities(s: &EditorState, d: &EffectDefinition) -> Value {
    let problem = crate::motion_effects::project_problem(s, &d.key);
    json!({"id":d.raw.get("canonical").unwrap_or(&d.raw["id"]),"documentation":d.raw["documentation"],
    "stage": exomotion_shared::effect_runtime::stage(&d.key).map(|v|format!("{v:?}")),
    "experimental":exomotion_shared::effect_runtime::experimental(&d.key),
    "animation": d.params.iter().filter(|p|exomotion_shared::effect_runtime::accepts(&d.key,&p.id)).map(|p|(&p.id,if d.key=="facetrack" && p.id=="target" {"static"}else{match p.kind.as_str(){"switch"|"choice"=>"hold","angle"|"float"|"point"|"wheel"|"xyz"|"quaternion"|"color"=>"linear, bezier, hold",_=>"static"}})).collect::<std::collections::BTreeMap<_,_>>(),
    "unsupported_controls":d.params.iter().filter(|p|!exomotion_shared::effect_runtime::accepts(&d.key,&p.id)).map(|p|&p.id).collect::<Vec<_>>(),
    "compatible":problem.is_none(),"reason":problem,"layer_id":s.selected().map(|l|&l.id)})
}
fn effect_info(s: &EditorState, a: &Value, name: &str) -> Result<Value, String> {
    if name == "effect_get" {
        let key = a["effect_type"].as_str().unwrap();
        if let Some(id) = key.strip_prefix(crate::custom_effects::PREFIX) {
            let source = crate::custom_effects::lookup(id)?;
            return Ok(
                json!({"key":key,"name":source.manifest.name,"category":source.manifest.category,"custom":true,"manifest":source.manifest,"preview_supported":crate::custom_effects::capabilities()["gpu"]["available"]}),
            );
        }
        let d = definition(s, key)?;
        let duration = s
            .selected()
            .map(|l| l.end_sec - l.start_sec)
            .unwrap_or(s.duration_sec);
        return Ok(
            json!({"runtime":capabilities(s,d),"key":d.key,"name":d.name,"description":d.description,"category":d.category,"preview_supported":supported(&d.key),"params":d.raw["params"],"presets":browser::presets(d,duration),"favorite":browser::favorite(s,&d.key,None)}),
        );
    }
    let catalog = s.effect_catalog.as_ref().ok_or("catalog unavailable")?;
    let matches: Vec<_> = catalog
        .search(a["query"].as_str().unwrap_or(""))
        .into_iter()
        .filter(|d| {
            a["category"]
                .as_str()
                .is_none_or(|cat| d.category == cat || d.also_in.iter().any(|x| x == cat))
        })
        .filter(|d| a["favorites_only"] != true || browser::favorite(s, &d.key, None))
        .filter(|d| {
            a["preview_supported"]
                .as_bool()
                .is_none_or(|wanted| wanted == supported(&d.key))
        })
        .collect();
    let mut rows = Vec::new();
    if let Ok(sources) = crate::custom_effects::catalog_cached() {
        let query = a["query"].as_str().unwrap_or("").to_ascii_lowercase();
        if !sources.is_empty() {
            let gpu = crate::custom_effects::capabilities()["gpu"]["available"] == true;
            for source in sources {
                let m = source.manifest;
                let key = format!("{}{}", crate::custom_effects::PREFIX, m.id);
                if a["category"].as_str().is_none_or(|c| c == m.category)
                    && (query.is_empty()
                        || format!("{} {} {}", m.name, m.author, m.id)
                            .to_ascii_lowercase()
                            .contains(&query))
                    && (a["favorites_only"] != true || browser::favorite(s, &key, None))
                    && a["preview_supported"].as_bool().is_none_or(|v| v == gpu)
                {
                    rows.push(json!({"key":key,"name":m.name,"description":m.description,"category":m.category,"author":m.author,"version":m.version,"custom":true,"preview_supported":gpu,"favorite":browser::favorite(s,&key,None)}));
                }
            }
        }
    }
    rows.extend(matches.iter().map(|d|json!({"runtime":capabilities(s,d),"key":d.key,"name":d.name,"description":d.description,"category":d.category,"preview_supported":supported(&d.key),"favorite":browser::favorite(s,&d.key,None)})));
    let count = rows.len();
    let offset = a["offset"].as_u64().unwrap_or(0).min(count as u64) as usize;
    let limit = a["limit"].as_u64().unwrap_or(count as u64) as usize;
    let rows: Vec<_> = rows.into_iter().skip(offset).take(limit).collect();
    Ok(
        json!({"count":count,"offset":offset,"returned":rows.len(),"categories":exomotion_shared::effects::CATEGORIES,"custom_categories":crate::custom_effects::CATEGORIES,"effects":rows}),
    )
}

fn param(d: &EffectDefinition, k: &str, v: &Value) -> Result<(), String> {
    if !exomotion_shared::effect_runtime::accepts(&d.key, k) {
        return Err(format!("{} control {k} is not implemented", d.key));
    }
    let ok = match (d.key.as_str(), k) {
        ("pyramid", "orientX" | "orientY" | "orientZ") => {
            v.as_f64().is_some_and(|n| (-3600.0..=3600.).contains(&n))
        }
        ("pyramid", "precision") => v.as_f64().is_some_and(|n| (10.0..=120.).contains(&n)),
        ("pyramid", "squeeze") => v.as_f64().is_some_and(|n| (-0.95..=0.95).contains(&n)),
        ("parenthelper", "followPosition") => v.is_boolean(),
        _ => return d.validate_parameter(k, v).map_err(|e| e.to_string()),
    };
    if ok {
        Ok(())
    } else {
        Err(format!("invalid {k}"))
    }
}

fn effect_edit(s: &mut EditorState, a: &Value, name: &str) -> Result<Value, String> {
    let mut effect_id = a["effect_id"].as_str().unwrap_or("").to_owned();
    let duration = s
        .selected()
        .map(|l| l.end_sec - l.start_sec)
        .unwrap_or(s.duration_sec);
    if let Some(key) = a["effect_type"].as_str() {
        if key.starts_with(crate::custom_effects::PREFIX) && name == "effect_favorite" {
            crate::custom_effects::lookup(&key[crate::custom_effects::PREFIX.len()..])?;
            let code = "";
            if browser::favorite(s, key, Some(code)) != (a["favorite"] == true) {
                browser::star(s, key, code);
            }
            return Ok(json!({"key":key,"preset":code,"favorite":a["favorite"]}));
        }
        let d = definition(s, key)?;
        let code = a["preset"].as_str().unwrap_or("");
        let preset = browser::presets(d, duration)
            .into_iter()
            .find(|p| p.code == code)
            .ok_or("unknown preset code")?;
        let key = d.key.clone();
        if name == "effect_favorite" {
            if browser::favorite(s, &key, Some(code)) != (a["favorite"] == true) {
                browser::star(s, &key, code)
            }
            return Ok(json!({"key":key,"preset":code,"favorite":a["favorite"]}));
        }
        if let Some(reason) = crate::motion_effects::project_problem(s, &key) {
            return Err(format!("{key}: {reason}"));
        }
        browser::apply(s, &key, &preset);
        effect_id = s.expanded_effect.clone().ok_or("could not apply effect")?;
    }
    let effects = &s.selected().ok_or("layer required")?.effects;
    let index = effects
        .iter()
        .position(|e| e.id == effect_id)
        .ok_or("effect not found")?;
    let mut e: Effect = effects[index].clone();
    if name == "layer_effect_remove" {
        s.selected_mut().unwrap().effects.remove(index);
        return Ok(json!(e));
    }
    let d = definition(s, crate::motion_effects::key(&e))?;
    if let Some(reason) = crate::motion_effects::project_problem(s, &d.key) {
        if a["enabled"] != false || a.get("parameters").is_some() || a.get("keyframes").is_some() {
            return Err(format!("{}: {reason}", d.key));
        }
    }
    if let Some(b) = a["enabled"].as_bool() {
        e.enabled = b
    }
    if let Some(n) = a["strength"].as_f64() {
        if !(0.0..=1.).contains(&n) {
            return Err("Effect mix strength must be in [0,1]. Set parameters.strength for the filter control".into());
        }
        e.strength = n as f32
    }
    for (k, v) in a["parameters"].as_object().into_iter().flatten() {
        // A current property can share a spelling with a deprecated one
        // (Four-color Gradient now uses blend for spatial falloff).
        let k = if d.params.iter().any(|p| p.id == *k) {
            k.as_str()
        } else {
            exomotion_shared::effect_runtime::param_key(&d.key, k)
        };
        param(d, k, v)?;
        e.parameters.insert(k.into(), v.clone());
    }
    for (k, keys) in a["keyframes"].as_object().into_iter().flatten() {
        // A current property can share a spelling with a deprecated one
        // (Four-color Gradient now uses blend for spatial falloff).
        let k = if d.params.iter().any(|p| p.id == *k) {
            k.as_str()
        } else {
            exomotion_shared::effect_runtime::param_key(&d.key, k)
        };
        if !d.params.iter().any(|p| p.id == k) && !e.parameters.contains_key(k) {
            return Err(format!("unknown effect parameter {k}"));
        }
        if !exomotion_shared::effect_runtime::accepts(&d.key, k) {
            return Err(format!("{} control {k} is not implemented", d.key));
        }
        if d.key == "facetrack" && k == "target" {
            return Err(
                "First frame target is fixed during tracking. Animate position instead".into(),
            );
        }
        let mut keys: Vec<Keyframe> = parse(keys)?;
        if let Some(control) = d.params.iter().find(|p| p.id == k) {
            match control.kind.as_str() {
                "choice" | "switch" => {
                    for key in &mut keys {
                        key.interpolation = exomotion_shared::project::Interpolation::Hold;
                    }
                }
                "angle" | "float" | "point" | "wheel" | "xyz" | "quaternion" | "color" => {}
                _ if !keys.is_empty() => {
                    return Err(format!("{} control {k} cannot be animated", d.key))
                }
                _ => {}
            }
        }
        if keys.windows(2).any(|p| p[0].frame >= p[1].frame) {
            return Err("keyframe numbers must increase".into());
        }
        for key in &keys {
            if key.frame >= (duration * s.fps()).round().max(1.) as u64 {
                return Err("effect keyframe outside layer".into());
            }
            param(d, k, &key.value)?;
        }
        if keys.is_empty() {
            e.keyframes.remove(k);
        } else {
            e.keyframes.insert(k.into(), keys);
        }
    }
    let duplicate = a["duplicate"] == true;
    if duplicate {
        e.id = crate::state::unique_id("effect");
    }
    let dest = a["index"]
        .as_u64()
        .map_or(index + usize::from(duplicate), |i| i as usize);
    if dest >= effects.len() + usize::from(duplicate) {
        return Err("effect index out of range".into());
    }
    let result = json!(e);
    let effects = &mut s.selected_mut().unwrap().effects;
    if !duplicate {
        effects.remove(index);
    }
    effects.insert(dest, e);
    Ok(result)
}
