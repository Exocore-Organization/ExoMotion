//! Sprite-sheet compiler exposed through the same guarded editing bridge.
use super::*;
use crate::sprite_animation::{self, Recipe};
use crate::media_actions::{self, GifPlayback};

pub(super) fn handles(name: &str) -> bool {
    matches!(name, "sprite_sheet_inspect" | "sprite_sheet_detect" | "sprite_pose_add" | "sprite_animation_create" | "sprite_playback_get" | "sprite_playback_set")
}

pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    vec![
        catalog::tool("sprite_playback_get",
            "Read the per-layer native animated GIF playback mode (loop or once). Once holds the final pose through the layer end. Requires an existing GIF layer.",
            &["project_id","layer_id"],
            json!({"project_id":id,"layer_id":id})),
        catalog::tool("sprite_playback_set",
            "Change only this GIF layer's native playback: loop repeats the sequence; once plays it once then holds its final pose through the layer end. Affects preview, seeks and export; keeps source bytes, speed, timeline duration and other layers. validate_only leaves the project unchanged.",
            &["project_id","layer_id","playback"],
            json!({"project_id":id,"layer_id":id,"playback":{"type":"string","enum":["loop","once"]},"validate_only":{"type":"boolean"}})),
        catalog::tool("sprite_sheet_inspect",
            "Inspect the actual dimensions of an existing still-image atlas layer. Sprite Animator uses pixel crop rectangles [x,y,width,height].",
            &["project_id","layer_id"],
            json!({"project_id":id,"layer_id":id})),
        catalog::tool("sprite_sheet_detect",
            "Detect selectable sprite crops without creating any layers. Transparent sheets use alpha; opaque sheets use an explicit/inferred RGB key plus tolerance. Optional grid [columns,rows] returns full nonempty cells, preserving animation anchors. Irregular sheets use connected pixel groups; decorative labels and complex backgrounds may need manual correction. Returns exact source-pixel xywh crops, inferred key/tolerance, and count.",
            &["project_id","layer_id"],
            json!({"project_id":id,"layer_id":id,
                "grid":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer","minimum":1,"maximum":128}},
                "auto_grid":{"type":"boolean"},
                "color_key":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}},
                "tolerance":{"type":"integer","minimum":0,"maximum":255},
                "join_gap":{"type":"integer","minimum":0,"maximum":16},
                "min_pixels":{"type":"integer","minimum":1,"maximum":10000},
                "min_side":{"type":"integer","minimum":1,"maximum":128}})),
        catalog::tool("sprite_pose_add",
            "Insert one selected source-pixel [x,y,width,height] rectangle as an actual lossless PNG image layer. Optional nearest-neighbor scale and RGB key. Source sheet preserved, hidden by default. Use sprite_sheet_detect to discover suggestions or provide an exact manual rectangle. No joint-rig generation. validate_only encodes without timeline changes.",
            &["project_id","layer_id","rect"],
            json!({"project_id":id,"layer_id":id,
                "rect":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0,"maximum":8192}},
                "name":{"type":"string","maxLength":180},"scale":{"type":"integer","minimum":1,"maximum":8},
                "color_key":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}},
                "tolerance":{"type":"integer","minimum":0,"maximum":255},"hide_sheet":{"type":"boolean"},
                "frame":{"type":"integer","minimum":0},"validate_only":{"type":"boolean"}})),
        catalog::tool("sprite_animation_create",
            "Compile selected pixel rectangles from an existing still-image sheet in exact sequence order into a real native GIF media layer. Repeat rectangles for holds, specify fps (1–60), integer nearest-neighbor pixel scale (1–8), and optional RGB color key plus tolerance. Preserves the source sheet, hidden by default. Playback defaults to loop; set playback=once to hold the final pose after the first pass. Adjust ordinary layer timing and speed. validate_only encodes and verifies without changing the project.",
            &["project_id","layer_id","frames"],
            json!({"project_id":id,"layer_id":id,"name":{"type":"string","maxLength":180},
                "frames":{"type":"array","minItems":1,"maxItems":sprite_animation::MAX_FRAMES,
                    "items":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0,"maximum":8192}}},
                "fps":{"type":"integer","minimum":1,"maximum":60},
                "scale":{"type":"integer","minimum":1,"maximum":8},
                "color_key":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}},
                "tolerance":{"type":"integer","minimum":0,"maximum":255},
                "hide_sheet":{"type":"boolean"},"frame":{"type":"integer","minimum":0},"validate_only":{"type":"boolean"},
                "playback":{"type":"string","enum":["loop","once"]}})),
    ]
}

pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    let project = checked_active_project(a)?;
    let mut state = workspace::editor(project)?;
    let source_id = a["layer_id"].as_str().ok_or("Missing layer ID")?;
    if matches!(name, "sprite_playback_get" | "sprite_playback_set") {
        let layer = crate::state::find_layer(&state.layers, source_id).ok_or("Unknown layer ID")?;
        if !media_actions::is_gif_layer(layer) { return Err("Choose an animated GIF media layer".into()); }
        let current = layer.media_display.gif_playback;
        let project_id = state.project.id.clone();
        if name == "sprite_playback_get" {
            return Ok(json!({"project_id":project_id,"layer_id":source_id,"playback":current,"loop":current==GifPlayback::Loop}));
        }
        let mode: GifPlayback = serde_json::from_value(a["playback"].clone()).map_err(|_|"Invalid GIF playback mode")?;
        let validate = a["validate_only"] == true;
        let changed = media_actions::set_gif_playback(&mut state, source_id, mode, validate)?;
        if changed && !validate { workspace::save(state)?; }
        return Ok(json!({"project_id":project_id,"layer_id":source_id,"playback":mode,
            "loop":mode==GifPlayback::Loop,"changed":changed,"committed":changed&&!validate,"source_preserved":true}));
    }
    let image=if name=="sprite_sheet_detect" {sprite_animation::detection_source(&state,source_id)?}
        else{sprite_animation::source(&state,source_id)?};
    let dimensions = [image.width(), image.height()];
    if name == "sprite_sheet_inspect" {
        return Ok(json!({"project_id":state.project.id,"layer_id":source_id,
            "dimensions":dimensions,"crop_coordinates":"source_pixels_xywh","max_frames":sprite_animation::MAX_FRAMES,"max_candidates":sprite_animation::detect::MAX_CANDIDATES,
            "suggested_grid":sprite_animation::detect::suggest_grid(&image)}));
    }
    let option = |key: &str, default: u64, range: std::ops::RangeInclusive<u64>| -> Result<u64, String> {
        let val = if a.get(key).is_some() { a[key].as_u64().ok_or_else(||format!("Invalid {key}"))? } else { default };
        if range.contains(&val) { Ok(val) } else { Err(format!("Invalid {key}")) }
    };
    let color_key = a.get("color_key").map(|v| serde_json::from_value::<[u8;3]>(v.clone()).map_err(|e|format!("Invalid color key: {e}"))).transpose()?;
    if name=="sprite_sheet_detect" {
        let grid:Option<[u32;2]>=a.get("grid").map(|v|serde_json::from_value(v.clone()).map_err(|e|format!("Invalid grid: {e}"))).transpose()?;
        let grid=grid.or_else(||if a["auto_grid"].as_bool().unwrap_or(true){sprite_animation::detect::suggest_grid(&image)}else{None});
        let result=sprite_animation::detect::detect(&image,sprite_animation::detect::Options{
            grid,color_key,tolerance:option("tolerance",12,0..=255)? as u8,
            join_gap:option("join_gap",2,0..=16)? as u32,min_pixels:option("min_pixels",4,1..=10000)? as u32,
            min_side:option("min_side",1,1..=128)? as u32,
        })?;
        let candidates:Vec<_>=result.candidates.iter().enumerate().map(|(i,rect)|json!({"id":i,"rect":rect})).collect();
        return Ok(json!({"project_id":state.project.id,"source_layer_id":source_id,"dimensions":dimensions,
            "mode":if grid.is_some(){"grid_nonempty"}else{"connected_components"},"grid":grid,
            "count":candidates.len(),"candidates":candidates,"color_key":result.color_key,
            "inferred_key":result.inferred_key,"tolerance":result.tolerance,
            "approximate":grid.is_none(),"created_layers":0}));
    }
    let pose=name=="sprite_pose_add";
    let playback: GifPlayback = a.get("playback").map(|value|serde_json::from_value(value.clone()).map_err(|_|"Invalid GIF playback mode")).transpose()?.unwrap_or_default();
    let frames=if pose{
        vec![serde_json::from_value(a["rect"].clone()).map_err(|e|format!("Invalid sprite pose rectangle: {e}"))?]
    }else{
        serde_json::from_value(a["frames"].clone()).map_err(|e|format!("Invalid sprite frame rectangles: {e}"))?
    };
    let recipe = Recipe {
        frames,
        fps: option("fps",12,1..=60)? as u32,
        scale: option("scale",1,1..=8)? as u32,
        color_key,
        tolerance: option("tolerance",0,0..=255)? as u8,
    };
    let encoded=if pose{
        sprite_animation::encode_pose(&image,recipe.frames[0],recipe.scale,recipe.color_key,recipe.tolerance)?
    }else{sprite_animation::encode(&image, &recipe)?};
    drop(image);
    let mut result = json!({"project_id":state.project.id,"source_layer_id":source_id,
        "format":if pose{"image/png"}else{"image/gif"},"loop":!pose&&playback==GifPlayback::Loop,"playback":if pose{None}else{Some(playback)},"frame_count":recipe.frames.len(),"fps":if pose{0}else{recipe.fps},
        "dimensions":encoded.dimensions,"period_ms":encoded.period_ms,"bytes":encoded.bytes.len(),
        "committed":false,"source_preserved":true});
    if a["validate_only"] == true { return Ok(result); }
    if let Some(frame) = a.get("frame") {
        let frame = frame.as_u64().ok_or("Invalid frame")?;
        if frame > state.project.duration_frames { return Err("Frame outside project".into()); }
        state.seek_frame(frame as i64);
    }
    let hide = a["hide_sheet"].as_bool().unwrap_or(true);
    let label = a["name"].as_str().unwrap_or(if pose{"Sprite pose"}else{"Sprite animation"});
    let id = sprite_animation::insert(&eframe::egui::Context::default(),&mut state,source_id,label,encoded,hide)?;
    if !pose {
        // Creation is already one history transaction. Apply initial mode
        // before saving so undo never creates an intermediate looping layer.
        crate::state::find_layer_mut(&mut state.layers, &id).unwrap().media_display.gif_playback = playback;
    }
    workspace::save(state)?;
    result["layer_id"] = json!(id);
    result["committed"] = json!(true);
    result["source_hidden"] = json!(hide);
    Ok(result)
}

