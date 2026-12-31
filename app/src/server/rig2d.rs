//! Rigid 2D cutout rigs. All artwork, pivots, hierarchy, and animation are
//! regular editor layers. The only extra data is the editable joint name.
use super::*;
use crate::{
    animation::{Channel, Curve},
    rig::JointLabel,
    state::{self, BorderShadowEasing, EditorState, Layer, LayerKind},
};
use eframe::egui::Vec2;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        "rig2d_create"
            | "rig2d_list"
            | "rig2d_get"
            | "rig2d_pose"
            | "rig2d_pose_sequence"
            | "rig2d_motion"
            | "rig2d_save"
            | "rig2d_add"
    )
}

pub(super) fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    let name = json!({"type":"string","minLength":1,"maxLength":80});
    let vec2 = |min: f32, max: f32| json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","minimum":min,"maximum":max}});
    let pivot = vec2(-16384., 16384.);
    let frame = json!({"type":"integer","minimum":0,"maximum":2147483647});
    let joint = json!({"type":"object","additionalProperties":false,"required":["joint","layer_id","parent","pivot_px"],"properties":{"joint":name,"layer_id":id,"parent":name,"pivot_px":pivot}});
    let easing = json!({"type":"string","enum":["linear","ease-in","ease-out","ease-in-out"]});
    let pose = json!({"type":"object","additionalProperties":false,"required":["joint"],"properties":{"joint":name,"rotation":{"type":"number","minimum":-3600,"maximum":3600},"position":vec2(-8.,8.),"scale":vec2(0.001,50.),"easing":easing}});
    vec![
        catalog::tool("rig2d_create","Bind real sibling cutout art layers into one named rigid 2D character. Each supplied joint has its own layer, pivot and parent joint. Bind in neutral rest pose with no previous transform keys or parent bindings. Pivot offsets are project pixels from the layer center in its current local/pre-parent appearance (right and down positive); anchor edits preserve the rest appearance. Root may be a null or torso layer. No automatic segmentation, IK or mesh deformation.",&["project_id","name","root_layer_id","root_joint","root_pivot_px","joints"],json!({"project_id":id,"name":name,"root_layer_id":id,"root_joint":name,"root_pivot_px":pivot,"joints":{"type":"array","items":joint,"minItems":1,"maxItems":63},"validate_only":{"type":"boolean"}})),
        catalog::tool("rig2d_list","Discover named 2D rigs in the exact active project. Returns root layer IDs, real named joints, parent IDs and validation errors. Use rig2d_get before posing.",&["project_id"],json!({"project_id":id})),
        catalog::tool("rig2d_get","Read a named rigid 2D rig by its root layer ID. Returns actual local transforms, pivots, parent layers and key counts. Optional frame samples native animation without seeking.",&["project_id","rig_id"],json!({"project_id":id,"rig_id":id,"frame":frame})),
        catalog::tool("rig2d_pose","Atomically change named 2D joint local rotation (degrees), normalized layer-center position, and scale. Supply an exact project frame to write native channel keys, or omit frame for an unanimated rest-pose edit. Establish rest keys at frame 0 first. Native parent bindings move downstream joints. Does not deform pixels or use IK.",&["project_id","rig_id","joints"],json!({"project_id":id,"rig_id":id,"frame":frame,"easing":{"type":"string","enum":["linear","ease-in","ease-out","ease-in-out"]},"joints":{"type":"array","items":pose,"minItems":1,"maxItems":64},"validate_only":{"type":"boolean"}})),
        catalog::tool("rig2d_pose_sequence","Atomically author up to 128 strictly increasing absolute-frame poses (1024 joint edits total) as ordinary native keys. Each joint can override the pose's easing. Optional pin bakes one named joint contact at every integer frame (up to 240 frames) by translating the root, not IK or weighted skin. Pin uses top-level rigid rigs without enabled effects, in pre-camera canvas pixels; offset_px is unscaled local art pixels from the joint pivot, target_px defaults to the first posed frame. Supply poses=[] to pin existing motion. Returns measured maximum residual and native key counts; validate_only does not save.",&["project_id","rig_id","poses"],json!({"project_id":id,"rig_id":id,"poses":{"type":"array","minItems":0,"maxItems":128,"items":{"type":"object","additionalProperties":false,"required":["frame","joints"],"properties":{"frame":frame,"easing":easing,"joints":{"type":"array","minItems":1,"maxItems":64,"items":pose}}}},"pin":{"type":"object","additionalProperties":false,"required":["joint","start_frame","end_frame"],"properties":{"joint":name,"start_frame":frame,"end_frame":frame,"offset_px":pivot,"target_px":vec2(-131072.,131072.)}},"validate_only":{"type":"boolean"}})),
        catalog::tool("rig2d_motion","Generate a bounded rigid 2D motion preset into native editable transform keys for explicitly named existing joints. Presets are tilt, sway, breathe, blink-scale and talk-scale; no automatic segmentation, facial tracking or weighted deformation. Refuses existing keys in the requested interval and any gap bracketed by existing affected-channel keys, preserving authored nonlinear interpolation. Can append or prepend to an authored track with constant extrapolation. validate_only returns native preflight without saving.",&["project_id","rig_id","joints","preset","start_frame","end_frame"],json!({"project_id":id,"rig_id":id,"joints":{"type":"array","items":name,"minItems":1,"maxItems":8,"uniqueItems":true},"preset":{"type":"string","enum":["tilt","sway","breathe","blink-scale","talk-scale"]},"start_frame":frame,"end_frame":frame,"strength":{"type":"number","minimum":0.05,"maximum":1.0},"validate_only":{"type":"boolean"}})),
        catalog::tool("rig2d_save","Save only this rig's native layers and embedded art as a reusable private local element. Returns its element ID and never changes the active project. Existing animation and parent bindings remain intact. Use rig2d_add to insert into another matching canvas.",&["project_id","rig_id"],json!({"project_id":id,"rig_id":id,"name":name})),
        catalog::tool("rig2d_add","Insert a saved rig element into the exact active compatible canvas, allocating fresh layer, media, clip and effect IDs; remaps parent links. Canvas dimensions and frame rate must match; existing layer timings are preserved and must fit the target duration. Never switches projects.",&["project_id","element_id"],json!({"project_id":id,"element_id":id,"validate_only":{"type":"boolean"}})),
    ]
}

