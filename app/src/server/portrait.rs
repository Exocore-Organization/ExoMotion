use super::*;
use crate::portrait::{self, Pose};
use crate::state;
pub(super) fn handles(n: &str) -> bool {
    matches!(
        n,
        "portrait_create"
            | "portrait_get"
            | "portrait_points_set"
            | "portrait_pose_set"
            | "portrait_motion"
            | "portrait_settings"
    )
}
pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    let frame = json!({"type":"integer","minimum":0,"maximum":2147483647});
    let pair = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":-1,"maximum":1}});
    let point = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":0,"maximum":1}});
    let pose = json!({"type":"object","additionalProperties":false,"properties":{"head":pair,"tilt":{"type":"number","minimum":-1,"maximum":1},"gaze":pair,"blink":{"type":"number","minimum":0,"maximum":1},"wink":{"type":"number","minimum":-1,"maximum":1},"mouth":pair,"hair":pair,"body":pair}});
    vec![
        catalog::tool("portrait_create","Create an editable native single-image portrait rig from an embedded still layer. Suggests adjustable face landmarks, preserves original image hidden on a separate track, and enables idle blink/breathing. No automatic limb segmentation or 3D tracking.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"validate_only":{"type":"boolean"}})),
        catalog::tool("portrait_get","Read the existing portrait rig, suggested normalized source landmarks, current controls and editable pose keys. Frame is absolute project frame.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"frame":frame})),
        catalog::tool("portrait_points_set","Set six explicit normalized image landmarks in order: head, left eye, right eye, mouth, hair, body. Optional face_size sets normalized width and height. No segmentation claim.",&["project_id","layer_id","points"],json!({"project_id":id,"layer_id":id,"points":{"type":"array","minItems":6,"maxItems":6,"items":point},"face_size":point,"validate_only":{"type":"boolean"}})),
        catalog::tool("portrait_pose_set","Set a full portrait pose on native 2D texture mesh. Omitted channels default neutral. A supplied absolute project frame authors a pose key. Without frame only unkeyed rest pose is editable. No voice or tracking.",&["project_id","layer_id","pose"],json!({"project_id":id,"layer_id":id,"pose":pose,"frame":frame,"validate_only":{"type":"boolean"}})),
        catalog::tool("portrait_motion","Generate native editable pose keys for yes/no/talk/look-around/laugh/sway/body-sway/shake/dance. Absolute frame bounds; refuses conflicting authored intervals. Talk is visual mouth movement, not audio lip sync.",&["project_id","layer_id","preset","start_frame","end_frame"],json!({"project_id":id,"layer_id":id,"preset":{"type":"string","enum":["yes","no","talk","look-around","laugh","sway","body-sway","shake","dance"]},"start_frame":frame,"end_frame":frame,"validate_only":{"type":"boolean"}})),
        catalog::tool("portrait_settings","Set idle/refined expressions, independent hair follow-through strength, and an optional normalized character outline (3–48 points, [] clears). At least one setting required.",&["project_id","layer_id"],json!({"project_id":id,"layer_id":id,"idle":{"type":"boolean"},"refined_expression":{"type":"boolean"},"hair_follow":{"type":"boolean"},"hair_strength":{"type":"number","minimum":0,"maximum":1},"motion_region":{"type":"array","maxItems":48,"items":point},"validate_only":{"type":"boolean"}})),
    ]
}
pub(super) fn call(n: &str, a: &Value) -> Result<Value, String> {
    let mut s = workspace::editor(checked_active_project(a)?)?;
    let mut id = a["layer_id"].as_str().ok_or("Missing layer ID")?.to_owned();
    let commit = a["validate_only"] != true;
    let fps = s.fps();
    let duration = s.project.duration_frames;
    if n == "portrait_create" {
        // Locate the requested sibling before the exact native duplication.
        let path = s.layers.iter().any(|l| l.id == id);
        if !path {
            return Err("Select a top-level still layer for portrait creation".into());
        }
        if let Some(new) = portrait::create(&mut s, &id)? {
            id = new;
        }
    } else {
        let l = state::find_layer_mut(&mut s.layers, &id).ok_or("Unknown portrait layer")?;
        if !portrait::usable(l) {
            return Err("Portrait requires a still image".into());
        }
        let r = l
            .portrait
            .as_mut()
            .ok_or("Layer has no portrait rig; call portrait_create first")?;
        let t = |field: &str| -> Result<f32, String> {
            let f = a[field]
                .as_u64()
                .ok_or_else(|| format!("Missing {field}"))?;
            let t = f as f32 / fps;
            if f >= duration || t < l.start_sec || t >= l.end_sec {
                return Err(format!("{field} outside portrait clip"));
            }
            Ok(t - l.start_sec)
        };
        match n {
            "portrait_get" => {}
            "portrait_points_set" => {
                let p = serde_json::from_value(a["points"].clone()).map_err(|e| e.to_string())?;
                let size = if a.get("face_size").is_some() {
                    Some(
                        serde_json::from_value(a["face_size"].clone())
                            .map_err(|e| e.to_string())?,
                    )
                } else {
                    None
                };
                r.set_points(p, size)?;
            }
            "portrait_pose_set" => {
                let p: Pose =
                    serde_json::from_value(a["pose"].clone()).map_err(|e| e.to_string())?;
                if !p.valid() {
                    return Err("Invalid pose".into());
                }
                if a.get("frame").is_some() {
                    r.put(t("frame")?, p)?
                } else if r.keys.is_empty() {
                    r.base = p
                } else {
                    return Err("Specify absolute frame for keyed portrait".into());
                }
            }
            "portrait_motion" => {
                r.motion(
                    a["preset"].as_str().unwrap(),
                    t("start_frame")?,
                    t("end_frame")?,
                )?;
            }
            "portrait_settings" => {
                if [
                    "idle",
                    "refined_expression",
                    "hair_follow",
                    "hair_strength",
                    "motion_region",
                ]
                .iter()
                .all(|k| a.get(*k).is_none())
                {
                    return Err("Provide at least one portrait setting".into());
                }
                if let Some(v) = a["idle"].as_bool() {
                    r.idle = v;
                }
                if let Some(v) = a["refined_expression"].as_bool() {
                    r.refined_expression = v;
                }
                if let Some(v) = a["hair_follow"].as_bool() {
                    r.hair_follow = v;
                }
                if let Some(v) = a["hair_strength"].as_f64() {
                    if !(0.0..=1.0).contains(&v) {
                        return Err("Hair strength outside 0–1".into());
                    }
                    r.hair_strength = v as f32;
                }
                if let Some(v) = a.get("motion_region") {
                    r.set_motion_region(
                        serde_json::from_value(v.clone()).map_err(|e| e.to_string())?,
                    )?;
                }
            }
            _ => return Err("Unknown portrait action".into()),
        }
    }
    if n == "portrait_points_set" {
        portrait::refresh_expressions(&mut s, &id)?;
    }
    let l = state::find_layer(&s.layers, &id).ok_or("Missing generated portrait")?;
    let r = l.portrait.as_ref().ok_or("Portrait not created")?;
    let frame = a["frame"]
        .as_u64()
        .unwrap_or_else(|| s.frame(s.playhead_sec).max(0) as u64);
    let time = (frame as f32 / fps - l.start_sec).max(0.);
    // Never send generated texture blobs in routine MCP metadata.
    let patches = r
        .patches
        .iter()
        .map(|p| json!({"feature":p.feature,"bounds":p.bounds,"encodedBytes":p.png.len()}))
        .collect::<Vec<_>>();
    let info = json!({"points":r.points,"face_size":r.face_size,"base":r.base,"keys":r.keys,"idle":r.idle,"estimated":r.estimated,"offset_sec":r.offset_sec,"refined_expression":r.refined_expression,"patches":patches,"hair_follow":r.hair_follow,"hair_strength":r.hair_strength,"motion_region":r.motion_region});
    let output = json!({"project_id":s.project.id,"layer_id":id,"name":l.name,"rig":info,"pose":r.sample(time,false),"committed":n!="portrait_get"&&commit,"deformation":"native 2D texture mesh + optional closed-expression artwork","tracking_supported":false});
    if commit && n != "portrait_get" {
        workspace::save(s)?;
    }
    Ok(output)
}

#[cfg(test)]
pub(super) fn exercise(tool: &mut impl FnMut(&'static str, Value) -> Value) {
    let p = tool(
        "project_create",
        json!({"title":"Portrait fixture","width":240,"height":240,"fps":24}),
    )["id"]
        .clone();
    let rgba = image::RgbaImage::from_fn(64, 64, |x, y| {
        image::Rgba(
            if (x as i32 - 32).pow(2) + (y as i32 - 27).pow(2) < 18 * 18 {
                [242, 191, 167, 255]
            } else {
                [33, 40, 70, 255]
            },
        )
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    use base64::Engine;
    let img=tool("image_add",json!({"project_id":p,"name":"Face","data_url":format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(out.into_inner()))}))["layer_id"].clone();
    let trial = tool(
        "portrait_create",
        json!({"project_id":p,"layer_id":img,"validate_only":true}),
    );
    assert_eq!(trial["committed"], false);
    let rig = tool("portrait_create", json!({"project_id":p,"layer_id":img}));
    assert_eq!(rig["committed"], true);
    let id = rig["layer_id"].clone();
    assert_ne!(img, id);
    let points = json!([
        [0.50, 0.32],
        [0.40, 0.37],
        [0.60, 0.37],
        [0.50, 0.50],
        [0.50, 0.14],
        [0.50, 0.75]
    ]);
    tool(
        "portrait_points_set",
        json!({"project_id":p,"layer_id":id,"points":points}),
    );
    let settings = tool(
        "portrait_settings",
        json!({"project_id":p,"layer_id":id,"idle":false,"refined_expression":false}),
    );
    assert_eq!(settings["rig"]["refined_expression"], false);
    let enabled = tool(
        "portrait_settings",
        json!({"project_id":p,"layer_id":id,"refined_expression":true}),
    );
    assert_eq!(enabled["rig"]["refined_expression"], true);
    assert_eq!(enabled["rig"]["idle"], false);
    for patch in enabled["rig"]["patches"].as_array().unwrap() {
        assert!(patch.get("png").is_none());
    }
    let first = tool(
        "portrait_pose_set",
        json!({"project_id":p,"layer_id":id,"pose":{"head":[0.2,0.0]}}),
    );
    assert_eq!(
        first["rig"]["base"]["head"][0].as_f64().unwrap() as f32,
        0.2
    );
    let get = tool(
        "portrait_get",
        json!({"project_id":p,"layer_id":id,"frame":0}),
    );
    assert_eq!(get["tracking_supported"], false);
    let trial = tool(
        "portrait_motion",
        json!({"project_id":p,"layer_id":id,"preset":"sway","start_frame":0,"end_frame":24,"validate_only":true}),
    );
    assert_eq!(trial["committed"], false);
    assert_eq!(trial["rig"]["keys"].as_array().unwrap().len(), 4);
    let actual = tool(
        "portrait_motion",
        json!({"project_id":p,"layer_id":id,"preset":"sway","start_frame":0,"end_frame":24}),
    );
    assert_eq!(actual["rig"]["keys"].as_array().unwrap().len(), 4);
}