#[cfg(test)]
pub(super) fn exercise(tool: &mut impl FnMut(&'static str, Value) -> Value) {
    use base64::Engine;
    let p = tool("project_create",json!({"title":"Sprite sequence fixture","width":64,"height":64,"fps":30}))["id"].clone();
    let image = image::RgbaImage::from_fn(8,4,|x,y|image::Rgba(if y==0||y==3||x==0||x==3||x==4||x==7{[0,0,0,0]}else if x<4{[255,0,0,255]}else{[0,0,255,255]}));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image).write_to(&mut bytes,image::ImageFormat::Png).unwrap();
    let src=tool("image_add",json!({"project_id":p,"name":"Sheet","data_url":format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(bytes.into_inner()))}))["layer_id"].clone();
    let inspect=tool("sprite_sheet_inspect",json!({"project_id":p,"layer_id":src}));
    assert_eq!(inspect["dimensions"],json!([8,4]));
    let detected=tool("sprite_sheet_detect",json!({"project_id":p,"layer_id":src,"grid":[2,1]}));
    assert_eq!(detected["count"],2);
    assert_eq!(detected["candidates"][1]["rect"],json!([4,0,4,4]));
    assert_eq!(detected["created_layers"],0);
    let still=tool("sprite_pose_add",json!({"project_id":p,"layer_id":src,"rect":[4,0,4,4],"scale":2,"hide_sheet":false}));
    assert_eq!(still["committed"],true);
    let pose=tool("layer_get",json!({"project_id":p,"layer_id":still["layer_id"]}));
    assert!(pose["source"].as_str().unwrap().starts_with("data:image/png;base64,"));

    let args=json!({"project_id":p,"layer_id":src,"frames":[[4,0,4,4],[0,0,4,4]],"fps":10,"scale":2});
    let mut validate = args.clone();
    validate["validate_only"]=json!(true);
    let v=tool("sprite_animation_create",validate);
    assert_eq!(v["committed"],false);
    assert_eq!(v["period_ms"],200);
    let created=tool("sprite_animation_create",args);
    assert_eq!(created["committed"],true);
    let layer=tool("layer_get",json!({"project_id":p,"layer_id":created["layer_id"]}));
    assert!(layer["source"].as_str().unwrap().starts_with("data:image/gif;base64,"));
    assert_eq!(created["dimensions"],json!([8,8]));
    assert_eq!(tool("layer_get",json!({"project_id":p,"layer_id":src}))["visible"],false);

    let id = created["layer_id"].clone();
    let source_uri = layer["source"].clone();
    assert_eq!(tool("sprite_playback_get",json!({"project_id":p,"layer_id":id}))["playback"], "loop");
    let preview=|tool:&mut dyn FnMut(&'static str,Value)->Value,frame| {
        tool("frame_preview",json!({"project_id":p,"frame":frame,"max_size":64}))["data_url"].clone()
    };
    let first=preview(tool,0);
    let last=preview(tool,3);
    assert_ne!(first,last,"Two source poses must render differently");
    assert_eq!(preview(tool,6),first,"Loop wraps on the next cycle");
    let planned=tool("sprite_playback_set",json!({"project_id":p,"layer_id":id,"playback":"once","validate_only":true}));
    assert_eq!(planned["changed"],true);
    assert_eq!(planned["committed"],false);
    assert_eq!(tool("sprite_playback_get",json!({"project_id":p,"layer_id":id}))["playback"],"loop");
    assert_eq!(tool("sprite_playback_set",json!({"project_id":p,"layer_id":id,"playback":"once"}))["committed"],true);
    // Every MCP call reloads the real persisted project. Seek late directly,
    // then backward to the source start: preview and export share the decoder.
    assert_eq!(preview(tool,60),last);
    assert_eq!(preview(tool,6),last);
    assert_eq!(preview(tool,0),first);
    assert_eq!(tool("layer_get",json!({"project_id":p,"layer_id":id}))["source"],source_uri);
    assert_eq!(tool("sprite_playback_get",json!({"project_id":p,"layer_id":id}))["playback"],"once");
    assert_eq!(tool("sprite_playback_set",json!({"project_id":p,"layer_id":id,"playback":"loop"}))["committed"],true);
    assert_eq!(preview(tool,6),first);
}
