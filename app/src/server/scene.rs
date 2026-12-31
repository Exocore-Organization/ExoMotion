//! Project-scoped edits. Prepare off the shared document lock, then compare
//! revisions and persist exactly once, even for a multi-track edit.
#[cfg(test)]
mod cinematic_tests;
mod jobs;
use super::*;
use crate::{
    spatial::{self, bridge},
    state::EditorState,
};
use std::io::{Seek, SeekFrom};
use std::sync::{LazyLock, Mutex};

static TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    use catalog::tool;
    let text = json!({"type":"string","minLength":1});
    let frame = json!({"type":"integer","minimum":0,"maximum":u32::MAX});
    let ids = json!({"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,"items":text});
    let mut create = json!({"project_id":text,"revision":text,"name":text,"start_frame":frame,"end_frame":frame});
    let mut build = create.clone();
    build["preset"] = json!({"type":"string","enum":bridge::PRESETS});
    build["asset_name"] = text.clone();
    build["layer_id"] = text.clone();
    build["position"] = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":-1,"maximum":1}});
    build["scale"] = json!({"type":"number","minimum":0.05,"maximum":2});
    let rgb = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}});
    build["palette"] = json!({"type":"object","additionalProperties":false,"properties":{"primary":rgb,"secondary":rgb,"accent":rgb,"skin":rgb}});
    build["validate_only"] = json!({"type":"boolean"});
    let mut import = create.clone();
    let mut library = create.clone();
    library["model"] = text.clone();
    library["layer_id"] = text.clone();
    import["upload_ids"] = ids.clone();
    import["grouped"] = json!({"type":"boolean"});
    import["background"] = json!({"type":"boolean"});
    import["layer_id"] = text.clone();
    create["seed"] =
        json!({"type":"string","enum":["cube","character","character_grouped","actions"]});
    for params in [&mut create, &mut import, &mut build] {
        params["actions"] = actions();
    }
    let part = json!({"type":"integer","minimum":0,"maximum":255});
    let query = json!({"project_id":text});
    let mut tools=vec![
        tool("model_library_list","List built-in seeds and up to 256 saved models in the native Models directory.",&[],json!({})),
        tool("model_library_save","Save an editable scene or part with descendants as a new named model. Existing files are never overwritten.",&["project_id","layer_id","model"],json!({"project_id":text,"layer_id":text,"revision":text,"model":text,"part":part})),
        tool("model_library_open","Insert a saved model by model name or append to layer_id.",&["project_id","model"],library),
        tool("model_export_exomodel","Download this native scene mesh, objects and object tracks through export_download. Use project_export ZIP for the layer camera, markers and project.",&["project_id","layer_id"],json!({"project_id":text,"layer_id":text,"part":part})),
        tool("project_contact_sheet","Inspect up to 12 native composition frames as one PNG in row order without moving the playhead.",&["project_id","frames"],json!({"project_id":text,"frames":{"type":"array","minItems":1,"maxItems":12,"items":frame},"tile_size":{"type":"integer","minimum":64,"maximum":384}})),
        tool("scene_shader_presets","List exact editable procedural surface, scene-light and native sky presets shared by native Studio controls and MCP. Apply returned settings via scene3d_edit.",&[],json!({})),
        tool("scene_shader_capabilities","Read actual native surface/look/finish support and GPU adapter readiness. GPU finishing is optional and falls back to base native rendering when unavailable.",&[],json!({})),
        tool("import_capabilities_get","Native 3D formats, upload and geometry limits, disk availability, material omissions and supported Studio operations.",&[],json!({})),
        tool("model_upload_status","Check a temporary model media_upload or release it with cancel=true.",&["upload_id"],json!({"upload_id":text,"cancel":{"type":"boolean"}})),
        tool("model_import_status","Poll a background import or preflight. Request cancellation before commit using cancel=true. Only the finished result confirms insertion.",&["job_id"],json!({"job_id":text,"cancel":{"type":"boolean"}})),
        tool("model_preflight","Decode selected media_upload IDs with the native model loader, including BIN/MTL companions. Returns geometry and compatibility notes. Does not edit.",&["upload_ids"],json!({"upload_ids":ids,"background":{"type":"boolean"}})),
        tool("model_import","Insert model uploads as a new native 3D layer, or append objects to layer_id. Set grouped:true to retain all editable parts and joints in one native group track. Optional actions run in the same commit. First read skill_read scene3d.",&["project_id","upload_ids"],import),
        tool("scene3d_build","Build native editable procedural mesh groups: a house with hinged door, rigid person with independent joints, courtyard, park, tree, bench, lamp or crate. Customize RGB palette, transform and name. Omit layer_id for a new 3D layer, or append to an existing scene in the same project. Optional actions use native Studio operations. validate_only checks without saving. This is stylized RGB geometry, not photorealistic/PBR/weighted skinning. For any other shape use scene3d_create/scene3d_edit mesh or extrusion actions.",&["project_id","preset"],build),
        tool("scene3d_create","Create a native Studio layer with a cube (default), separate character, character_grouped, or seed=actions to start directly with text, extrusion or mesh. Optionally apply actions. end_frame is exclusive.",&["project_id"],create),
        tool("scene3d_list","List nested 3D layers and geometry counts, plus revision for conditional writes.",&["project_id"],query),
        tool("scene3d_get","Read evaluated transforms and camera at an absolute project frame. Include part index to get its keys and source bounds. Refresh indices after structural edits.",&["project_id","layer_id"],json!({"project_id":text,"layer_id":text,"frame":frame,"part":{"type":"integer","minimum":0,"maximum":255}})),
        tool("scene3d_edit","Apply 1–128 ordered Studio actions atomically, including planar_ik, camera_track, look (cinematic cast shadows/haze), material (procedural surface detail), and sky (world-anchored background). Read skill_read topic scene3d for fields, native curves and examples. validate_only discards the result.",&["project_id","layer_id","actions"],json!({"project_id":text,"layer_id":text,"revision":text,"actions":actions(),"validate_only":{"type":"boolean"}})),
        tool("media3d_import","Append a saved media asset or completed media upload as a flat image, looping GIF or silent MP4 in a native scene. Use audio_track_add separately.",&["project_id","layer_id"],json!({"project_id":text,"layer_id":text,"revision":text,"frame":frame,"replace_part":part,"asset_id":text,"upload_id":text,"name":text})),
        tool("scene3d_history","Undo or redo a Studio MCP commit. History is bounded and expires on intervening edits or project changes.",&["project_id","revision","action"],json!({"project_id":text,"revision":text,"action":{"type":"string","enum":["undo","redo"]}})),
    ];
    tools.extend(story_assets::tools());
    tools
});
fn actions() -> Value {
    json!({"type":"array","minItems":1,"maxItems":128,"items":{"type":"object","required":["op"],"properties":{"op":{"type":"string","enum":["transform","camera","camera_track","aspect","mesh","key","marker","rename","visible","color","light","look","sky","practical_light","finish","material","imported_surface","planar_reflection","pivot","parent","arrange","planar_ik","copy_pose","group","ungroup","delete","duplicate","cube","character","character_grouped","text","split_letters","extrude","media_start","fit"]}}}})
}
pub(super) fn handles(name: &str) -> bool {
    TOOLS.iter().any(|t| t["name"] == name)
}
pub(super) fn tools() -> Vec<Value> {
    TOOLS.clone()
}

