use super::*;
use crate::image_studio::{self, Operation};
pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        "image_remove_background"
            | "image_remove_character"
            | "image_enhance"
            | "image_mask_refine"
    )
}
pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    let point = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":0,"maximum":1}});
    let outline = json!({"type":"array","maxItems":48,"items":point});
    vec![
        catalog::tool("image_remove_background","Create a new editable transparent subject layer from an embedded still (PNG/JPEG/WebP), preserving original hidden. Local CPU segmentation uses color/spatial graph cut, optional manual outline for complex art; a portrait outline is reused when available. No neural segmentation claim.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"outline":outline,"validate_only":{"type":"boolean"}})),
        catalog::tool("image_remove_character","Create a new background-only layer from an embedded still, filling the selected subject hole using bounded local context inpainting. Original retained hidden. Optional normalized outline (3–48 points) guides mask; hidden background is approximated, not recovered. fill_mode=rebuild creates an entirely new defocused background from visible palette, not old architecture.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"outline":outline,"fill_mode":{"type":"string","enum":["context","rebuild"]},"validate_only":{"type":"boolean"}})),
        catalog::tool("image_mask_refine","Refine a transparent cutout's actual mask using Erase or Restore brush strokes. Coordinates are normalized to source image, diameter in source pixels (1–512), hardness 0–1. Restore uses the preserved original, never invents pixels. Updates the same cutout atomically with undo history.",&["project_id","layer_id","strokes"],json!({"project_id":id,"layer_id":id,"strokes":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","additionalProperties":false,"required":["mode","diameter","points"],"properties":{"mode":{"type":"string","enum":["erase","restore"]},"diameter":{"type":"number","minimum":1,"maximum":512},"hardness":{"type":"number","minimum":0,"maximum":1},"points":{"type":"array","minItems":1,"maxItems":128,"items":point}}}},"validate_only":{"type":"boolean"}})),
        catalog::tool("image_enhance","Create a new enhanced embedded image layer with edge-aware denoising, controlled detail and optional 2x alpha-aware resampling. Lossless WebP result. Not neural super-resolution. Original preserved.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"scale":{"type":"integer","enum":[1,2]},"strength":{"type":"number","minimum":0,"maximum":1},"validate_only":{"type":"boolean"}})),
    ]
}
pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    let mut s = workspace::editor(checked_active_project(a)?)?;
    let id = a["layer_id"].as_str().ok_or("Missing image layer ID")?;
    if name == "image_mask_refine" {
        let strokes: Vec<crate::image_studio::mask_refine::Stroke> =
            serde_json::from_value(a["strokes"].clone()).map_err(|e| e.to_string())?;
        let validate = a["validate_only"] == true;
        let dims = crate::image_studio::mask_refine::apply_strokes(&mut s, id, &strokes, validate)?;
        let p = s.project.id.clone();
        if !validate {
            workspace::save(s)?;
        }
        return Ok(
            json!({"project_id":p,"layer_id":id,"committed":!validate,"dimensions":dims,"strokes":strokes.len(),"original_preserved":true}),
        );
    }
    let op = match name {
        "image_remove_background" => Operation::RemoveBackground,
        "image_remove_character" if a["fill_mode"] == "rebuild" => Operation::RebuildBackground,
        "image_remove_character" => Operation::RemoveCharacter,
        "image_enhance" => Operation::Enhance,
        _ => return Err("Unknown Image Studio operation".into()),
    };
    let outline: Vec<[f32; 2]> = a
        .get("outline")
        .map(|a| serde_json::from_value(a.clone()).map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or_default();
    let request = image_studio::request(
        &s,
        id,
        op,
        &outline,
        a["scale"].as_u64().unwrap_or(1) as u8,
        a["strength"].as_f64().unwrap_or(0.65) as f32,
    )?;
    let result = image_studio::process(request)?;
    let dimensions = result.dimensions;
    let guided = result.guided;
    let p = s.project.id.clone();
    let commit = a["validate_only"] != true;
    let new = if commit {
        let new = image_studio::commit(&mut s, result)?;
        workspace::save(s)?;
        Some(new)
    } else {
        None
    };
    Ok(
        json!({"project_id":p,"original_layer_id":id,"layer_id":new,"operation":op.label(),"dimensions":dimensions,"guided":guided,"committed":commit,"format":"image/webp","original_preserved":true,"algorithm":match op {Operation::RemoveBackground=>"bounded graph cut or guided polygon",Operation::RemoveCharacter=>"local context inpainting",Operation::RebuildBackground=>"new source-palette background",Operation::Enhance=>"edge-aware image enhancement"}}),
    )
}

#[cfg(test)]
pub(super) fn exercise(tool: &mut impl FnMut(&'static str, Value) -> Value) {
    use base64::Engine;
    let p = tool(
        "project_create",
        json!({"title":"Image Studio fixture","width":64,"height":64,"fps":24}),
    )["id"]
        .clone();
    let im = image::RgbaImage::from_fn(64, 64, |x, y| {
        image::Rgba(if (18..46).contains(&x) && (18..46).contains(&y) {
            [230, 160, 70, 255]
        } else {
            [30, 60, 180, 255]
        })
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(im)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    let src=tool("image_add",json!({"project_id":p,"name":"Subject","data_url":format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(out.into_inner()))}))["layer_id"].clone();
    let outline = json!([[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]);
    let cut = tool(
        "image_remove_background",
        json!({"project_id":p,"layer_id":src,"outline":outline}),
    );
    assert_eq!(cut["committed"], true);
    assert_ne!(cut["layer_id"], src);
    assert_eq!(cut["dimensions"], json!([64, 64]));
    let brush = tool(
        "image_mask_refine",
        json!({"project_id":p,"layer_id":cut["layer_id"],"strokes":[{"mode":"erase","diameter":12,"hardness":1.,"points":[[0.5,0.5]]},{"mode":"restore","diameter":8,"points":[[0.10,0.10]]}]}),
    );
    assert_eq!(brush["committed"], true);
    let refined = tool(
        "layer_get",
        json!({"project_id":p,"layer_id":cut["layer_id"]}),
    );
    let uri = refined["source"].as_str().unwrap();
    let im =
        crate::media::decode_image(&crate::media::raw(uri.split_once(',').unwrap().1).unwrap())
            .unwrap()
            .into_rgba8();
    assert_eq!(im.get_pixel(32, 32)[3], 0);
    assert_eq!(im.get_pixel(6, 6)[3], 255);
    let fill = tool(
        "image_remove_character",
        json!({"project_id":p,"layer_id":src,"outline":outline}),
    );
    assert_eq!(fill["committed"], true);
    assert_ne!(fill["layer_id"], src);
    assert_eq!(fill["dimensions"], json!([64, 64]));
    let rebuilt = tool(
        "image_remove_character",
        json!({"project_id":p,"layer_id":src,"outline":outline,"fill_mode":"rebuild"}),
    );
    assert_eq!(rebuilt["committed"], true);
    assert_eq!(rebuilt["dimensions"], json!([64, 64]));
    let up = tool(
        "image_enhance",
        json!({"project_id":p,"layer_id":src,"scale":2,"strength":0.4}),
    );
    assert_eq!(up["dimensions"], json!([128, 128]));
    assert_eq!(up["committed"], true);
}
