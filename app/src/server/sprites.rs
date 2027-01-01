//! Sprite-sheet compiler exposed through the same guarded editing bridge.
use super::*;
use crate::sprite_animation::{self, Recipe};

pub(super) fn handles(name: &str) -> bool {
    matches!(name, "sprite_sheet_inspect" | "sprite_animation_create")
}

pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    vec![
        catalog::tool("sprite_sheet_inspect",
            "Inspect the actual dimensions of an existing still-image atlas layer. Sprite Animator uses pixel crop rectangles [x,y,width,height].",
            &["project_id","layer_id"],
            json!({"project_id":id,"layer_id":id})),
        catalog::tool("sprite_animation_create",
            "Compile selected pixel rectangles from an existing still-image sheet in exact sequence order into a real looping GIF media layer. Repeat rectangles for holds, specify fps (1–60), integer nearest-neighbor pixel scale (1–8), and optional RGB color key plus tolerance. Preserves the source sheet, hidden by default. GIF loops for the layer's length; adjust the ordinary layer timing and speed. validate_only encodes and verifies without changing the project.",
            &["project_id","layer_id","frames"],
            json!({"project_id":id,"layer_id":id,"name":{"type":"string","maxLength":180},
                "frames":{"type":"array","minItems":1,"maxItems":sprite_animation::MAX_FRAMES,
                    "items":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0,"maximum":8192}}},
                "fps":{"type":"integer","minimum":1,"maximum":60},
                "scale":{"type":"integer","minimum":1,"maximum":8},
                "color_key":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}},
                "tolerance":{"type":"integer","minimum":0,"maximum":255},
                "hide_sheet":{"type":"boolean"},"frame":{"type":"integer","minimum":0},"validate_only":{"type":"boolean"}})),
    ]
}

pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    let project = checked_active_project(a)?;
    let mut state = workspace::editor(project)?;
    let source_id = a["layer_id"].as_str().ok_or("Missing sprite sheet ID")?;
    let image = sprite_animation::source(&state, source_id)?;
    let dimensions = [image.width(), image.height()];
    if name == "sprite_sheet_inspect" {
        return Ok(json!({"project_id":state.project.id,"layer_id":source_id,
            "dimensions":dimensions,"crop_coordinates":"source_pixels_xywh","max_frames":sprite_animation::MAX_FRAMES}));
    }
    let option = |key: &str, default: u64, range: std::ops::RangeInclusive<u64>| -> Result<u64, String> {
        let val = if a.get(key).is_some() { a[key].as_u64().ok_or_else(||format!("Invalid {key}"))? } else { default };
        if range.contains(&val) { Ok(val) } else { Err(format!("Invalid {key}")) }
    };
    let recipe = Recipe {
        frames: serde_json::from_value(a["frames"].clone()).map_err(|e|format!("Invalid sprite frame rectangles: {e}"))?,
        fps: option("fps",12,1..=60)? as u32,
        scale: option("scale",1,1..=8)? as u32,
        color_key: a.get("color_key").map(|v| serde_json::from_value(v.clone()).map_err(|e|format!("Invalid color key: {e}"))).transpose()?,
        tolerance: option("tolerance",0,0..=255)? as u8,
    };
    let encoded = sprite_animation::encode(&image, &recipe)?;
    drop(image);
    let mut result = json!({"project_id":state.project.id,"source_layer_id":source_id,
        "format":"image/gif","loop":true,"frame_count":recipe.frames.len(),"fps":recipe.fps,
        "dimensions":encoded.dimensions,"period_ms":encoded.period_ms,"bytes":encoded.bytes.len(),
        "committed":false,"source_preserved":true});
    if a["validate_only"] == true { return Ok(result); }
    if let Some(frame) = a.get("frame") {
        let frame = frame.as_u64().ok_or("Invalid frame")?;
        if frame > state.project.duration_frames { return Err("Frame outside project".into()); }
        state.seek_frame(frame as i64);
    }
    let hide = a["hide_sheet"].as_bool().unwrap_or(true);
    let label = a["name"].as_str().unwrap_or("Sprite animation");
    let id = sprite_animation::insert(&eframe::egui::Context::default(),&mut state,source_id,label,encoded,hide)?;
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
    let image = image::RgbaImage::from_fn(8,4,|x,_|image::Rgba(if x<4{[255,0,0,255]}else{[0,0,255,255]}));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image).write_to(&mut bytes,image::ImageFormat::Png).unwrap();
    let src=tool("image_add",json!({"project_id":p,"name":"Sheet","data_url":format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(bytes.into_inner()))}))["layer_id"].clone();
    let inspect=tool("sprite_sheet_inspect",json!({"project_id":p,"layer_id":src}));
    assert_eq!(inspect["dimensions"],json!([8,4]));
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
}