pub(super) fn failure(error: &str) -> Value {
    let (code, stage, recovery, retry) = if error.contains("Import cancelled") {
        ("cancelled", "decode", "Retry using retained uploads.", true)
    } else if error.contains("Studio busy") {
        (
            "busy",
            "schedule",
            "Retry after the current Studio operation.",
            true,
        )
    } else if error.contains("Unsupported extension") || error.contains("compressed geometry") {
        (
            "unsupported_extension",
            "decode",
            "Convert to uncompressed glTF with supported materials.",
            false,
        )
    } else if error.contains("memory bytes limit exceeded") {
        (
            "memory",
            "read",
            "Close other apps or reduce the source file.",
            true,
        )
    } else if error.contains("storage bytes limit exceeded") {
        ("storage", "stage", "Free temporary space and retry.", true)
    } else if error.contains("limit exceeded") {
        (
            "limit_exceeded",
            error.split(" limit exceeded").next().unwrap_or("budget"),
            "Reduce the file or split geometry and retry.",
            false,
        )
    } else if error.contains("sparse") {
        (
            "sparse_accessor",
            "decode",
            "Re-export dense, non-sparse accessors.",
            false,
        )
    } else if error.contains("companion") {
        (
            "missing_companion",
            "resolve",
            "Upload the matching local sidecar and pass both IDs.",
            true,
        )
    } else if error.contains("storage") {
        ("storage", "stage", "Free space and retry.", true)
    } else if error.contains("memory") {
        (
            "memory",
            "decode",
            "Close unused projects or simplify the model.",
            true,
        )
    } else if error.contains("changed") {
        (
            "stale_revision",
            "commit",
            "Refresh scene3d_list and reconcile changes.",
            true,
        )
    } else if error.contains("upload") || error.contains("offset") {
        (
            "transfer",
            "upload",
            "Check the upload ID, length and next byte offset.",
            true,
        )
    } else if error.contains("glTF")
        || error.contains("GLB")
        || error.contains("indices")
        || error.contains("geometry")
    {
        (
            "invalid_model",
            "decode",
            "Validate geometry and re-export the model.",
            false,
        )
    } else {
        (
            "invalid_request",
            "validation",
            "Check skill_read scene3d and refresh the scene.",
            false,
        )
    };
    let mut details =
        json!({"code":code,"stage":stage,"message":error,"recovery":recovery,"retryable":retry});
    if let Some((_, numbers)) = error.split_once("limit exceeded: ") {
        let mut values = numbers
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|v| v.parse::<u64>().ok());
        details["actual"] = json!(values.next());
        details["limit"] = json!(values.next());
    }
    json!({"content":[{"type":"text","text":error}],"structuredContent":{"error":details},"isError":true})
}

