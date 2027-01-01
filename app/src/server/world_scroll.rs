//! MCP access to the exact same native World Scroll settings as the inspector.
use super::*;
use crate::{state, world_scroll as native};

pub(super) fn handles(name: &str) -> bool {
    matches!(name, "world_scroll_get" | "world_scroll_set")
}

pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    vec![
        catalog::tool("world_scroll_get",
            "Read editable 2D horizontal image/GIF loop settings (null when disabled). Exact active project and layer required.",
            &["project_id","layer_id"],
            json!({"project_id":id,"layer_id":id})),
        catalog::tool("world_scroll_set",
            "Set a non-destructive scrolling image/GIF layer. Continuous clip-local horizontal UV loop, no duplicated layers or keyframes. Positive rate moves scenery left, negative rate right, in source tiles per second; rate 0 holds. Any finite rate is accepted without an arbitrary speed cap, but extremely fast motion can alias at the project FPS. Tiles is the number of repetitions across the existing image box. Use different rates for parallax; leave character layers unscrolled. Use a seamless source tile and fit it to the frame. Phase from 0 to 1, pixel_snap quantizes source movement. camera_extend=true (default) repeats the scenery horizontally beyond the original bounds only through an active 2D camera; false preserves the original box. enabled=false restores original media; validate_only does not save. Preview actual frames.",
            &["project_id","layer_id"],
            json!({"project_id":id,"layer_id":id,"rate":{"type":"number"},
                "phase":{"type":"number","minimum":0,"maximum":1},"tiles":{"type":"integer","minimum":1,"maximum":16},
                "pixel_snap":{"type":"boolean"},"camera_extend":{"type":"boolean"},"enabled":{"type":"boolean"},"validate_only":{"type":"boolean"}})),
    ]
}

pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    let mut s = workspace::editor(checked_active_project(a)?)?;
    let id = a["layer_id"].as_str().ok_or("Missing layer ID")?;
    let l = state::find_layer(&s.layers, id).ok_or("Unknown layer ID")?;
    let current = l.media_display.world_scroll;
    let usable = native::usable(l);
    if name == "world_scroll_get" {
        return Ok(json!({"project_id":s.project.id,"layer_id":id,"settings":current,"usable":usable}));
    }
    if name != "world_scroll_set" {
        return Err("Unknown World Scroll tool".into());
    }
    let mut cfg = current.unwrap_or_default();
    if let Some(rate) = a.get("rate") {
        cfg.rate = rate.as_f64().filter(|n| n.is_finite())
            .ok_or("World Scroll rate must be a finite number")?;
    }
    if let Some(n) = a["phase"].as_f64() { cfg.phase = n as f32; }
    if let Some(n) = a["tiles"].as_u64() { cfg.tiles = u8::try_from(n).map_err(|_| "Invalid tile count")?; }
    if let Some(b) = a["pixel_snap"].as_bool() { cfg.pixel_snap = b; }
    if let Some(b) = a["camera_extend"].as_bool() { cfg.camera_extend = b; }
    let settings = if a["enabled"] == false { None } else { Some(cfg) };
    if settings.is_none() && ["rate","phase","tiles","pixel_snap","camera_extend"].iter().any(|k| a.get(*k).is_some()) {
        return Err("Use enabled=false without other World Scroll settings".into());
    }
    let validate = a["validate_only"] == true;
    let changed = native::configure(&mut s, id, settings, validate)?;
    let project = s.project.id.clone();
    if changed && !validate {
        workspace::save(s)?;
    }
    Ok(json!({"project_id":project,"layer_id":id,"settings":settings,
        "committed":changed&&!validate,"changed":changed,"source_preserved":true,"next_step":"project_preview"}))
}

pub(super) fn example(name: &str) -> Value {
    if name == "world_scroll_set" {
        json!({"project_id":"project-id","layer_id":"world-image-id","rate":0.6,
            "tiles":2,"pixel_snap":true,"validate_only":true})
    } else {
        json!({"project_id":"project-id","layer_id":"world-image-id"})
    }
}

#[cfg(test)]
pub(super) fn exercise(tool: &mut impl FnMut(&'static str, Value) -> Value) {
    use base64::Engine;
    let p = tool("project_create", json!({"title":"World fixture","width":64,"height":64,"fps":30}))["id"].clone();
    let im = image::RgbaImage::from_fn(64, 64, |x, _| image::Rgba(
        if x < 32 { [240, 10, 20, 255] } else { [10, 20, 240, 255] }
    ));
    let mut bytes = std::io::Cursor::new(Vec::new());
    im.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let src = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes.into_inner()));
    let id = tool("image_add", json!({"project_id":p,"name":"World strip","data_url":src}))["layer_id"].clone();
    let before = tool("frame_preview", json!({"project_id":p,"frame":0,"max_size":64}));
    assert_eq!(tool("world_scroll_set",json!({"project_id":p,"layer_id":id,"rate":0.5,"validate_only":true}))["committed"], false);
    assert!(tool("world_scroll_get",json!({"project_id":p,"layer_id":id}))["settings"].is_null());
    assert_eq!(tool("world_scroll_set",json!({"project_id":p,"layer_id":id,"rate":100.5,"pixel_snap":true}))["committed"], true);
    assert_eq!(tool("world_scroll_get",json!({"project_id":p,"layer_id":id}))["settings"]["rate"], 100.5);
    assert_eq!(tool("world_scroll_get",json!({"project_id":p,"layer_id":id}))["settings"]["camera_extend"], true);
    assert_eq!(tool("world_scroll_set",json!({"project_id":p,"layer_id":id,"camera_extend":false}))["committed"], true);
    assert_eq!(tool("world_scroll_get",json!({"project_id":p,"layer_id":id}))["settings"]["camera_extend"], false);
    assert_eq!(tool("layer_get", json!({"project_id":p,"layer_id":id}))["source"], src);
    let a = tool("frame_preview",json!({"project_id":p,"frame":0,"max_size":64}));
    let b = tool("frame_preview",json!({"project_id":p,"frame":30,"max_size":64}));
    let c = tool("frame_preview",json!({"project_id":p,"frame":60,"max_size":64}));
    assert_ne!(a["data_url"], b["data_url"]);
    assert_eq!(a["data_url"], c["data_url"]);
    assert_eq!(tool("world_scroll_set",json!({"project_id":p,"layer_id":id,"rate":-123456.789123}))["committed"], true);
    assert_eq!(tool("world_scroll_get",json!({"project_id":p,"layer_id":id}))["settings"]["rate"], -123456.789123);
    assert_eq!(tool("world_scroll_set",json!({"project_id":p,"layer_id":id,"enabled":false}))["committed"], true);
    let removed = tool("frame_preview",json!({"project_id":p,"frame":0,"max_size":64}));
    assert_eq!(removed["data_url"], before["data_url"]);
}
