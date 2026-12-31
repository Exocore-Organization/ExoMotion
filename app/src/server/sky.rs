use super::*;
use crate::sky as native;
pub(super) fn handles(n: &str) -> bool {
    matches!(
        n,
        "sky_presets_list" | "sky_replacement_get" | "sky_replacement_set" | "sky_mask_refine"
    )
}
pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    let preset =
        json!({"type":"string","enum":native::PRESETS.iter().map(|p|p.id).collect::<Vec<_>>()});
    vec![
        catalog::tool("sky_presets_list","List the original offline sky library, grouped by category. Use stable preset IDs in sky_replacement_set for image/video, or scene3d_edit sky for native 3D.",&[],json!({"category":{"type":"string"}})),
        catalog::tool("sky_replacement_get","Inspect the current non-destructive sky configuration for an existing image/video layer.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id})),
        catalog::tool("sky_replacement_set","Set an editable sky replacement on an existing image or video layer. Conservative top-connected color/texture mask; decoded video frames use bounded temporal analysis. Not semantic AI or guaranteed perfect segmentation. Settings persist; source and audio are unchanged. Set enabled=false to restore original. Use project_preview to confirm actual visible results (including frames at cuts). validate_only checks configuration without mutation.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"preset":preset,"sensitivity":{"type":"number","minimum":0,"maximum":1},"strength":{"type":"number","minimum":0,"maximum":1},"enabled":{"type":"boolean"},"analysis":{"type":"string","enum":["fast","deep"]},"lighting":{"type":"number","minimum":0,"maximum":1},"validate_only":{"type":"boolean"}})),
        catalog::tool("sky_mask_refine","Edit persistent source-space sky mask strokes without overwriting source. add_sky replaces missed areas; restore brings original foreground back. Diameter is a fraction of the shorter source axis, normalized points, optional hardness. For video require inclusive clip-local start/end frame; whole_clip true explicitly allows unscoped strokes. Use action append, replace, clear, validate_only. Verify actual frames and cuts.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"action":{"type":"string","enum":["append","replace","clear"]},"whole_clip":{"type":"boolean"},"strokes":{"type":"array","maxItems":64,"items":{"type":"object","additionalProperties":false,"required":["mode","diameter","points"],"properties":{"mode":{"type":"string","enum":["add_sky","restore"]},"diameter":{"type":"number","minimum":0.001,"maximum":0.5},"hardness":{"type":"number","minimum":0,"maximum":1},"points":{"type":"array","minItems":1,"maxItems":96,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":0,"maximum":1}}},"start_frame":{"type":"integer","minimum":0,"maximum":2147483647},"end_frame":{"type":"integer","minimum":0,"maximum":2147483647}}}},"validate_only":{"type":"boolean"}}))
    ]
}
pub(super) fn call(n: &str, a: &Value) -> Result<Value, String> {
    if n == "sky_presets_list" {
        let cat = a["category"].as_str();
        let list = native::PRESETS
            .iter()
            .filter(|p| cat.is_none_or(|c| p.category.eq_ignore_ascii_case(c)))
            .map(|p| json!({"id":p.id,"name":p.name,"category":p.category,"lighting_condition":native::condition(p.id).label()}))
            .collect::<Vec<_>>();
        return Ok(json!({"count":list.len(),"presets":list,"offline":true,"kind":"procedural"}));
    }
    let mut s = workspace::editor(checked_active_project(a)?)?;
    let id = a["layer_id"].as_str().ok_or("Missing layer_id")?;
    s.select_siblings(vec![id.to_owned()])?;
    let layer = s.selected().ok_or("Layer not found")?;
    if !native::usable(layer) {
        return Err("Sky Replacement requires an image or video".into());
    }
    let original = layer.sky_replacement.clone();
    let video = native::is_motion_media(layer);
    if n == "sky_replacement_get" {
        return Ok(
            json!({"project_id":s.project.id,"layer_id":id,"settings":original,"video":video}),
        );
    }
    if n == "sky_mask_refine" {
        let mut cfg = original
            .clone()
            .ok_or("Configure a sky preset before using the mask brush")?;
        let action = a["action"].as_str().unwrap_or("append");
        let strokes: Vec<crate::sky::brush::Stroke> = a
            .get("strokes")
            .map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()))
            .transpose()?
            .unwrap_or_default();
        crate::sky::brush::validate(&strokes)?;
        let last = (s.frame(layer.end_sec - layer.start_sec) - 1).max(0);
        if action != "clear" {
            if strokes.is_empty() {
                return Err("Append or replace requires at least one stroke".into());
            }
            for stroke in &strokes {
                if video {
                    if stroke.start_frame.is_none() && a["whole_clip"] != true {
                        return Err(
                            "Video brush requires clip-local frame range or whole_clip:true".into(),
                        );
                    }
                    if stroke.end_frame.is_some_and(|f| f > last) {
                        return Err("Sky mask frame range exceeds clip duration".into());
                    }
                } else if stroke.start_frame.is_some() {
                    return Err("Photo brush strokes cannot use video frames".into());
                }
            }
        }
        match action {
            "append" => cfg.strokes.extend(strokes),
            "replace" => cfg.strokes = strokes,
            "clear" => {
                if !strokes.is_empty() {
                    return Err("Clear accepts no strokes".into());
                }
                cfg.strokes.clear();
            }
            _ => return Err("Unknown sky mask action".into()),
        }
        let validate = a["validate_only"] == true;
        let count = cfg.strokes.len();
        let changed = native::configure(&mut s, id, Some(cfg.clone()), validate)?;
        let p = s.project.id.clone();
        if changed && !validate {
            workspace::save(s)?;
        }
        return Ok(
            json!({"project_id":p,"layer_id":id,"settings":cfg,"stroke_count":count,"committed":changed&&!validate,"changed":changed,"source_preserved":true,"render_verified":false,"next_step":"project_preview"}),
        );
    }
    let config = if a["enabled"] == false {
        None
    } else {
        let mut cfg = original
            .clone()
            .unwrap_or_else(|| native::replace::Settings {
                deep: true,
                lighting: 0.65,
                ..Default::default()
            });
        if let Some(p) = a["preset"].as_str() {
            cfg.preset = p.into();
        }
        if let Some(t) = a["sensitivity"].as_f64() {
            cfg.threshold = t as f32;
        }
        if let Some(v) = a["strength"].as_f64() {
            cfg.strength = v as f32;
        }
        if let Some(v) = a["lighting"].as_f64() {
            cfg.lighting = v as f32;
        }
        if let Some(analysis) = a["analysis"].as_str() {
            cfg.deep = analysis == "deep";
        }
        Some(cfg)
    };
    let validate = a["validate_only"] == true;
    let changed = native::configure(&mut s, id, config.clone(), validate)?;
    let p = s.project.id.clone();
    if !validate && changed {
        workspace::save(s)?;
    }
    Ok(
        json!({"project_id":p,"layer_id":id,"settings":config,"changed":changed,"committed":!validate&&changed,"source_preserved":true,"video":video,"render_verified":false,"next_step":"project_preview"}),
    )
}
pub(super) fn example(n: &str) -> Value {
    match n {
        "sky_presets_list" => json!({"category":"Sunset"}),
        "sky_replacement_get" => json!({"project_id":"project-id","layer_id":"media-id"}),
        "sky_mask_refine" => {
            json!({"project_id":"project-id","layer_id":"media-id","action":"append","strokes":[{"mode":"add_sky","diameter":0.04,"hardness":0.9,"points":[[0.25,0.1],[0.29,0.1]]}],"validate_only":true})
        }
        _ => {
            json!({"project_id":"project-id","layer_id":"media-id","preset":"sunset-peach","sensitivity":0.5,"strength":1.0,"lighting":0.65})
        }
    }
}
#[cfg(test)]
pub(super) fn exercise(tool: &mut impl FnMut(&'static str, Value) -> Value) {
    use base64::Engine;
    let list = tool("sky_presets_list", json!({}));
    assert_eq!(list["count"], 42);
    let p = tool(
        "project_create",
        json!({"title":"Sky fixture","width":128,"height":80,"fps":24}),
    )["id"]
        .clone();
    let im = image::RgbaImage::from_fn(128, 80, |x, y| {
        image::Rgba(if y >= 55 || ((45..70).contains(&x) && y > 26) {
            [115, 68, 41, 255]
        } else {
            [45, 121, 211, 255]
        })
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(im)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    let src = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    );
    let id = tool(
        "image_add",
        json!({"project_id":p,"name":"Sky scene","data_url":src}),
    )["layer_id"]
        .clone();
    let before = tool(
        "frame_preview",
        json!({"project_id":p,"frame":0,"max_size":128}),
    );
    assert_eq!(
        tool(
            "sky_replacement_set",
            json!({"project_id":p,"layer_id":id,"preset":"sunset-peach","lighting":0.0,"validate_only":true})
        )["committed"],
        false
    );
    assert!(
        tool("sky_replacement_get", json!({"project_id":p,"layer_id":id}))["settings"].is_null()
    );
    assert_eq!(
        tool(
            "sky_replacement_set",
            json!({"project_id":p,"layer_id":id,"preset":"sunset-peach","lighting":0.0})
        )["committed"],
        true
    );
    assert_eq!(
        tool("sky_replacement_get", json!({"project_id":p,"layer_id":id}))["settings"]["preset"],
        "sunset-peach"
    );
    let after = tool(
        "frame_preview",
        json!({"project_id":p,"frame":0,"max_size":128}),
    );
    assert_ne!(
        before["data_url"], after["data_url"],
        "Expected different actual render"
    );
    assert_eq!(tool("layer_get", json!({"layer_id":id}))["source"], src);
    let strokes = json!([{"mode":"restore","diameter":0.18,"hardness":1.0,"points":[[0.15,0.15]]},{"mode":"add_sky","diameter":0.18,"hardness":1.0,"points":[[0.5,0.84]]}]);
    let trial = tool(
        "sky_mask_refine",
        json!({"project_id":p,"layer_id":id,"strokes":strokes,"validate_only":true}),
    );
    assert_eq!(trial["committed"], false);
    let committed = tool(
        "sky_mask_refine",
        json!({"project_id":p,"layer_id":id,"strokes":strokes}),
    );
    assert_eq!(committed["stroke_count"], 2);
    let edited = tool(
        "frame_preview",
        json!({"project_id":p,"frame":0,"max_size":128}),
    );
    let decode = |v: &Value| {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(v["data_url"].as_str().unwrap().split_once(',').unwrap().1)
            .unwrap();
        image::load_from_memory(&bytes).unwrap().into_rgba8()
    };
    let b = decode(&before);
    let a = decode(&after);
    let m = decode(&edited);
    assert_eq!(m.get_pixel(19, 12), b.get_pixel(19, 12));
    assert_ne!(a.get_pixel(19, 12), m.get_pixel(19, 12));
    assert_ne!(m.get_pixel(64, 67), b.get_pixel(64, 67));
    assert_eq!(a.get_pixel(110, 70), m.get_pixel(110, 70));
    tool(
        "sky_mask_refine",
        json!({"project_id":p,"layer_id":id,"action":"clear"}),
    );
    assert_eq!(
        tool(
            "frame_preview",
            json!({"project_id":p,"frame":0,"max_size":128})
        )["data_url"],
        after["data_url"]
    );

    tool(
        "sky_replacement_set",
        json!({"project_id":p,"layer_id":id,"lighting":0.65}),
    );
    let graded = tool(
        "frame_preview",
        json!({"project_id":p,"frame":0,"max_size":128}),
    );
    let g = decode(&graded);
    assert_ne!(
        g.get_pixel(100, 70),
        a.get_pixel(100, 70),
        "Scene lighting must actually affect the foreground"
    );
    tool(
        "sky_replacement_set",
        json!({"project_id":p,"layer_id":id,"lighting":0.0}),
    );
    assert_eq!(
        tool(
            "frame_preview",
            json!({"project_id":p,"frame":0,"max_size":128})
        )["data_url"],
        after["data_url"]
    );
    tool(
        "sky_replacement_set",
        json!({"project_id":p,"layer_id":id,"enabled":false}),
    );
    assert_eq!(
        before["data_url"],
        tool(
            "frame_preview",
            json!({"project_id":p,"frame":0,"max_size":128})
        )["data_url"]
    );
}