fn parse_actions(a: &Value) -> Result<Vec<bridge::Action>, String> {
    let Some(ops) = a.get("actions") else {
        return Ok(Vec::new());
    };
    if ops.to_string().len() > 128 * 1024 {
        return Err("Actions exceed 128 KiB".into());
    }
    let mut used_font = false;
    ops.as_array()
        .ok_or("Expected action list")?
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let mut action =
                serde_json::from_value(v.clone()).map_err(|e| format!("Action {i}: {e}"))?;
            if let bridge::Action::Text {
                font_upload_id: Some(id),
                custom_face,
                ..
            } = &mut action
            {
                use base64::{engine::general_purpose::STANDARD, Engine};
                if used_font {
                    return Err("One custom font per commit".into());
                }
                used_font = true;
                let (_, mime, bytes) = transfer::source(&json!({"upload_id":id}))?;
                if !mime.starts_with("font/") || bytes.len() > crate::fonts::MAX {
                    return Err("Expected TTF or OTF upload".into());
                }
                *custom_face = Some(STANDARD.encode(bytes));
            }
            Ok(action)
        })
        .collect()
}
fn insert(s: &mut EditorState, a: &Value, name: &str, model: spatial::Model) -> Result<(), String> {
    let start = a["start_frame"]
        .as_u64()
        .unwrap_or_else(|| s.frame(s.playhead_sec).max(0) as u64);
    let end = a["end_frame"].as_u64().unwrap_or(s.project.duration_frames);
    if start >= end || end > s.project.duration_frames {
        return Err("Require start_frame < end_frame <= project duration".into());
    }
    let name = a["name"].as_str().unwrap_or(name).trim();
    if name.is_empty() || name.chars().count() > 128 {
        return Err("Invalid layer name".into());
    }
    s.set_group_path(vec![]);
    let fps = s.fps();
    s.seek_frame(start as i64);
    spatial::insert(s, name, model);
    let l = s.selected_mut().ok_or("Could not insert scene")?;
    l.start_sec = start as f32 / fps;
    l.end_sec = end as f32 / fps;
    l.model_origin_sec = Some(l.start_sec);
    Ok(())
}