fn text(a: &Value, key: &str) -> Result<String, String> {
    let v = a[key]
        .as_str()
        .ok_or_else(|| format!("Missing {key}"))?
        .trim();
    if v.is_empty() || v.chars().count() > 80 || v.chars().any(char::is_control) {
        return Err(format!("Invalid {key}"));
    }
    Ok(v.into())
}
fn parent(l: &Layer) -> Option<&str> {
    l.binding.as_ref().and_then(|b| b.parent_id.as_deref())
}
pub(crate) fn can_rig(l: &Layer) -> bool {
    !l.is_group
        && l.model.is_none()
        && !crate::audio::is_audio(l)
        && matches!(
            l.kind,
            LayerKind::Shape | LayerKind::Drawing | LayerKind::Null | LayerKind::Media
        )
        && (l.kind != LayerKind::Media
            || l.source
                .as_ref()
                .is_some_and(|x| x.starts_with("data:image/")))
}
pub(crate) fn members<'a>(s: &'a EditorState, root: &str) -> Result<Vec<&'a Layer>, String> {
    let mut all = Vec::new();
    state::collect_layers(&s.layers, &mut all);
    let r = all
        .iter()
        .copied()
        .find(|l| l.id == root)
        .ok_or("Rig root layer missing")?;
    if r.rig2d.as_ref().and_then(|m| m.rig_name.as_ref()).is_none() || parent(r).is_some() {
        return Err("Layer is not a standalone rig root".into());
    }
    let ids: BTreeMap<&str, &Layer> = all.iter().map(|l| (l.id.as_str(), *l)).collect();
    let mut out = vec![r];
    let mut names = BTreeSet::new();
    names.insert(r.rig2d.as_ref().unwrap().joint.as_str());
    for child in all {
        if child.id == root || child.rig2d.as_ref().is_none_or(|m| m.rig_name.is_some()) {
            continue;
        }
        let mut walk = parent(child);
        let mut seen = BTreeSet::new();
        while let Some(id) = walk {
            if id == root {
                let name = &child.rig2d.as_ref().unwrap().joint;
                if !names.insert(name) {
                    return Err(format!(
                        "Duplicate rig joint {name}; recreate or remove the copied part"
                    ));
                }
                out.push(child);
                break;
            }
            if !seen.insert(id) {
                break;
            }
            let Some(p) = ids.get(id) else { break };
            if p.rig2d.is_none() {
                break;
            }
            walk = parent(p);
        }
    }
    if out.len() < 2 || out.len() > 64 {
        return Err("Rig must have 2–64 connected named joints".into());
    }
    let expected = &r.rig2d.as_ref().unwrap().expected_joints;
    if !expected.is_empty() && !expected.iter().all(|j| names.contains(j.as_str())) {
        return Err("Rig has detached or deleted joints; restore missing links before animating or saving it".into());
    }
    if !expected.is_empty() && expected.len() != names.len() {
        return Err("Rig has unexpected copied joints; restore the original hierarchy".into());
    }
    Ok(out)
}
pub(super) fn describe(s: &EditorState, root: &str, frame: Option<u64>) -> Result<Value, String> {
    if frame.is_some_and(|f| f >= s.project.duration_frames) {
        return Err("Frame outside project".into());
    }
    let layers = members(s, root)?;
    let f = frame.map(|f| f as f32 / s.fps()).unwrap_or(s.playhead_sec);
    let info=layers.iter().map(|l| {
        let p=l.pose_at(f);
        json!({"joint":l.rig2d.as_ref().unwrap().joint,"layer_id":l.id,"layer_name":l.name,"parent_layer_id":parent(l),"pivot":l.pivot,"position":p.position,"rotation":p.rotation,"scale":p.scale,"visible":l.visible,"start_sec":l.start_sec,"end_sec":l.end_sec,"key_count":l.transform_keyframes.len()})
    }).collect::<Vec<_>>();
    Ok(
        json!({"project_id":s.project.id,"rig_id":root,"name":layers[0].rig2d.as_ref().unwrap().rig_name,"joint_count":info.len(),"joints":info}),
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Joint {
    joint: String,
    layer_id: String,
    parent: String,
    pivot_px: [f32; 2],
}
pub(crate) fn create(s: &mut EditorState, a: &Value) -> Result<String, String> {
    let root = a["root_layer_id"].as_str().unwrap().to_owned();
    let root_joint = text(a, "root_joint")?;
    let rig_name = text(a, "name")?;
    let pivot: [f32; 2] =
        serde_json::from_value(a["root_pivot_px"].clone()).map_err(|_| "Invalid root pivot")?;
    let joints: Vec<Joint> =
        serde_json::from_value(a["joints"].clone()).map_err(|e| e.to_string())?;
    let mut ids = BTreeSet::from([root.clone()]);
    let mut names = BTreeMap::from([(root_joint.clone(), root.clone())]);
    for j in &joints {
        if j.joint.trim() != j.joint
            || j.joint.is_empty()
            || j.joint.chars().count() > 80
            || j.joint.chars().any(char::is_control)
            || !ids.insert(j.layer_id.clone())
            || names.insert(j.joint.clone(), j.layer_id.clone()).is_some()
        {
            return Err("Each joint needs a distinct valid name and layer ID".into());
        }
    }
    s.select_siblings(ids.into_iter().collect())?;
    let mut resolved = BTreeSet::from([root_joint.clone()]);
    let mut order = Vec::new();
    while order.len() < joints.len() {
        let old = order.len();
        for j in &joints {
            if !resolved.contains(&j.joint) && resolved.contains(&j.parent) {
                resolved.insert(j.joint.clone());
                order.push(j);
            }
        }
        if order.len() == old {
            return Err("Unknown parent joint or cycle in rig".into());
        }
    }
    // All mutations happen on a temporary loaded editor, saved only after every
    // validation succeeds. Existing animated or bound layers are never overwritten.
    for (id, label, px, root_name) in
        std::iter::once((root.as_str(), root_joint.as_str(), pivot, Some(rig_name))).chain(
            joints
                .iter()
                .map(|j| (j.layer_id.as_str(), j.joint.as_str(), j.pivot_px, None)),
        )
    {
        let l = state::find_layer_mut(&mut s.layers, id).ok_or("Missing joint layer")?;
        if !can_rig(l)
            || l.binding.is_some()
            || l.rig2d.is_some()
            || !l.transform_keyframes.is_empty()
            || l.scale.iter().any(|v| !v.is_finite() || v.abs() < 0.001)
        {
            return Err(format!("Joint {label} must be an unbound, unanimated 2D shape/drawing/still-image/null layer with nonzero scale"));
        }
        if px.iter().any(|v| !v.is_finite() || v.abs() > 16384.) {
            return Err("Invalid pivot offset".into());
        }
        l.set_anchor_offset(Vec2::new(px[0], px[1]));
        let expected_joints = if root_name.is_some() {
            names.keys().cloned().collect()
        } else {
            Vec::new()
        };
        l.rig2d = Some(JointLabel {
            joint: label.into(),
            rig_name: root_name,
            expected_joints,
        });
    }
    for j in order {
        s.select_siblings(vec![j.layer_id.clone()])?;
        if !s.bind_selected_without_history(Some(&names[&j.parent])) {
            return Err(format!("Native parent binding failed for {}", j.joint));
        }
    }
    Ok(root)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pose {
    joint: String,
    rotation: Option<f32>,
    position: Option<[f32; 2]>,
    scale: Option<[f32; 2]>,
    easing: Option<BorderShadowEasing>,
}
pub(super) fn pose(s: &mut EditorState, a: &Value) -> Result<String, String> {
    let root = a["rig_id"].as_str().unwrap().to_owned();
    let names: BTreeMap<String, String> = members(s, &root)?
        .iter()
        .map(|l| (l.rig2d.as_ref().unwrap().joint.clone(), l.id.clone()))
        .collect();
    let changes: Vec<Pose> =
        serde_json::from_value(a["joints"].clone()).map_err(|e| e.to_string())?;
    let fps = s.fps();
    let frame = a["frame"].as_u64();
    if frame.is_some_and(|f| f >= s.project.duration_frames) {
        return Err("Frame outside project".into());
    }
    let time = frame.map(|f| f as f32 / fps);
    let curve: Option<Curve> = a
        .get("easing")
        .map(|v| serde_json::from_value(v.clone()).map(Curve::Preset))
        .transpose()
        .map_err(|_| "Invalid easing")?;
    let mut seen = BTreeSet::new();
    for p in changes {
        if p.rotation.is_some_and(|r| !(-3600. ..=3600.).contains(&r))
            || p.position
                .is_some_and(|v| v.iter().any(|x| !(-8. ..=8.).contains(x)))
            || p.scale
                .is_some_and(|v| v.iter().any(|x| !(0.001..=50.).contains(x)))
        {
            return Err("Pose transform outside native bounds".into());
        }
        let joint_curve = p.easing.map(Curve::Preset).or(curve);
        if joint_curve.is_some() && time.is_none() {
            return Err("Easing requires a frame key".into());
        }
        if !seen.insert(p.joint.clone()) {
            return Err("Duplicate pose joint".into());
        }
        let id = names
            .get(&p.joint)
            .ok_or_else(|| format!("Unknown joint {}", p.joint))?;
        let l = state::find_layer_mut(&mut s.layers, id).ok_or("Missing joint")?;
        if let Some(t) = time {
            if t < l.start_sec || t >= l.end_sec {
                return Err(format!("Frame outside joint {} span", p.joint));
            }
            l.sample_transform(t);
        } else if !l.transform_keyframes.is_empty() {
            return Err("Specify a frame for joints with transform animation".into());
        }
        let mut channels = Vec::new();
        if let Some(r) = p.rotation {
            l.rotation = r;
            channels.push(Channel::Rotation);
        }
        if let Some(v) = p.position {
            l.position = v;
            channels.extend([Channel::X, Channel::Y]);
        }
        if let Some(v) = p.scale {
            l.scale = v;
            channels.push(Channel::Scale);
        }
        if channels.is_empty() {
            return Err("Each joint pose needs a transform".into());
        }
        if let Some(t) = time {
            if l.transform_keyframes.len() + channels.len() > 4096 {
                return Err("Too many keys on one joint".into());
            }
            for channel in channels {
                l.transform_keyframes
                    .retain(|k| k.channel != channel || (k.time_sec - t).abs() > 0.1 / fps);
                crate::inspector::insert_transform_key(l, t, channel);
                if let Some(k) = l
                    .transform_keyframes
                    .iter_mut()
                    .find(|k| k.channel == channel && k.time_sec == t)
                {
                    k.curve = joint_curve;
                }
            }
        }
    }
    if curve.is_some() && time.is_none() {
        return Err("Easing requires a frame key".into());
    }
    Ok(root)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    joint: String,
    start_frame: u64,
    end_frame: u64,
    #[serde(default)]
    offset_px: [f32; 2],
    target_px: Option<[f32; 2]>,
}

fn sample_members(s: &mut EditorState, ids: &[String], frame: u64) {
    let t = frame as f32 / s.fps();
    for id in ids {
        if let Some(l) = state::find_layer_mut(&mut s.layers, id) {
            l.sample_transform(t);
        }
    }
}

fn pin_contact(s: &mut EditorState, root: &str, pin: Pin) -> Result<Value, String> {
    if pin.start_frame > pin.end_frame
        || pin.end_frame >= s.project.duration_frames
        || pin.end_frame - pin.start_frame >= 240
    {
        return Err("Pin interval must contain 1–240 consecutive project frames".into());
    }
    if pin
        .offset_px
        .iter()
        .any(|x| !x.is_finite() || x.abs() > 16384.)
        || pin
            .target_px
            .is_some_and(|v| v.iter().any(|x| !x.is_finite() || x.abs() > 131072.))
    {
        return Err("Invalid contact coordinates".into());
    }
    let all = members(s, root)?;
    // Group transforms, effect-driven clocks/motion and inherited controllers
    // change the root-to-canvas Jacobian. Refuse those instead of claiming an
    // inaccurate plant; a native camera is deliberately not part of this solve.
    if all.iter().any(|l| {
        !s.layers.iter().any(|top| top.id == l.id)
            || l.effects.iter().any(|e| e.enabled)
            || pin.start_frame as f32 / s.fps() < l.start_sec
            || pin.end_frame as f32 / s.fps() >= l.end_sec
    }) || all[0].binding.is_some()
    {
        return Err("Pin requires a top-level rigid rig with all parts spanning the interval, no enabled effects and an unbound root".into());
    }
    if all[0]
        .transform_keyframes
        .iter()
        .any(|k| k.channel == Channel::All)
        && [Channel::X, Channel::Y].iter().any(|channel| {
            !all[0]
                .transform_keyframes
                .iter()
                .any(|k| k.channel == *channel)
        })
    {
        return Err("Planting would replace the root's legacy combined position track. Establish dedicated X and Y position keys first.".into());
    }
    let joint = all
        .iter()
        .find(|l| l.rig2d.as_ref().unwrap().joint == pin.joint)
        .ok_or("Unknown contact joint")?
        .id
        .clone();
    let ids: Vec<_> = all.iter().map(|l| l.id.clone()).collect();
    let root_name = all[0].rig2d.as_ref().unwrap().joint.clone();
    let root_before = all[0].clone();
    let size = [s.project.width as f32, s.project.height as f32];
    let fps = s.fps();
    sample_members(s, &ids, pin.start_frame);
    let target = pin
        .target_px
        .unwrap_or(crate::rig::canvas_contact(s, &joint, pin.offset_px)?);
    let mut corrections = Vec::new();
    // Calculate every root position against the original authored root curve,
    // not against an evolving set of previously baked root keys.
    for frame in pin.start_frame..=pin.end_frame {
        sample_members(s, &ids, frame);
        let root_sample = root_before.pose_at(frame as f32 / fps);
        let l = state::find_layer_mut(&mut s.layers, root).unwrap();
        l.position = root_sample.position;
        let point = crate::rig::canvas_contact(s, &joint, pin.offset_px)?;
        let pos = std::array::from_fn::<_, 2, _>(|i| {
            root_sample.position[i] + (target[i] - point[i]) / size[i]
        });
        if pos.iter().any(|x| !(-8. ..=8.).contains(x)) {
            return Err("Contact correction exceeds root position bounds".into());
        }
        corrections.push((frame, pos));
    }
    // Preserve the original authored samples immediately outside the planted
    // interval, when those frames belong to this layer.
    let mut guards = Vec::new();
    for f in [pin.start_frame.checked_sub(1), pin.end_frame.checked_add(1)] {
        if let Some(f) = f.filter(|f| *f < s.project.duration_frames) {
            let t = f as f32 / fps;
            if t >= root_before.start_sec && t < root_before.end_sec {
                guards.push((f, root_before.pose_at(t).position));
            }
        }
    }
    // Guard key insertion and the per-frame corrections all use native keys.
    // Keep existing authored keys outside the selected interval untouched.
    for (frame, pos) in guards.iter().copied() {
        let t = frame as f32 / fps;
        let l = state::find_layer_mut(&mut s.layers, root).unwrap();
        l.sample_transform(t);
        l.position = pos;
        for channel in [Channel::X, Channel::Y] {
            if !l
                .transform_keyframes
                .iter()
                .any(|k| k.channel == channel && (k.time_sec - t).abs() < 0.1 / fps)
            {
                if l.transform_keyframes.len() >= 4096 {
                    return Err("Too many keys on rig root".into());
                }
                crate::inspector::insert_transform_key(l, t, channel);
            }
        }
    }
    for (frame, pos) in corrections.iter().copied() {
        pose(
            s,
            &json!({"rig_id":root,"frame":frame,"easing":"linear",
            "joints":[{"joint":root_name,"position":pos}]}),
        )?;
    }
    let mut max: f32 = 0.;
    for (frame, _) in &corrections {
        sample_members(s, &ids, *frame);
        let p = crate::rig::canvas_contact(s, &joint, pin.offset_px)?;
        max = max.max((p[0] - target[0]).hypot(p[1] - target[1]));
    }
    if !max.is_finite() || max > 0.05 {
        return Err(format!(
            "Contact solver residual {max:.3}px exceeds tolerance; no keys committed"
        ));
    }
    Ok(
        json!({"joint":pin.joint,"target_px":target,"offset_px":pin.offset_px,
        "start_frame":pin.start_frame,"end_frame":pin.end_frame,"sample_count":corrections.len(),"max_residual_px":max,
        "coordinate_space":"pre-camera composition pixels; integer frame samples, no IK"}),
    )
}

/// Used by both the native inspector and MCP. Roll back the complete authored
/// layer state on a late validation failure; caller records undo/save once.
pub(crate) fn pose_sequence(s: &mut EditorState, a: &Value) -> Result<Value, String> {
    let root = a["rig_id"].as_str().ok_or("Missing rig_id")?.to_owned();
    members(s, &root)?;
    let poses = a["poses"].as_array().ok_or("Expected poses array")?;
    if poses.len() > 128
        || poses
            .iter()
            .map(|p| p["joints"].as_array().map_or(0, Vec::len))
            .sum::<usize>()
            > 1024
        || poses.is_empty() && a.get("pin").is_none()
    {
        return Err("Supply 1–128 poses (1024 joint edits maximum), or a contact pin".into());
    }
    let saved = s.layers.clone();
    let playhead = s.playhead_sec;
    let result = (|| {
        let mut previous = None;
        for p in poses {
            let frame = p["frame"].as_u64().ok_or("Pose frame required")?;
            if previous.is_some_and(|old| frame <= old) {
                return Err("Pose frames must be strictly increasing".into());
            }
            previous = Some(frame);
            let joints = p["joints"].as_array().ok_or("Expected named joints")?;
            if joints.is_empty() || joints.len() > 64 {
                return Err("Each pose needs 1–64 joints".into());
            }
            let mut args = p.clone();
            args["rig_id"] = json!(root);
            pose(s, &args)?;
        }
        let pin = a
            .get("pin")
            .map(|p| serde_json::from_value::<Pin>(p.clone()).map_err(|e| e.to_string()))
            .transpose()?
            .map(|pin| pin_contact(s, &root, pin))
            .transpose()?;
        Ok::<_, String>(json!({"rig_id":root,"pose_count":poses.len(),"contact":pin}))
    })();
    if result.is_err() {
        s.layers = saved;
    } else {
        s.seek(playhead);
    }
    result
}

/// Human-editor duration defaults use seconds, not a fixed frame count.
pub(crate) fn motion_default_frames(preset: &str, fps: f32) -> u64 {
    let seconds = if preset == "blink-scale" { 0.20 } else { 1.0 };
    let minimum = match preset {
        "talk-scale" => 6,
        "sway" | "breathe" => 4,
        _ => 2,
    };
    ((seconds * fps).round() as u64).clamp(minimum, 7200)
}

/// Shared preset generator for human inspector and MCP. The result is ordinary
/// editable local rotation or scale keys, not a second animation engine.
pub(crate) fn motion(s: &mut EditorState, a: &Value) -> Result<Value, String> {
    let root = a["rig_id"].as_str().ok_or("Missing rig ID")?;
    let preset = a["preset"].as_str().ok_or("Missing motion preset")?;
    let (rotation, samples): (bool, &[f32]) = match preset {
        "tilt" => (true, &[0., -7., 0.]),
        "sway" => (true, &[0., -5., 4., -3., 0.]),
        "breathe" => (false, &[0., 0.045, 0., 0.036, 0.]),
        "blink-scale" => (false, &[0., -0.92, 0.]),
        "talk-scale" => (false, &[0., -0.62, 0.08, -0.32, -0.72, 0.10, 0.]),
        _ => return Err("Unknown rigid 2D motion preset".into()),
    };
    let channel = if rotation {
        Channel::Rotation
    } else {
        Channel::Scale
    };
    let start = a["start_frame"].as_u64().ok_or("Missing start frame")?;
    let end = a["end_frame"].as_u64().ok_or("Missing end frame")?;
    let strength = a.get("strength").and_then(Value::as_f64).unwrap_or(1.) as f32;
    if !strength.is_finite()
        || !(0.05..=1.).contains(&strength)
        || end >= s.project.duration_frames
        || end <= start
        || end - start < samples.len() as u64 - 1
        || end - start > 7200
    {
        return Err("Invalid preset strength or frame interval".into());
    }
    let requested = a["joints"].as_array().ok_or("Expected joint names")?;
    if requested.is_empty() || requested.len() > 8 {
        return Err("Select one to eight existing joints".into());
    }
    let all = members(s, root)?;
    let fps = s.fps();
    let mut seen = BTreeSet::new();
    let mut frames: BTreeMap<u64, Vec<Value>> = BTreeMap::new();
    let time = |f: u64| f as f32 / fps;
    for item in requested {
        let name = item.as_str().ok_or("Expected exact joint name")?;
        if !seen.insert(name) {
            return Err("Duplicate motion joint".into());
        }
        let layer = all
            .iter()
            .find(|l| l.rig2d.as_ref().unwrap().joint == name)
            .ok_or_else(|| format!("Unknown joint {name}"))?;
        if time(start) < layer.start_sec || time(end) >= layer.end_sec {
            return Err(format!("Preset interval exceeds joint {name} span"));
        }
        // Dedicated channels override the legacy combined track, including
        // outside this interval. Do not initialize one over legacy animation.
        if layer
            .transform_keyframes
            .iter()
            .any(|k| k.channel == Channel::All)
            && !layer
                .transform_keyframes
                .iter()
                .any(|k| k.channel == channel)
        {
            return Err(format!("Joint {name} has legacy combined animation; establish its dedicated channel before adding a preset"));
        }
        // Existing authored channels must not be silently replaced.
        if layer.transform_keyframes.iter().any(|k| {
            (k.channel == channel || k.channel == Channel::All)
                && k.time_sec >= time(start) - 0.1 / fps
                && k.time_sec <= time(end) + 0.1 / fps
        }) {
            return Err(format!("Joint {name} already has keys in this motion interval; choose a free interval or edit the existing poses"));
        }
        // A key-free gap can still be interpolating between two authored
        // keys. Splitting an eased segment with new guards changes the
        // interpolation even outside the requested interval. Reject the gap
        // until we can split arbitrary native curves exactly. Before the first
        // key and after the last key, channel extrapolation is constant.
        let has_before = layer
            .transform_keyframes
            .iter()
            .any(|k| k.channel == channel && k.time_sec < time(start) - 0.1 / fps);
        let has_after = layer
            .transform_keyframes
            .iter()
            .any(|k| k.channel == channel && k.time_sec > time(end) + 0.1 / fps);
        if has_before && has_after {
            return Err(format!("Joint {name} interval lies inside an authored curve; choose a span before its first or after its last key to preserve surrounding motion"));
        }
        // Guard adjacent constant sections without replacing existing keys.
        let mut key = |f: u64, amount: f32| {
            let pose = layer.pose_at(time(f));
            let val = if rotation {
                json!({"joint":name,"rotation":pose.rotation + amount * strength})
            } else {
                json!({"joint":name,"scale":[pose.scale[0],(pose.scale[1]*(1.+amount*strength)).max(0.001)]})
            };
            frames.entry(f).or_default().push(val);
        };
        for guard in [start.checked_sub(1), end.checked_add(1)]
            .into_iter()
            .flatten()
        {
            if guard < s.project.duration_frames
                && time(guard) >= layer.start_sec
                && time(guard) < layer.end_sec
                && !layer.transform_keyframes.iter().any(|k| {
                    (k.channel == channel || k.channel == Channel::All)
                        && (k.time_sec - time(guard)).abs() < 0.1 / fps
                })
            {
                key(guard, 0.);
            }
        }
        for (i, amount) in samples.iter().enumerate() {
            let f = start
                + ((end - start) * i as u64 + (samples.len() as u64 - 1) / 2)
                    / (samples.len() as u64 - 1);
            key(f, *amount);
        }
    }
    let poses = frames
        .into_iter()
        .map(|(f, joints)| json!({"frame":f,"easing":"ease-in-out","joints":joints}))
        .collect::<Vec<_>>();
    let mut result = pose_sequence(s, &json!({"rig_id":root,"poses":poses}))?;
    result["preset"] = json!(preset);
    result["start_frame"] = json!(start);
    result["end_frame"] = json!(end);
    result["joints"] = json!(requested);
    Ok(result)
}

const SAVED: &str = "exoalign.library.rig2d";
fn save_rig(s: &EditorState, a: &Value) -> Result<Value, String> {
    let root = a["rig_id"].as_str().unwrap();
    let layers = members(s, root)?;
    if !layers
        .iter()
        .all(|l| s.layers.iter().any(|top| top.id == l.id))
    {
        return Err("Reusable rig elements require top-level sibling parts; a containing group's transforms cannot be discarded safely. Use full project ZIP for a nested rig.".into());
    }
    let ids: BTreeSet<&str> = layers.iter().map(|l| l.id.as_str()).collect();
    // Keep original timeline stacking rather than joint DFS order.
    let mut all = Vec::new();
    state::collect_layers(&s.layers, &mut all);
    let layers = all
        .into_iter()
        .filter(|l| ids.contains(l.id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let mut el = s.project.clone();
    el.title = if a.get("name").is_some() {
        text(a, "name")?
    } else {
        layers
            .iter()
            .find(|l| l.id == root)
            .unwrap()
            .rig2d
            .as_ref()
            .unwrap()
            .rig_name
            .clone()
            .unwrap()
    };
    el.tracks.retain(|t| ids.contains(t.id.as_str()));
    el.media.retain(|m| {
        el.tracks
            .iter()
            .any(|t| t.clips.iter().any(|c| c.media_id == m.id))
    });
    el.metadata
        .retain(|k, _| el.media.iter().any(|m| k.ends_with(&m.id)));
    el.metadata.insert(
        "exoalign.editor.layers".into(),
        serde_json::to_value(layers).map_err(|e| e.to_string())?,
    );
    el.metadata.insert(SAVED.into(), json!(root));
    exports::element_locked(el)
}
fn add_rig(s: &mut EditorState, a: &Value) -> Result<String, String> {
    let el = workspace::existing_project(a["element_id"].as_str().unwrap())?;
    let root = el
        .metadata
        .get(SAVED)
        .and_then(Value::as_str)
        .ok_or("Not a saved 2D rig element")?
        .to_owned();
    workspace::embedded_only(&el)?;
    if el.metadata.get("exoalign.library.element") != Some(&json!(true)) {
        return Err("Not a private library element".into());
    }
    if (el.width, el.height, el.frame_rate)
        != (s.project.width, s.project.height, s.project.frame_rate)
    {
        return Err("Rig requires matching composition dimensions and frame rate to preserve native pixel pivots and timing".into());
    }
    let source = workspace::editor(el)?;
    let members = members(&source, &root)?;
    if members
        .iter()
        .any(|l| s.frame(l.end_sec) > s.last_frame() + 1)
    {
        return Err("Rig extends beyond target project duration".into());
    }
    let ids: BTreeSet<_> = members.iter().map(|l| l.id.as_str()).collect();
    let mut clones = source
        .layers
        .iter()
        .filter(|l| ids.contains(l.id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if clones.len() != members.len() {
        return Err("Saved rig has invalid layer hierarchy".into());
    }
    let mut mapping = Vec::new();
    for l in &mut clones {
        state::regenerate_layer_ids(l, &mut mapping)
    }
    crate::rig::remap(&mut clones, &mapping);
    let map: BTreeMap<_, _> = mapping.into_iter().collect();
    let new_root = map.get(&root).ok_or("Missing root ID mapping")?.clone();
    let mut media_map = BTreeMap::new();
    for mut m in source.project.media {
        let old = m.id.clone();
        m.id = state::unique_id("media");
        media_map.insert(old, m.id.clone());
        s.project.media.push(m);
    }
    for mut t in source.project.tracks {
        let Some(id) = map.get(&t.id) else { continue };
        t.id = id.clone();
        for c in &mut t.clips {
            c.id = state::unique_id("clip");
            c.media_id = media_map
                .get(&c.media_id)
                .ok_or("Missing embedded rig media")?
                .clone();
            for fx in &mut c.effects {
                fx.id = state::unique_id("effect");
            }
        }
        s.project.tracks.push(t);
    }
    // New layer IDs never collide with prior project layers or other rig copies.
    s.set_group_path(vec![]);
    s.layers.splice(0..0, clones);
    Ok(new_root)
}

pub(super) fn call(name: &str, a: &Value) -> Result<Value, String> {
    // Called with session_lock: exact ID check and one atomic native save.
    let mut s = workspace::editor(checked_active_project(a)?)?;
    if name == "rig2d_list" {
        let mut all = Vec::new();
        state::collect_layers(&s.layers, &mut all);
        let rigs = all
            .into_iter()
            .filter(|l| l.rig2d.as_ref().is_some_and(|m| m.rig_name.is_some()))
            .map(|l| describe(&s, &l.id, None).unwrap_or_else(|e| json!({"rig_id":l.id,"error":e})))
            .collect::<Vec<_>>();
        return Ok(json!({"project_id":s.project.id,"rigs":rigs}));
    }
    if name == "rig2d_get" {
        return describe(&s, a["rig_id"].as_str().unwrap(), a["frame"].as_u64());
    }
    if name == "rig2d_save" {
        return save_rig(&s, a);
    }
    if name == "rig2d_pose_sequence" || name == "rig2d_motion" {
        let result = if name == "rig2d_motion" {
            motion(&mut s, a)?
        } else {
            pose_sequence(&mut s, a)?
        };
        let mut out = describe(&s, a["rig_id"].as_str().unwrap(), None)?;
        out["sequence"] = result;
        let committed = a["validate_only"] != true;
        if committed {
            workspace::save(s)?;
        }
        out["committed"] = json!(committed);
        return Ok(out);
    }
    let root = match name {
        "rig2d_create" => create(&mut s, a)?,
        "rig2d_pose" => pose(&mut s, a)?,
        "rig2d_add" => add_rig(&mut s, a)?,
        _ => return Err("Unknown rig2d tool".into()),
    };
    let mut out = describe(&s, &root, a["frame"].as_u64())?;
    let committed = a["validate_only"] != true;
    if committed {
        workspace::save(s)?;
    }
    out["committed"] = json!(committed);
    Ok(out)
}

#[cfg(test)]
pub(super) fn exercise(
    tool: &mut impl FnMut(&'static str, Value) -> Value,
) -> (Value, Value, Value) {
    let p = tool(
        "project_create",
        json!({"title":"Cutout character","width":320,"height":240,"fps":24}),
    )["id"]
        .clone();
    let mut make = |name, position: [f32; 2], scale: [f32; 2], color: [u8; 4]| {
        let id=tool("layer_add",json!({"project_id":p,"kind":"shape","shape":"Rectangle","name":name,"color":color,"start_frame":0,"end_frame":48}))["layer"]["id"].clone();
        tool(
            "layer_update",
            json!({"project_id":p,"layer_id":id,"properties":{"position":position,"scale":scale}}),
        );
        id
    };
    let torso = make("Torso", [0.5, 0.48], [0.48, 0.72], [30, 105, 154, 255]);
    let upper = make("Upper arm", [0.65, 0.53], [0.14, 0.52], [196, 118, 83, 255]);
    let forearm = make("Forearm", [0.65, 0.69], [0.12, 0.40], [237, 177, 123, 255]);
    // Include actual embedded art to exercise copied media and track IDs too.
    let image = image::RgbaImage::from_fn(32, 32, |x, y| {
        let d = (x as i32 - 16).pow(2) + (y as i32 - 16).pow(2);
        image::Rgba(if d <= 225 {
            [230, 178, 119, 255]
        } else {
            [0, 0, 0, 0]
        })
    });
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let head=tool("image_add",json!({"project_id":p,"name":"Embedded cutout head","data_url":format!("data:image/png;base64,{}",base64::Engine::encode(&base64::engine::general_purpose::STANDARD,png.into_inner()))}))["layer_id"].clone();
    tool(
        "layer_update",
        json!({"project_id":p,"layer_id":head,"properties":{"position":[0.5,0.25],"scale":[0.44,0.40],"end_sec":2.0}}),
    );
    let root = tool(
        "rig2d_create",
        json!({"project_id":p,"name":"Actor","root_layer_id":torso,"root_joint":"torso","root_pivot_px":[0,24],"joints":[{"joint":"head","layer_id":head,"parent":"torso","pivot_px":[0,14]},{"joint":"upper_arm","layer_id":upper,"parent":"torso","pivot_px":[0,-16]},{"joint":"forearm","layer_id":forearm,"parent":"upper_arm","pivot_px":[0,-12]}]}),
    );
    assert_eq!(root["joint_count"], 4);
    assert_eq!(
        tool("rig2d_list", json!({"project_id":p}))["rigs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        tool("rig2d_get", json!({"project_id":p,"rig_id":torso}))["rig_id"],
        torso
    );
    for (frame, rot) in [(0, 0), (24, -45)] {
        let pose = tool(
            "rig2d_pose",
            json!({"project_id":p,"rig_id":torso,"frame":frame,"easing":"ease-in-out","joints":[{"joint":"upper_arm","rotation":rot},{"joint":"forearm","rotation":rot/2}]}),
        );
        assert_eq!(pose["committed"], true);
    }
    let seq = tool(
        "rig2d_pose_sequence",
        json!({"project_id":p,"rig_id":torso,"poses":[
        {"frame":0,"joints":[{"joint":"upper_arm","rotation":0,"easing":"ease-in"}]},
        {"frame":24,"joints":[{"joint":"upper_arm","rotation":-45,"easing":"ease-out"}]}
    ],"validate_only":true}),
    );
    assert_eq!(seq["committed"], false);
    let motion = tool(
        "rig2d_motion",
        json!({"project_id":p,"rig_id":torso,"joints":["head"],"preset":"tilt","start_frame":2,"end_frame":20,"validate_only":true}),
    );
    assert_eq!(motion["committed"], false);
    assert_eq!(motion["sequence"]["preset"], "tilt");
    let el = tool(
        "rig2d_save",
        json!({"project_id":p,"rig_id":torso,"name":"Actor element"}),
    )["id"]
        .clone();
    let target = tool(
        "project_create",
        json!({"title":"Reuse cutout","width":320,"height":240,"fps":24}),
    )["id"]
        .clone();
    let inserted = tool("rig2d_add", json!({"project_id":target,"element_id":el}));
    assert_eq!(inserted["joint_count"], 4);
    assert_ne!(inserted["rig_id"], torso);
    (p, torso, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    #[test]
    fn native_motion_preset_validates_and_preserves_authored_keys() {
        crate::server::with_temporary_library(|| {
            let mut call = |name, args| {
                let mut reply = crate::server::test_mcp(name, args);
                assert_eq!(reply["isError"], false, "{name}: {reply}");
                reply["structuredContent"].take()
            };
            let (p, root, _) = exercise(&mut call);
            call("project_open", json!({"id":p}));
            let old = active_project().unwrap();
            let mut args = json!({"project_id":p,"rig_id":root,"joints":["head"],"preset":"tilt","start_frame":2,"end_frame":20,"strength":1.,"validate_only":true});
            assert_eq!(call("rig2d_motion", args.clone())["committed"], false);
            assert_eq!(active_project().unwrap().metadata, old.metadata);
            args["validate_only"] = json!(false);
            assert_eq!(call("rig2d_motion", args.clone())["committed"], true);
            let mut at = |frame| {
                call(
                    "rig2d_get",
                    json!({"project_id":p,"rig_id":root,"frame":frame}),
                )["joints"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v["joint"] == "head")
                    .unwrap()["rotation"]
                    .as_f64()
                    .unwrap()
            };
            assert!(at(11) < -6.);
            assert!(at(2).abs() < 0.001);
            assert!(at(20).abs() < 0.001);
            let before = active_project().unwrap();
            let r = crate::server::test_mcp("rig2d_motion", args);
            assert_eq!(r["isError"], true, "must reject existing keys");
            assert_eq!(active_project().unwrap().metadata, before.metadata);
        });
    }
    #[test]
    fn native_motion_rejects_bracketed_eased_gap_preserves_exterior() {
        crate::server::with_temporary_library(|| {
            let mut call = |name, args| {
                let mut r = crate::server::test_mcp(name, args);
                assert_eq!(r["isError"], false, "{name}: {r}");
                r["structuredContent"].take()
            };
            let (p, root, _) = exercise(&mut call);
            call("project_open", json!({"id":p}));
            for (frame, rot) in [(0, 0), (36, 28)] {
                call(
                    "rig2d_pose",
                    json!({"project_id":p,"rig_id":root,"frame":frame,"easing":"ease-in-out","joints":[{"joint":"head","rotation":rot}]}),
                );
            }
            let get = |frame| {
                let r = crate::server::test_mcp(
                    "rig2d_get",
                    json!({"project_id":p,"rig_id":root,"frame":frame}),
                );
                assert_eq!(r["isError"], false);
                r["structuredContent"]["joints"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|j| j["joint"] == "head")
                    .unwrap()["rotation"]
                    .as_f64()
                    .unwrap()
            };
            let frames = [4, 8, 12, 28, 32, 35, 36];
            let before = frames.map(get);
            let meta = active_project().unwrap().metadata;
            let mid = json!({"project_id":p,"rig_id":root,"joints":["head"],"preset":"tilt","start_frame":16,"end_frame":24});
            let rejected = crate::server::test_mcp("rig2d_motion", mid);
            assert_eq!(
                rejected["isError"], true,
                "must preserve eased curve: {rejected}"
            );
            assert_eq!(active_project().unwrap().metadata, meta);
            assert_eq!(frames.map(get), before);
            // Appending after an authored track is safe, preserving all
            // sampled earlier poses and allowing additional motion later.
            let appended = call(
                "rig2d_motion",
                json!({"project_id":p,"rig_id":root,"joints":["head"],"preset":"tilt","start_frame":39,"end_frame":46}),
            );
            assert_eq!(appended["committed"], true);
            assert_eq!(frames.map(get), before);
        });
        assert_eq!(motion_default_frames("blink-scale", 24.), 5);
        assert_eq!(motion_default_frames("blink-scale", 60.), 12);
        assert_eq!(motion_default_frames("sway", 24.), 24);
    }
    #[test]
    fn native_rig_contact_sequence_is_atomic_rendered_and_reopened() {
        crate::server::with_temporary_library(|| {
            let mut call = |name, args| {
                let mut reply = crate::server::test_mcp(name, args);
                assert_eq!(reply["isError"], false, "{name}: {reply}");
                reply["structuredContent"].take()
            };
            let (p, root, _) = exercise(&mut call);
            call("project_open", json!({"id":p}));
            let args = json!({"project_id":p,"rig_id":root,"poses":[
                {"frame":0,"joints":[{"joint":"upper_arm","rotation":0,"easing":"ease-in"},{"joint":"forearm","rotation":0,"easing":"linear"}]},
                {"frame":18,"joints":[{"joint":"upper_arm","rotation":-36},{"joint":"forearm","rotation":-40}]},
                {"frame":24,"joints":[{"joint":"upper_arm","rotation":-45},{"joint":"forearm","rotation":-22.5}]}
            ],"pin":{"joint":"forearm","start_frame":6,"end_frame":18,"offset_px":[0,18]}});
            let old = active_project().unwrap();
            let mut trial = args.clone();
            trial["validate_only"] = json!(true);
            let result = call("rig2d_pose_sequence", trial);
            assert_eq!(result["committed"], false);
            assert_eq!(active_project().unwrap().metadata, old.metadata);
            let result = call("rig2d_pose_sequence", args);
            let contact = &result["sequence"]["contact"];
            assert_eq!(contact["sample_count"], 13);
            assert!(contact["max_residual_px"].as_f64().unwrap() < 0.05);
            let target: [f32; 2] = serde_json::from_value(contact["target_px"].clone()).unwrap();
            let p0 = active_project().unwrap();
            let mut editor = workspace::editor(p0.clone()).unwrap();
            let forearm = members(&editor, root.as_str().unwrap())
                .unwrap()
                .iter()
                .find(|l| l.rig2d.as_ref().unwrap().joint == "forearm")
                .unwrap()
                .id
                .clone();
            let root_layer = state::find_layer(&editor.layers, root.as_str().unwrap()).unwrap();
            assert!(
                root_layer
                    .transform_keyframes
                    .iter()
                    .filter(|k| k.channel == Channel::X)
                    .count()
                    >= 13
            );
            let upper = members(&editor, root.as_str().unwrap())
                .unwrap()
                .into_iter()
                .find(|l| l.rig2d.as_ref().unwrap().joint == "upper_arm")
                .unwrap();
            assert_eq!(
                upper
                    .transform_keyframes
                    .iter()
                    .find(|k| k.channel == Channel::Rotation && k.time_sec == 0.)
                    .unwrap()
                    .curve,
                Some(Curve::Preset(BorderShadowEasing::EaseIn))
            );
            let check = |e: &mut EditorState| {
                for frame in 6..=18 {
                    e.seek(frame as f32 / e.fps());
                    let point = crate::rig::canvas_contact(e, &forearm, [0., 18.]).unwrap();
                    assert!(
                        (point[0] - target[0]).hypot(point[1] - target[1]) < 0.05,
                        "{frame}: {point:?} vs {target:?}"
                    );
                }
            };
            check(&mut editor);
            let before = active_project().unwrap();
            let err = crate::server::test_mcp(
                "rig2d_pose_sequence",
                json!({"project_id":p,"rig_id":root,"poses":[{"frame":8,"joints":[{"joint":"upper_arm","rotation":120}]},{"frame":9,"joints":[{"joint":"missing","rotation":0}]}]}),
            );
            assert_eq!(err["isError"], true);
            assert_eq!(active_project().unwrap().metadata, before.metadata);
            let a = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":p,"frame":6,"max_size":320}),
            );
            let b = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":p,"frame":18,"max_size":320}),
            );
            assert_eq!(a["isError"], false);
            assert_eq!(b["isError"], false);
            assert_ne!(a["content"][1]["data"], b["content"][1]["data"]);
            let bytes = crate::archive::zip(&p0).unwrap();
            let imported=call("project_archive_import",json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(bytes))}))["id"].clone();
            let reopened = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":imported,"frame":18,"max_size":320}),
            );
            assert_eq!(reopened["isError"], false);
            assert_eq!(reopened["content"][1]["data"], b["content"][1]["data"]);
            check(&mut workspace::editor(active_project().unwrap()).unwrap());
        });
    }

    #[test]
    fn native_rig_pose_render_archive_and_reuse() {
        crate::server::with_temporary_library(|| {
            let mut call = |name, args| {
                let mut reply = crate::server::test_mcp(name, args);
                assert_eq!(reply["isError"], false, "{name}: {reply}");
                reply["structuredContent"].take()
            };
            let (p, root, target) = exercise(&mut call);
            let preview = |project: &Value, frame| {
                let reply = crate::server::test_mcp(
                    "project_preview",
                    json!({"project_id":project,"frame":frame,"max_size":320}),
                );
                assert_eq!(reply["isError"], false, "{reply}");
                STANDARD
                    .decode(reply["content"][1]["data"].as_str().unwrap())
                    .unwrap()
            };
            let reused = preview(&target, 24);
            call("project_open", json!({"id":p}));
            let rest = preview(&p, 0);
            let posed = preview(&p, 24);
            assert_ne!(rest, posed, "No rendered pose change");
            assert_eq!(reused, posed, "Saved element geometry/pose not preserved");
            let error = crate::server::test_mcp(
                "rig2d_pose",
                json!({"project_id":p,"rig_id":root,"frame":12,"joints":[{"joint":"upper_arm","rotation":10},{"joint":"not_a_joint","rotation":10}]}),
            );
            assert_eq!(error["isError"], true);
            assert_eq!(preview(&p, 24), posed);
            let bytes = crate::archive::zip(&active_project().unwrap()).unwrap();
            let imported=call("project_archive_import",json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(bytes))}))["id"].clone();
            let list = call("rig2d_list", json!({"project_id":imported}));
            assert_eq!(list["rigs"][0]["joint_count"], 4);
            assert_eq!(preview(&imported, 24), posed, "ZIP lost native rig");
            if let Some(dir) = std::env::var_os("EXO_RIG2D_PROOF_DIR") {
                let dir = PathBuf::from(dir);
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join("rig-rest.png"), rest).unwrap();
                fs::write(dir.join("rig-pose.png"), posed).unwrap();
            }
        });
    }
}
