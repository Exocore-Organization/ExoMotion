//! MCP tools use the exact same source validation, installation and rendering
//! as the native Effect Studio. No remote deletion or external publication.
use super::*;
use crate::custom_effects as sdk;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::BTreeMap;
fn string() -> Value {
    json!({"type":"string"})
}
fn obj() -> Value {
    json!({"type":"object"})
}
pub(super) fn tools() -> Vec<Value> {
    let manifest = json!({"manifest":obj(),"shaders":obj(),"thumbnail_base64":string()});
    let data = json!({"id":string(),"manifest":obj(),"shaders":obj(),"thumbnail_base64":string(),"values":obj(),"frame":{"type":"integer","minimum":0}});
    let mut rows=vec![
        catalog::tool("effect_sdk_get","Read the actual SDK workflow and restrictions.",&[],json!({})),
        catalog::tool("effect_schema_get","Machine-readable effect.json schema v1.",&[],json!({})),
        catalog::tool("effect_shader_api_get","Read WGSL fragment contract (current/original/parameters/time).",&[],json!({})),
        catalog::tool("effect_capabilities_get","Probe actual wgpu adapter and report supported limits.",&[],json!({})),
        catalog::tool("effect_categories_list","Stable SDK category IDs and labels.",&[],json!({})),
        catalog::tool("effect_templates_list","Read a complete public SDK working template.",&[],json!({})),
        catalog::tool("effect_custom_list","List installed custom effects and invalid-folder diagnostics.",&[],json!({})),
        catalog::tool("effect_files_list","List files of one installed effect by permanent ID.",&["id"],json!({"id":string()})),
        catalog::tool("effect_read_file","Read one declared source file of an installed effect, not a filesystem path.",&["id","file"],json!({"id":string(),"file":string()})),
        catalog::tool("effect_validate","Validate supplied effect manifest and complete shader sources without writing files.",&["manifest","shaders"],manifest.clone()),
        catalog::tool("effect_compile","Actually compile AND render a sample frame (no installation).",&[],data.clone()),
        catalog::tool("effect_preview","Actual GPU rendered sample PNG with before/after changed pixels.",&[],data.clone()),
        catalog::tool("effect_benchmark","Measure cold/warm 320x200 sample frame times on actual adapter.",&[],data),
        catalog::tool("effect_create","Create a complete custom effect, compile and render it, then save its editable files. Existing IDs are rejected.",&["manifest","shaders"],manifest.clone()),
        catalog::tool("effect_update","Locally replace complete source of existing effect with higher versionCode after validation and render.",&["manifest","shaders"],manifest),
        catalog::tool("effect_reload","Invalidate local discovery cache and validate installed sources.",&[],json!({})),
        catalog::tool("effect_import","Install a bounded ZIP or .exoplugins base64 package; existing IDs rejected.",&["base64"],json!({"base64":string()})),
        catalog::tool("effect_export","Export one installed effect as an editable .exoplugins ZIP (base64).",&["id"],json!({"id":string()})),
        catalog::tool("effect_apply","Apply a validated custom effect to a real visual project layer.",&["id","project_id","layer_id"],json!({"id":string(),"project_id":string(),"layer_id":string()})),
        catalog::tool("effect_parameter_set","Set dynamic effect parameter values on selected instance, validating bounds.",&["project_id","layer_id","effect_id","values"],json!({"project_id":string(),"layer_id":string(),"effect_id":string(),"values":obj()})),
        catalog::tool("effect_keyframe_set","Replace keyframes for one animatable effect parameter in clip-relative frames.",&["project_id","layer_id","effect_id","parameter","keyframes"],json!({"project_id":string(),"layer_id":string(),"effect_id":string(),"parameter":string(),"keyframes":{"type":"array","items":obj(),"maxItems":1000}})),
        catalog::tool("effect_parameters_get","Read installed effect parameter definitions and defaults.",&["id"],json!({"id":string()})),
        catalog::tool("effect_presets_get","Read installed effect parameter presets.",&["id"],json!({"id":string()})),
        catalog::tool("effect_diagnostics_get","Report current library validation errors and real adapter support.",&[],json!({})),
        catalog::tool("effect_register","Revalidate an installed effect and render a real test frame before refreshing registry.",&["id"],json!({"id":string()})),
        catalog::tool("effect_duplicate","Duplicate an installed effect as new source with new ID and folder.",&["id","new_id","folder_name","name"],json!({"id":string(),"new_id":string(),"folder_name":string(),"name":string(),"author":string()})),
        catalog::tool("effect_fork","Fork installed source with original author attribution and new author.",&["id","new_id","folder_name","name","author"],json!({"id":string(),"new_id":string(),"folder_name":string(),"name":string(),"author":string()})),
        catalog::tool("effect_preview_frame","Render actual project frame and compare a selected layer's enabled effects.",&["project_id","layer_id","frame"],json!({"project_id":string(),"layer_id":string(),"frame":{"type":"integer","minimum":0},"max_size":{"type":"integer","minimum":64,"maximum":960}})),
        catalog::tool("effect_drive_status","Report actual direct Drive availability and offline package sharing workflow.",&[],json!({})),
    ];
    for t in &mut rows {
        t["outputSchema"] = json!({"type":"object"});
    }
    rows
}
pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        "effect_sdk_get"
            | "effect_schema_get"
            | "effect_shader_api_get"
            | "effect_capabilities_get"
            | "effect_categories_list"
            | "effect_templates_list"
            | "effect_custom_list"
            | "effect_files_list"
            | "effect_read_file"
            | "effect_validate"
            | "effect_compile"
            | "effect_preview"
            | "effect_benchmark"
            | "effect_create"
            | "effect_update"
            | "effect_reload"
            | "effect_import"
            | "effect_export"
            | "effect_apply"
            | "effect_parameter_set"
            | "effect_keyframe_set"
            | "effect_parameters_get"
            | "effect_presets_get"
            | "effect_diagnostics_get"
            | "effect_register"
            | "effect_duplicate"
            | "effect_fork"
            | "effect_preview_frame"
            | "effect_drive_status"
    )
}
pub(super) fn remote_allowed(name: &str) -> bool {
    handles(name) && name != "effect_update"
}
fn source(a: &Value) -> Result<sdk::Source, String> {
    if let Some(id) = a["id"].as_str() {
        if a.get("manifest").is_some() {
            return Err("Choose installed ID or source payload".into());
        }
        return sdk::lookup(id);
    }
    let manifest = a["manifest"]
        .as_object()
        .ok_or("Provide manifest and shaders or installed id")?;
    let mut files = BTreeMap::from([(
        "effect.json".to_owned(),
        serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?,
    )]);
    for (n, v) in a["shaders"].as_object().ok_or("Missing shaders object")? {
        if n == "effect.json" || !n.ends_with(".wgsl") {
            return Err("Shader file must end in .wgsl".into());
        }
        files.insert(
            n.clone(),
            v.as_str()
                .ok_or("Shader must be WGSL text")?
                .as_bytes()
                .to_vec(),
        );
    }
    if let Some(b) = a["thumbnail_base64"].as_str() {
        if b.len() > 3_000_000 {
            return Err("Thumbnail too large".into());
        }
        let name = a["manifest"]["thumbnail"]
            .as_str()
            .ok_or("Thumbnail filename missing")?;
        files.insert(name.into(), STANDARD.decode(b).map_err(|e| e.to_string())?);
    }
    sdk::decode(files)
}
fn rows() -> Result<Value, String> {
    let (s, errors) = sdk::scan()?;
    Ok(json!({"effects":s.iter().map(|s|&s.manifest).collect::<Vec<_>>(),"errors":errors}))
}
pub(super) fn example(name: &str) -> Value {
    let m: Value = serde_json::from_str(include_str!(
        "../../../ExoMotion/effects/rgb_split/effect.json"
    ))
    .unwrap();
    let source = json!({"manifest":m,"shaders":{"shader.wgsl":include_str!("../../../ExoMotion/effects/rgb_split/shader.wgsl")}});
    match name {
        "effect_validate" | "effect_create" | "effect_update" | "effect_compile"
        | "effect_preview" | "effect_benchmark" => source,
        "effect_files_list"
        | "effect_export"
        | "effect_parameters_get"
        | "effect_presets_get"
        | "effect_register" => json!({"id":"org.exocore.sdk.rgb_split"}),
        "effect_duplicate" | "effect_fork" => {
            json!({"id":"org.exocore.sdk.rgb_split","new_id":"local.creator.rgb_split","folder_name":"rgb_split_remix","name":"RGB Split Remix","author":"Local creator"})
        }
        "effect_preview_frame" => {
            json!({"project_id":"active-project-id","layer_id":"visual-layer-id","frame":13})
        }
        "effect_read_file" => json!({"id":"org.exocore.sdk.rgb_split","file":"shader.wgsl"}),
        "effect_import" => json!({"base64":"<package bytes>"}),
        "effect_apply" => {
            json!({"id":"org.exocore.sdk.rgb_split","project_id":"active-project-id","layer_id":"visual-layer-id"})
        }
        "effect_parameter_set" => {
            json!({"project_id":"active-project-id","layer_id":"visual-layer-id","effect_id":"instance-id","values":{"strength":0.7}})
        }
        "effect_keyframe_set" => {
            json!({"project_id":"active-project-id","layer_id":"visual-layer-id","effect_id":"instance-id","parameter":"strength","keyframes":[{"frame":0,"value":0.0},{"frame":30,"value":1.0}]})
        }
        _ => json!({}),
    }
}
pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    match name {
        "effect_sdk_get" => Ok(
            json!({"markdown":include_str!("../../../docs/effects-sdk.md"),"shader_api":sdk::CONTRACT}),
        ),
        "effect_schema_get" => serde_json::from_str(sdk::SCHEMA).map_err(|e| e.to_string()),
        "effect_shader_api_get" => Ok(json!({"markdown":sdk::CONTRACT})),
        "effect_capabilities_get" => Ok(sdk::capabilities()),
        "effect_categories_list" => Ok(json!({"categories":sdk::CATEGORIES})),
        "effect_templates_list" => Ok(json!({"templates":[example("effect_create")]})),
        "effect_custom_list" => rows(),
        "effect_reload" => {
            sdk::invalidate();
            rows()
        }
        "effect_files_list" => {
            let s = sdk::lookup(a["id"].as_str().unwrap())?;
            Ok(json!({"files":s.files.keys().collect::<Vec<_>>()}))
        }
        "effect_read_file" => {
            let s = sdk::lookup(a["id"].as_str().unwrap())?;
            let file = a["file"].as_str().unwrap();
            let b = s.files.get(file).ok_or("File not declared")?;
            Ok(if sdk::thumbnail_format(file).is_some() {
                json!({"file":file,"base64":STANDARD.encode(b)})
            } else {
                json!({"file":file,"text":std::str::from_utf8(b).map_err(|_|"Invalid UTF-8")?})
            })
        }
        "effect_validate" => {
            let s = source(a)?;
            Ok(
                json!({"valid":true,"id":s.manifest.id,"validation":"Naga WGSL and metadata; not yet GPU rendered"}),
            )
        }
        "effect_compile" | "effect_preview" | "effect_benchmark" => {
            let s = source(a)?;
            let mut e = s.manifest.instance();
            let values: BTreeMap<String, Value> =
                serde_json::from_value(a.get("values").cloned().unwrap_or(json!({})))
                    .map_err(|e| e.to_string())?;
            s.manifest.check_values(&values)?;
            e.parameters.extend(values);
            let src = sdk::sample();
            let frame = a["frame"].as_u64().unwrap_or(13).min(100000) as f32;
            let start = std::time::Instant::now();
            let rendered = sdk::render(&s, &src, &e, frame, 30., 1.)?;
            let first = start.elapsed().as_secs_f64() * 1000.;
            let changed = rendered
                .pixels()
                .zip(src.pixels())
                .filter(|(a, b)| a != b)
                .count();
            let mut reply = json!({"id":s.manifest.id,"rendered":true,"width":src.width(),"height":src.height(),"changed_pixels":changed,"first_ms":first});
            if name == "effect_benchmark" {
                let start = std::time::Instant::now();
                for _ in 0..3 {
                    sdk::render(&s, &src, &e, frame, 30., 1.)?;
                }
                reply["warm_mean_ms"] = json!(start.elapsed().as_secs_f64() * 1000. / 3.);
            }
            if name == "effect_preview" {
                reply["image"] = json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(sdk::png(&rendered)?)});
            }
            Ok(reply)
        }
        "effect_create" | "effect_update" => {
            let s = source(a)?;
            if name == "effect_update" {
                sdk::lookup(&s.manifest.id)?;
            }
            Ok(json!({"installed":sdk::install(&[s],name=="effect_update")?}))
        }
        "effect_import" => {
            let b = a["base64"].as_str().unwrap();
            if b.len() > 23_000_000 {
                return Err("Package exceeds size limit".into());
            }
            let s = sdk::unpack(&STANDARD.decode(b).map_err(|e| e.to_string())?)?;
            Ok(json!({"installed":sdk::install(&s,false)?}))
        }
        "effect_export" => {
            let s = sdk::lookup(a["id"].as_str().unwrap())?;
            Ok(
                json!({"filename":format!("{}.exoplugins",s.manifest.folder_name),"base64":STANDARD.encode(sdk::package(&[s])?)}),
            )
        }
        "effect_apply" | "effect_parameter_set" | "effect_keyframe_set" => {
            let p = active_project()?;
            if Some(p.id.as_str()) != a["project_id"].as_str() {
                return Err("Active project changed".into());
            }
            let mut state = workspace::editor(p)?;
            state.select_siblings(vec![a["layer_id"].as_str().unwrap().into()])?;
            let result = if name == "effect_apply" {
                json!({"effect_id":sdk::apply_to_layer(&mut state,a["id"].as_str().unwrap())?})
            } else {
                let l = state.selected().ok_or("Layer required")?;
                let mut e = l
                    .effects
                    .iter()
                    .find(|e| Some(e.id.as_str()) == a["effect_id"].as_str())
                    .ok_or("Effect instance not found")?
                    .clone();
                let s = sdk::lookup(
                    e.effect_type
                        .strip_prefix(sdk::PREFIX)
                        .ok_or("Not a custom effect")?,
                )?;
                if name == "effect_parameter_set" {
                    let v: BTreeMap<String, Value> =
                        serde_json::from_value(a["values"].clone()).map_err(|e| e.to_string())?;
                    s.manifest.check_values(&v)?;
                    e.parameters.extend(v);
                } else {
                    let id = a["parameter"].as_str().unwrap();
                    let p = s
                        .manifest
                        .parameters
                        .iter()
                        .find(|p| p.id == id && p.animatable)
                        .ok_or("Unknown or non-animatable parameter")?;
                    let mut keys: Vec<exomotion_shared::project::Keyframe> =
                        serde_json::from_value(a["keyframes"].clone())
                            .map_err(|e| e.to_string())?;
                    let last = ((l.end_sec - l.start_sec) * state.fps()).ceil().max(1.) as u64;
                    if keys.len() > 1000 || keys.iter().any(|k| k.frame >= last) {
                        return Err("Keyframes exceed clip duration or count".into());
                    }
                    for k in &mut keys {
                        p.check(&k.value)?;
                        if matches!(p.kind.as_str(), "boolean" | "enum") {
                            k.interpolation = exomotion_shared::project::Interpolation::Hold;
                        }
                    }
                    keys.sort_by_key(|k| k.frame);
                    if keys.windows(2).any(|w| w[0].frame == w[1].frame) {
                        return Err("Duplicate frame".into());
                    }
                    e.keyframes.insert(id.into(), keys);
                }
                state.record_history();
                let l = state.selected_mut().unwrap();
                let old = l.effects.iter_mut().find(|v| v.id == e.id).unwrap();
                *old = e.clone();
                json!(e)
            };
            workspace::save(state)?;
            Ok(result)
        }
        "effect_parameters_get" | "effect_presets_get" => {
            let source = sdk::lookup(a["id"].as_str().unwrap())?;
            Ok(if name == "effect_parameters_get" {
                json!({"parameters":source.manifest.parameters,"newInstanceValues":source.manifest.new_instance_values})
            } else {
                json!({"presets":source.manifest.presets})
            })
        }
        "effect_diagnostics_get" => {
            let (_, errors) = sdk::scan()?;
            Ok(json!({"errors":errors,"capabilities":sdk::capabilities()}))
        }
        "effect_register" => {
            let s = sdk::lookup(a["id"].as_str().unwrap())?;
            sdk::render(&s, &sdk::sample(), &s.manifest.instance(), 13., 30., 1.)?;
            sdk::invalidate();
            Ok(json!({"registered":s.manifest.id}))
        }
        "effect_duplicate" | "effect_fork" => {
            let mut s = sdk::lookup(a["id"].as_str().unwrap())?;
            let old = s.manifest.id.clone();
            let author = s.manifest.author.clone();
            s.manifest.id = a["new_id"].as_str().unwrap().into();
            s.manifest.folder_name = a["folder_name"].as_str().unwrap().into();
            s.manifest.name = a["name"].as_str().unwrap().into();
            s.manifest.version = "1.0.0".into();
            s.manifest.version_code = 1;
            if name == "effect_fork" {
                s.manifest.author = a["author"].as_str().unwrap().into();
                s.manifest.description =
                    format!("{} | Fork of {old} by {author}", s.manifest.description);
            }
            s.files.insert(
                "effect.json".into(),
                serde_json::to_vec_pretty(&s.manifest).map_err(|e| e.to_string())?,
            );
            Ok(json!({"installed":sdk::install(&[s],false)?}))
        }
        "effect_preview_frame" => workspace::call(
            "project_preview",
            &json!({"project_id":a["project_id"],"compare_layer_id":a["layer_id"],"frame":a["frame"],"max_size":a["max_size"].as_u64().unwrap_or(720)}),
        ),
        "effect_drive_status" => Ok(
            json!({"direct_api":false,"manual_package_sharing":true,"canonical_relative_folder":"ExoMotion/effects","note":"Export .exoplugins then use the device document picker/Drive; no OAuth publishing configured."}),
        ),
        _ => Err("Unknown SDK tool".into()),
    }
}