// Anonymous files avoid retaining projects in RAM or leaving history on disk
// after process exit. Invalidate rather than replay over a native editor save.
#[derive(Default)]
struct History {
    revision: String,
    undo: Vec<fs::File>,
    redo: Vec<fs::File>,
}
static HISTORY: Mutex<History> = Mutex::new(History {
    revision: String::new(),
    undo: vec![],
    redo: vec![],
});
fn before(p: &Project) -> Result<fs::File, String> {
    let file = tempfile::tempfile().map_err(|_| "No temporary storage for undo")?;
    use std::io::Write;
    let mut out = std::io::BufWriter::new(&file);
    serde_json::to_writer(&mut out, p).map_err(|_| "Cannot stage undo snapshot. Check storage.")?;
    out.flush()
        .map_err(|_| "Cannot flush undo snapshot. Check storage.")?;
    drop(out);
    Ok(file)
}
fn restore(p: &Project, revision: &str, redo: bool) -> Result<Value, String> {
    let _lock = session_lock()?;
    let mut h = HISTORY.lock().map_err(|_| "History unavailable")?;
    if revision != live::document() || revision != h.revision {
        return Err("Project changed or history expired".into());
    }
    let stack = if redo { &mut h.redo } else { &mut h.undo };
    let f = stack.last_mut().ok_or("No history in that direction")?;
    f.seek(SeekFrom::Start(0))
        .map_err(|_| "Cannot rewind undo")?;
    let previous: Project =
        serde_json::from_reader(std::io::BufReader::new(f)).map_err(|_| "Invalid undo data")?;
    if previous.id != p.id {
        return Err("Active project changed".into());
    }
    let revert = before(p)?;
    store_project(&previous)?;
    stack.pop();
    if redo {
        h.undo.push(revert)
    } else {
        h.redo.push(revert)
    }
    h.revision = live::document();
    Ok(json!({"project_id":p.id,"revision":h.revision,"undo":h.undo.len(),"redo":h.redo.len()}))
}

fn library_path(a: &Value) -> Result<PathBuf, String> {
    let label = a["model"].as_str().unwrap_or_default();
    if label.trim() != label
        || label.is_empty()
        || label.len() > 120
        || !label
            .chars()
            .all(|c| c.is_alphanumeric() || " -_".contains(c))
    {
        return Err("Choose a model name using letters, numbers, spaces, - or _".into());
    }
    Ok(exports::checked_dir("Models")?.join(format!("{label}.exomodel")))
}
pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    if name == "model_import_status" {
        return jobs::status(a);
    }
    if a["background"] == true {
        return jobs::begin(name, a);
    }
    run(name, a, None)
}
fn run(name: &str, a: &Value, job: Option<&str>) -> Result<Value, String> {
    let start = std::time::Instant::now();
    let files = || {
        jobs::stage(job, "decode")?;
        let model = transfer::model_files(
            a["upload_ids"]
                .as_array()
                .ok_or("Expected model upload IDs")?,
        )?;
        jobs::stage(job, "inspect")?;
        Ok::<_, String>(model)
    };
    match name {
        "story_asset_list"
        | "story_asset_get"
        | "story_asset_thumbnail"
        | "story_asset_restore_sources"
        | "story_series_list"
        | "story_series_get"
        | "story_series_save" => return story_assets::call(name, a),
        "model_library_list" => {
            let mut models = fs::read_dir(exports::checked_dir("Models")?)
                .map_err(|_| "Cannot read library")?
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .filter_map(|e| {
                    let path = e.path();
                    if path.extension()?.to_str()? != "exomodel" {
                        return None;
                    }
                    Some(path.file_stem()?.to_str()?.to_string())
                })
                .take(257)
                .collect::<Vec<_>>();
            let truncated = models.len() > 256;
            models.truncate(256);
            models.sort();
            return Ok(json!({"seeds":["cube","character"],"saved":models,"truncated":truncated}));
        }
        "scene_shader_presets" => return Ok(crate::spatial::shader_presets()),
        "scene_shader_capabilities" => {
            return Ok(
                json!({"gpu":crate::spatial::shader_info(),"native_surface":{"procedural_noise":true,"procedural_normal":true,"procedural_roughness":true,"specular":true,"fresnel_rim":true,"artist_scatter_approximation":true,"procedural_caustics":true,"emission":true,"imported_uv_pbr_maps":false,"imported_base_color_texture":true,"imported_authored_normals":true,"imported_alpha_mask":true,"imported_emissive_factor_strength":true,"imported_scalar_metallic_roughness_approximation":true},"look":{"directional_soft_pcf":true,"contact_shading":true,"practical_color_fill":true,"mirrored_geometry_planar_reflections":true,"reflected_media_planes":false,"max_planar_receivers":2},"finish":{"wgsl":true,"depth_ao":true,"depth_of_field":true,"distance_fog":true,"view_local_unshadowed_volume_steps":8,"hdr_emission_bloom":true,"aces_fit":true,"physical_shadowed_volume":false},"default":"legacy/native until enabled; unavailable GPU leaves CPU base renderer"}),
            );
        }
        "import_capabilities_get" => {
            let memory = exomotion_health::Memory::sample();
            return Ok(
                json!({"formats":["glb","gltf","obj","fbx","blend","rbxl","rbxlx","rbxm","rbxmx","rblx","zip (Roblox)","exomodel"],
            "supported_material_extensions":["KHR_materials_pbrSpecularGlossiness (diffuse factor only)","KHR_texture_transform","KHR_materials_unlit","KHR_materials_emissive_strength"],"accepted_visual_extensions":["KHR_texture_transform","KHR_materials_emissive_strength","KHR_materials_unlit","KHR_materials_transmission","KHR_materials_ior","KHR_texture_basisu","EXT_texture_webp","MSFT_texture_dds"],"supported_geometry_extensions":["KHR_mesh_quantization"],"gltf_primitives":["triangles","triangle_strip","triangle_fan"],"gltf_sparse_accessors":true,"gltf_static_named_root_batching":true,"gltf_shared_scene_metric_anchor":true,"gltf_static_batching_note":"Over-limit flat unrigged unanimated glTF may consolidate repeated authored mesh names; original triangle/material data retained. Group count is bounded by the same native track limit; unnamed or hierarchical/animated imports are not silently consolidated.","materials":"Embedded base-color PNG/JPEG/WebP UV textures, UV transform, authored normals, alpha masks, scalar emissive factor/strength (capped at 4), and approximate scalar metallic/roughness. Vertex RGB is triangle averaged. External image URIs, PBR texture maps, alpha blend, IBL, source lighting, and rigs/animation are omitted. Native procedural material overrides imported appearance.","native_material_patterns":["wood","fabric","plaster","stone","grass","water"],"native_smooth_lighting_triangle_limit":65536,"native_cinematic_look":{"world_anchored_directional_cast_shadows":true,"depth_contact_shading":true,"depth_haze":true,"color_grade":true,"animated_local_color_fill":true,"planar_reflections":{"method":"actual mirrored solid geometry clipped to planar receiver","max_receivers":2,"media_plane_reflection":false},"point_light_cast_shadows":false,"transparent_plane_shadow_casting":false,"imported_uv_pbr":false,"imported_base_color_uv":true,"imported_authored_normals":true,"imported_alpha_mask":true,"imported_emissive_factor_strength":true},
            "upload":"media_upload","process_rss_bytes":memory.resident,"process_peak_bytes":memory.peak,"chunk_bytes":transfer::CHUNK,"stage_bytes":spatial::import::MODEL_BYTES,"source_bytes":spatial::import::STANDARD_BYTES,
            "triangles_per_standard_model":spatial::import::STANDARD_TRIANGLES,"roblox_companion_bytes":spatial::import::MAX_BYTES,"roblox_companion_triangles":spatial::MAX_TRIANGLES,"gltf_source_bytes":spatial::import::GLTF_BYTES,"gltf_triangles_scene_capacity":spatial::import::GLTF_TRIANGLES,"gltf_memory_budget":"Adaptive available-RAM guard; native scene and transfer bounds still apply.","scene_tracks":256,"files":16,"available_disk_bytes":exports::available(),"available_memory_bytes":memory.available,"actions":actions()["items"]["properties"]["op"]["enum"],"procedural_presets":bridge::PRESETS,"platform":std::env::consts::OS}),
            );
        }
        "model_upload_status" => {
            return transfer::model_status(
                a["upload_id"].as_str().ok_or("Missing upload")?,
                a["cancel"] == true,
            )
        }
        "layer_add"
            if a.as_object().unwrap().keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "kind" | "project_id" | "name" | "start_frame" | "end_frame"
                )
            }) =>
        {
            return Err("Unsupported scene3d field. Use scene3d_edit".into())
        }
        _ => {}
    }
    // Large decodes, snapshot copies and contact sheets share a single slot.
    // Never make editor state wait on the writer lock while decoding.
    static STUDIO: Mutex<()> = Mutex::new(());
    let _slot = STUDIO
        .try_lock()
        .map_err(|_| "Studio busy, retry shortly")?;
    jobs::stage(job, "prepare")?;
    if name == "story_asset_import" {
        return story_assets::import(a);
    }
    if name == "model_preflight" {
        let (label, m) = files()?;
        return Ok(
            json!({"name":label,"stats":bridge::stats(&m),"elapsed_ms":start.elapsed().as_millis(),"inserted":false}),
        );
    }
    let (p, revision) = snapshot(active_project)?;
    if a["project_id"] != p.id || a.get("revision").is_some_and(|r| r != &revision) {
        return Err("Active project changed. Check project_id and revision.".into());
    }
    if name == "scene3d_history" {
        return restore(&p, &revision, a["action"] == "redo");
    }
    workspace::embedded_only(&p)?;
    if name == "project_contact_sheet" {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let frames: Vec<u64> =
            serde_json::from_value(a["frames"].clone()).map_err(|e| e.to_string())?;
        let (data, tile, columns) = crate::export::contact_sheet(
            p,
            &frames,
            a["tile_size"].as_u64().unwrap_or(256) as u32,
        )?;
        return Ok(
            json!({"project_id":a["project_id"],"revision":revision,"frames":frames,"tile":tile,"columns":columns,
             "elapsed_ms":start.elapsed().as_millis(),"image":{"type":"image","mimeType":"image/png","data":STANDARD.encode(data)}}),
        );
    }
    let read = matches!(
        name,
        "scene3d_list"
            | "scene3d_get"
            | "model_export_exomodel"
            | "model_library_save"
            | "story_asset_save"
    ) || a["validate_only"] == true;
    let undo = if read { None } else { Some(before(&p)?) };
    let mut s = workspace::editor(p)?;
    if name == "scene3d_list" {
        let mut all = Vec::new();
        crate::state::collect_layers(&s.layers, &mut all);
        let scenes = all
            .into_iter()
            .filter_map(|l| {
                l.model
                    .as_ref()
                    .map(|m| json!({"layer_id":l.id,"name":l.name,"stats":bridge::stats(m)}))
            })
            .collect::<Vec<_>>();
        return Ok(json!({"project_id":s.project.id,"revision":revision,"scenes":scenes}));
    }
    let layer = a["layer_id"].as_str();
    if let Some(id) = layer {
        s.select_siblings(vec![id.to_owned()])?;
        if s.selected().and_then(|l| l.model.as_ref()).is_none() {
            return Err("Select a native 3D scene".into());
        }
    }
    if matches!(
        name,
        "model_export_exomodel" | "model_library_save" | "story_asset_save"
    ) {
        let model = bridge::extract(
            s.selected()
                .and_then(|l| l.model.as_deref())
                .ok_or("Missing model")?,
            a["part"].as_u64().map(|i| i as usize),
        )?;
        if name == "story_asset_save" {
            return story_assets::save(
                a,
                model,
                Some((
                    &s.project.id,
                    layer.ok_or("Missing scene layer")?,
                    a["part"].as_u64().map(|i| i as usize),
                )),
                &[],
            );
        }
        if name == "model_library_save" {
            spatial::save_library(model, library_path(a)?)?;
            return Ok(json!({"model":a["model"],"saved":true,"revision":revision}));
        }
        return exports::model_download(&model);
    }
    let ops = parse_actions(a)?;
    let mut appended = None;
    let mut report = Value::Null;
    match name {
        "layer_add" | "scene3d_create" => insert(
            &mut s,
            a,
            "3D Scene",
            bridge::seed(a["seed"].as_str().unwrap_or("cube"))?,
        )?,
        "scene3d_build" => {
            let model = bridge::build(a)?;
            report = bridge::stats(&model);
            if layer.is_some() {
                if ["name", "start_frame", "end_frame"]
                    .iter()
                    .any(|k| a.get(*k).is_some())
                {
                    return Err("Layer timing and name only apply to a new scene".into());
                }
                appended = Some(model);
            } else {
                insert(
                    &mut s,
                    a,
                    a["preset"].as_str().unwrap_or("Procedural scene"),
                    model,
                )?;
            }
        }
        "model_import" | "model_library_open" | "story_asset_open" => {
            let (label, m) = if name == "model_library_open" {
                spatial::import::load_with(&[library_path(a)?], true)?
            } else if name == "story_asset_open" {
                story_assets::load(a["id"].as_str().ok_or("Missing story asset ID")?)?
            } else {
                files()?
            };
            let m = if name == "model_import" && a["grouped"] == true {
                m.as_group(&label)?
            } else {
                m
            };
            report = bridge::stats(&m);
            if layer.is_some() {
                if ["name", "start_frame", "end_frame"]
                    .iter()
                    .any(|k| a.get(*k).is_some())
                {
                    return Err("Layer timing and name only apply to a new scene".into());
                }
                appended = Some(m)
            } else {
                insert(&mut s, a, &label, m)?;
            }
        }
        "media3d_import" => {
            let l = s.selected().ok_or("Expected scene")?;
            let frame = a["frame"].as_i64().unwrap_or(s.frame(l.start_sec));
            if frame < s.frame(l.start_sec) || frame >= s.frame(l.end_sec) {
                return Err("Media frame outside scene".into());
            }
            let (label, mime, data) = transfer::source(a)?;
            if !mime.starts_with("image/") && mime != "video/mp4" {
                return Err(
                    "Use images, GIF or silent MP4. Audio belongs on the main timeline.".into(),
                );
            }
            let asset = crate::media::Asset::read(&label, data)?;
            let picture = spatial::Model::picture(
                asset,
                frame as f32 / s.fps() - l.model_origin_sec.unwrap_or(l.start_sec),
            );
            if let Some(i) = a["replace_part"].as_u64() {
                bridge::replace_media(&mut s, i as usize, picture)?;
            } else {
                appended = Some(picture)
            }
        }
        "scene3d_edit" | "scene3d_get" => {}
        _ => return Err("Unknown Studio action".into()),
    }
    if appended.is_some() || !ops.is_empty() {
        bridge::edit(&mut s, appended, ops)?;
    }
    let mut result = bridge::inspect(
        &s,
        a["part"].as_u64().map(|i| i as usize),
        a["frame"].as_i64(),
    )?;
    result["project_id"] = json!(s.project.id);
    if name == "story_asset_open" {
        result["story_asset_id"] = a["id"].clone();
    }
    result["revision"] = json!(revision);
    result["committed"] = json!(false);
    if !report.is_null() {
        result[if name == "scene3d_build" {
            "build"
        } else {
            "import"
        }] = report;
    }
    if let Some(undo) = undo {
        let _guard = session_lock()?;
        if live::document() != revision {
            return Err("Project changed during edit".into());
        }
        let mut h = HISTORY.lock().map_err(|_| "History unavailable")?;
        jobs::stage(job, "commit")?;
        workspace::save(s)?;
        if h.revision != revision {
            h.undo.clear();
        }
        h.redo.clear();
        h.undo.push(undo);
        while h.undo.len() > 8
            || h.undo.len() > 1
                && h.undo
                    .iter()
                    .filter_map(|f| f.metadata().ok())
                    .map(|m| m.len())
                    .sum::<u64>()
                    > 64 << 20
        {
            h.undo.remove(0);
        }
        h.revision = live::document();
        result["revision"] = json!(h.revision);
        result["committed"] = json!(true);
    }
    result["elapsed_ms"] = json!(start.elapsed().as_millis());
    Ok(result)
}

#[cfg(test)]
mod procedural_tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    #[test]
    fn procedural_build_real_native_scene_trial_reopen_and_preview() {
        crate::server::with_temporary_library(|| {
            let call = |name, a| {
                let mut response = crate::server::test_mcp(name, a);
                assert_eq!(response["isError"], false, "{name}: {response}");
                response["structuredContent"].take()
            };
            let project = call(
                "project_create",
                json!({"title":"Native courtyard trial","width":320,"height":240,"fps":24}),
            )["id"]
                .clone();
            let empty = call("scene3d_list", json!({"project_id":project}));
            let q = json!({"project_id":project,"revision":empty["revision"],"preset":"courtyard","start_frame":0,"end_frame":48,"name":"Neighborhood","validate_only":true});
            let trial = call("scene3d_build", q.clone());
            assert_eq!(trial["committed"], false);
            assert!(trial["stats"]["triangles"].as_u64().unwrap() > 300);
            assert!(
                call("scene3d_list", json!({"project_id":project}))["scenes"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
            let mut commit = q;
            commit["validate_only"] = json!(false);
            let built = call("scene3d_build", commit);
            assert_eq!(built["committed"], true);
            let layer = built["layer_id"].clone();
            let before = built["stats"]["triangles"].as_u64().unwrap();
            let actor = call(
                "scene3d_build",
                json!({"project_id":project,"revision":built["revision"],"layer_id":layer,"preset":"person","asset_name":"Traveler","position":[0.0,0.14,0.23],"scale":0.4,"palette":{"skin":[200,145,110],"secondary":[35,113,123]}}),
            );
            assert!(actor["stats"]["triangles"].as_u64().unwrap() > before);
            let parts = actor["parts"].as_array().unwrap();
            let arm = parts.iter().find(|p| p["name"] == "Upper arm L").unwrap()["part"].clone();
            let traveler = parts.iter().find(|p| p["name"] == "Traveler").unwrap()["part"].clone();
            let edited = call(
                "scene3d_edit",
                json!({"project_id":project,"layer_id":layer,"revision":actor["revision"],"actions":[{"op":"camera","frame":0,"rotation":[-18,25,0],"lens":8},{"op":"camera","frame":24,"rotation":[-16,-23,0],"lens":8},{"op":"transform","part":arm,"frame":0,"rotation":[0,0,0]},{"op":"transform","part":arm,"frame":24,"rotation":[15,0,-15]},{"op":"transform","part":traveler,"frame":0,"position":[-0.04,0.14,0.23]},{"op":"transform","part":traveler,"frame":24,"position":[0.16,0.14,0.23]}]}),
            );
            assert_eq!(edited["committed"], true);
            let capture = |frame| {
                let response = crate::server::test_mcp(
                    "project_preview",
                    json!({"project_id":project,"frame":frame,"max_size":320}),
                );
                assert_eq!(response["isError"], false, "{response}");
                STANDARD
                    .decode(response["content"][1]["data"].as_str().unwrap())
                    .unwrap()
            };
            let front = capture(0);
            let alternate = capture(24);
            let decoded = image::load_from_memory(&front).unwrap().to_rgb8();
            let colors: std::collections::BTreeSet<_> = decoded.pixels().map(|p| p.0).collect();
            assert!(colors.len() > 10, "preview has no rendered geometry");
            assert_ne!(
                front, alternate,
                "native camera/joints did not change the image"
            );
            call(
                "project_create",
                json!({"title":"Other project","width":320,"height":240,"fps":24}),
            );
            call("project_open", json!({"id":project}));
            let saved = call(
                "scene3d_get",
                json!({"project_id":project,"layer_id":layer,"part":arm,"frame":24}),
            );
            assert_eq!(saved["parts"][0]["keys"].as_array().unwrap().len(), 2);
            assert_eq!(saved["stats"], edited["stats"]);
            assert_eq!(
                capture(24),
                alternate,
                "native asset did not survive opening saved project"
            );
            if let Some(dir) = std::env::var_os("EXO_PROCEDURAL_PROOF_DIR") {
                let dir = PathBuf::from(dir);
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join("courtyard-front.png"), front).unwrap();
                fs::write(dir.join("courtyard-alternate.png"), alternate).unwrap();
            }
        });
    }
}
