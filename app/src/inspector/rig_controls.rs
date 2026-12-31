//! Named cutout animation in the ordinary editor, not a separate renderer.
use super::*;
use crate::{server::rig2d, state::BorderShadowEasing};
use serde_json::{json, Value};

#[derive(Clone)]
struct Draft {
    joint: String,
    frame: u64,
    rotation: f32,
    position: [f32; 2],
    scale: [f32; 2],
    easing: BorderShadowEasing,
    poses: BTreeMap<u64, BTreeMap<String, Value>>,
    pin: bool,
    pin_joint: String,
    pin_range: [u64; 2],
    offset: [f32; 2],
    target_override: bool,
    target: [f32; 2],
    status: String,
}
fn root_of(s: &EditorState) -> Option<String> {
    let selected = s.selected()?;
    selected.rig2d.as_ref()?;
    let mut all = Vec::new();
    crate::state::collect_layers(&s.layers, &mut all);
    all.iter()
        .filter(|l| l.rig2d.as_ref().is_some_and(|r| r.rig_name.is_some()))
        .find(|l| rig2d::members(s, &l.id).is_ok_and(|m| m.iter().any(|p| p.id == selected.id)))
        .map(|l| l.id.clone())
}
fn draft_at(s: &EditorState, l: &Layer) -> Draft {
    let frame = s.frame(s.playhead_sec).max(0) as u64;
    let p = l.pose_at(frame as f32 / s.fps());
    let joint = l.rig2d.as_ref().unwrap().joint.clone();
    Draft {
        joint: joint.clone(),
        frame,
        rotation: p.rotation,
        position: p.position,
        scale: p.scale,
        easing: BorderShadowEasing::EaseInOut,
        poses: BTreeMap::new(),
        pin: false,
        pin_joint: joint,
        pin_range: [frame, (frame + 20).min(s.last_frame().max(0) as u64)],
        offset: [0.; 2],
        target_override: false,
        target: [0.; 2],
        status: String::new(),
    }
}
fn queued(d: &Draft) -> Vec<Value> {
    d.poses
        .iter()
        .map(|(frame, joints)| json!({"frame":frame,"joints":joints.values().collect::<Vec<_>>()}))
        .collect()
}
fn request(root: &str, d: &Draft) -> Value {
    let mut a = json!({"rig_id":root,"poses":queued(d)});
    if d.pin {
        a["pin"] = json!({"joint":d.pin_joint,"start_frame":d.pin_range[0],"end_frame":d.pin_range[1],"offset_px":d.offset});
        if d.target_override {
            a["pin"]["target_px"] = json!(d.target);
        }
    }
    a
}
pub(super) fn draw(ui: &mut egui::Ui, s: &mut EditorState) {
    let Some(root) = root_of(s) else {
        build(ui, s);
        return;
    };
    let Ok(members) = rig2d::members(s, &root) else {
        return;
    };
    let joints: Vec<_> = members
        .iter()
        .map(|l| (l.rig2d.as_ref().unwrap().joint.clone(), l.id.clone()))
        .collect();
    let selected = s.selected().unwrap();
    let start = draft_at(s, selected);
    let id = ui.make_persistent_id(("rig-pose-draft", s.project.id.as_str(), root.as_str()));
    egui::CollapsingHeader::new("2D character animation").default_open(true).id_salt(id).show(ui,|ui|{
        let mut d=ui.data(|data|data.get_temp::<Draft>(id)).unwrap_or(start);
        let old=(d.joint.clone(),d.frame);
        egui::ComboBox::from_id_salt("name-joint").width(ui.available_width()).selected_text(&d.joint).show_ui(ui,|ui|{
            for (joint,_) in &joints{ui.selectable_value(&mut d.joint,joint.clone(),joint);}
        });
        if !joints.iter().any(|(j,_)|j==&d.joint){d.joint=joints[0].0.clone();}
        ui.horizontal_wrapped(|ui|{
            ui.label("Frame");
            ui.add(egui::DragValue::new(&mut d.frame).range(0..=s.last_frame().max(0) as u64));
            if ui.small_button("Playhead").clicked(){d.frame=s.frame(s.playhead_sec).max(0) as u64;}
            if ui.small_button("Sample").clicked(){
                d.status="Sampled native pose".into();
                d.rotation=f32::NAN;
            }
        });
        if old!=(d.joint.clone(),d.frame)||!d.rotation.is_finite(){
            if let Some((_,layer))=joints.iter().find(|(joint,_)|joint==&d.joint){
                if let Some(l)=crate::state::find_layer(&s.layers,layer){
                    let p=l.pose_at(d.frame as f32/s.fps());
                    d.rotation=p.rotation; d.position=p.position;d.scale=p.scale;
                }
            }
        }
        ui.horizontal_wrapped(|ui|{
            ui.label("Rotation");ui.add(egui::DragValue::new(&mut d.rotation).speed(0.7).range(-3600. ..=3600.).suffix("°"));
        });
        for (title,values,min,max) in [("Local center",&mut d.position,-8.,8.),("Scale",&mut d.scale,0.001,50.)] {
            ui.label(title);ui.horizontal_wrapped(|ui|{
                ui.add(egui::DragValue::new(&mut values[0]).speed(0.005).range(min..=max).prefix("X "));
                ui.add(egui::DragValue::new(&mut values[1]).speed(0.005).range(min..=max).prefix("Y "));
            });
        }
        egui::ComboBox::from_id_salt("joint-ease").selected_text(format!("{:?}",d.easing)).show_ui(ui,|ui|{
            for (value,name) in [(BorderShadowEasing::Linear,"Linear"),(BorderShadowEasing::EaseIn,"Ease in"),(BorderShadowEasing::EaseOut,"Ease out"),(BorderShadowEasing::EaseInOut,"Ease in/out")]{ui.selectable_value(&mut d.easing,value,name);}
        });
        let pose=json!({"joint":d.joint,"rotation":d.rotation,"position":d.position,"scale":d.scale,"easing":d.easing});
        if ui.add_sized([ui.available_width(),34.],egui::Button::new("Queue joint pose")).clicked(){
            let edits=d.poses.values().map(BTreeMap::len).sum::<usize>();
            let exists=d.poses.get(&d.frame).is_some_and(|p|p.contains_key(&d.joint));
            if exists || (edits<1024 && (d.poses.len()<128 || d.poses.contains_key(&d.frame))){
                d.poses.entry(d.frame).or_default().insert(d.joint.clone(),pose);
                d.status=format!("Queued pose: {} · frame {}",d.joint,d.frame);
            }else{d.status="Pose queue limit reached".into();}
        }
        ui.horizontal_wrapped(|ui|{
            ui.strong(format!("{} queued frames · {} joints",d.poses.len(),d.poses.values().map(BTreeMap::len).sum::<usize>()));
            if ui.small_button("Remove frame").clicked(){d.poses.remove(&d.frame);}
            if ui.small_button("Clear").clicked(){d.poses.clear();}
        });
        if !d.poses.is_empty(){
            ui.small(d.poses.keys().map(u64::to_string).collect::<Vec<_>>().join(", "));
        }
        ui.separator();
        ui.checkbox(&mut d.pin,"Plant a contact joint");
        if d.pin{
            if !joints.iter().any(|(j,_)|j==&d.pin_joint){d.pin_joint=joints[0].0.clone();}
            egui::ComboBox::from_id_salt("pin-joint").width(ui.available_width()).selected_text(&d.pin_joint).show_ui(ui,|ui|{
                for (joint,_) in &joints{ui.selectable_value(&mut d.pin_joint,joint.clone(),joint);}
            });
            ui.horizontal_wrapped(|ui|{
                ui.label("Start");ui.add(egui::DragValue::new(&mut d.pin_range[0]).range(0..=s.last_frame().max(0)as u64));
                ui.label("End");ui.add(egui::DragValue::new(&mut d.pin_range[1]).range(0..=s.last_frame().max(0)as u64));
            });
            ui.label("Contact offset (local art pixels)");
            ui.horizontal_wrapped(|ui|{
                ui.add(egui::DragValue::new(&mut d.offset[0]).range(-16384. ..=16384.).prefix("X "));
                ui.add(egui::DragValue::new(&mut d.offset[1]).range(-16384. ..=16384.).prefix("Y "));
            });
            ui.checkbox(&mut d.target_override,"Use fixed canvas point");
            if d.target_override{ui.horizontal_wrapped(|ui|{ui.add(egui::DragValue::new(&mut d.target[0]).range(-131072. ..=131072.).prefix("X "));ui.add(egui::DragValue::new(&mut d.target[1]).range(-131072. ..=131072.).prefix("Y "));});}
            ui.small("Holds this point from the first posed frame by baking root position keys. Top-level rig, pre-camera canvas. No IK.");
        }
        if ui.add_enabled(!d.poses.is_empty()||d.pin,egui::Button::new("Apply native pose sequence")).clicked(){
            let before=s.snapshot();
            match rig2d::pose_sequence(s,&request(&root,&d)){
                Ok(result)=>{
                    s.record_snapshot(before);
                    s.dirty=true;
                    s.playing=false;
                    d.poses.clear();
                    d.status=if let Some(px)=result["contact"]["max_residual_px"].as_f64(){format!("Applied · maximum contact error {px:.4}px")}else{"Applied editable joint keys".into()};
                }
                Err(err)=>d.status=err,
            }
        }
        ui.separator();
        // Motion presets work through the same native keyframe transaction as
        // the MCP tool. They never pretend a flat image is an articulated rig.
        egui::CollapsingHeader::new("Motion presets").default_open(false).show(ui, |ui| {
            let duration_id = id.with("motion-duration");
            let strength_id = id.with("motion-strength");
            let auto_id = id.with("motion-auto-duration");
            let mut auto_duration = ui.data(|v| v.get_temp::<bool>(auto_id)).unwrap_or(true);
            let mut length = ui.data(|v| v.get_temp::<u64>(duration_id)).unwrap_or_else(|| rig2d::motion_default_frames("tilt", s.fps()));
            let mut strength = ui.data(|v| v.get_temp::<f32>(strength_id)).unwrap_or(1.);
            ui.small(format!("Target: {} · from frame {}", d.joint, d.frame));
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut auto_duration,"Auto duration");
                if !auto_duration {
                    ui.label("Frames");
                    ui.add(egui::DragValue::new(&mut length).range(2..=7200));
                }
                ui.label("Strength");
                ui.add(egui::Slider::new(&mut strength,0.05..=1.).show_value(true));
            });
            ui.data_mut(|v| {v.insert_temp(duration_id,length);v.insert_temp(strength_id,strength);v.insert_temp(auto_id,auto_duration);});
            let mut chosen = None;
            ui.horizontal_wrapped(|ui| {
                for (preset,label) in [("tilt","Head tilt"),("sway","Sway"),("breathe","Breathe"),("blink-scale","Blink scale"),("talk-scale","Talk scale")] {
                    if ui.button(label).clicked() { chosen=Some(preset); }
                }
            });
            if auto_duration {ui.small("Auto: blink 0.2s; other motions 1s (frame-rate adjusted).");}
            ui.small("Rigid local motion. Use separate eye/mouth artwork; choose a span outside any existing affected-channel curve.");
            if let Some(preset)=chosen {
                let before=s.snapshot();
                let span = if auto_duration { rig2d::motion_default_frames(preset,s.fps()) } else { length };
                let end=d.frame.saturating_add(span);
                match rig2d::motion(s,&json!({"rig_id":root,"joints":[d.joint],"preset":preset,"start_frame":d.frame,"end_frame":end,"strength":strength})) {
                    Ok(result)=>{
                        s.record_snapshot(before);s.dirty=true;s.playing=false;
                        d.status=format!("Applied {} native motion keys",result["pose_count"].as_u64().unwrap_or(0));
                    }
                    Err(err)=>d.status=err,
                }
            }
        });
        if !d.status.is_empty(){ui.small(&d.status);}
        ui.data_mut(|data|data.insert_temp(id,d));
    });
}

// Creation uses already placed sibling art. No automatic segmentation or
// hidden image-only substitute; the user chooses every named joint and pivot.
fn bind_candidate(l: &Layer) -> bool {
    rig2d::can_rig(l)
        && l.rig2d.is_none()
        && l.binding.is_none()
        && l.transform_keyframes.is_empty()
        && l.scale.iter().all(|x| x.is_finite() && x.abs() >= 0.001)
}
/// Existing parts that the native rig inspector can actually edit or bind.
pub(super) fn entry_candidates(s: &EditorState) -> Vec<(String, String)> {
    let bindable = s
        .active_layers()
        .iter()
        .filter(|l| bind_candidate(l))
        .count();
    s.active_layers()
        .iter()
        .filter(|l| l.rig2d.is_some() || (bindable > 1 && bind_candidate(l)))
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect()
}

pub(super) fn available(s: &EditorState) -> bool {
    s.selected().is_some_and(|l| {
        l.rig2d.is_some()
            || (bind_candidate(l)
                && s.active_layers()
                    .iter()
                    .any(|p| p.id != l.id && bind_candidate(p)))
    })
}
#[derive(Clone)]
struct PartSpec {
    layer: String,
    name: String,
    parent: String,
    pivot: [f32; 2],
}
#[derive(Clone)]
struct Build {
    name: String,
    root_joint: String,
    root_pivot: [f32; 2],
    parts: Vec<PartSpec>,
    layer: String,
    joint: String,
    parent: String,
    pivot: [f32; 2],
    status: String,
}
fn build(ui: &mut egui::Ui, s: &mut EditorState) {
    let Some(root) = s.selected().filter(|l| bind_candidate(l)) else {
        ui.label("Select a valid named rig or an unbound, unanimated sibling shape, drawing, still image or null as the root.");
        return;
    };
    let root_id = root.id.clone();
    let root_name = root.name.clone();
    let candidates: Vec<_> = s
        .active_layers()
        .iter()
        .filter(|l| l.id != root_id && bind_candidate(l))
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect();
    if candidates.is_empty() {
        ui.label("Add separate unanimated sibling art for each body part first.");
        return;
    }
    let id = ui.make_persistent_id(("build-rig", s.project.id.as_str(), root_id.as_str()));
    let mut d = ui
        .data(|data| data.get_temp::<Build>(id))
        .unwrap_or_else(|| Build {
            name: root_name.clone(),
            root_joint: "torso".into(),
            root_pivot: [0.; 2],
            parts: Vec::new(),
            layer: candidates[0].0.clone(),
            joint: candidates[0].1.clone(),
            parent: "torso".into(),
            pivot: [0.; 2],
            status: String::new(),
        });
    ui.small(format!("Root: {root_name}. Arrange separate sibling cutout art in a neutral pose first. Pivots are project pixels from layer center (right/down)."));
    ui.label("Rig name");
    ui.text_edit_singleline(&mut d.name);
    ui.label("Root joint");
    ui.text_edit_singleline(&mut d.root_joint);
    ui.horizontal_wrapped(|ui| {
        ui.label("Root pivot");
        ui.add(
            egui::DragValue::new(&mut d.root_pivot[0])
                .range(-16384. ..=16384.)
                .prefix("X "),
        );
        ui.add(
            egui::DragValue::new(&mut d.root_pivot[1])
                .range(-16384. ..=16384.)
                .prefix("Y "),
        );
    });
    ui.separator();
    let remaining: Vec<_> = candidates
        .iter()
        .filter(|(layer, _)| !d.parts.iter().any(|p| p.layer == *layer))
        .collect();
    if !remaining.is_empty() && d.parts.len() < 63 {
        if !remaining.iter().any(|(id, _)| id == &d.layer) {
            d.layer = remaining[0].0.clone();
            d.joint = remaining[0].1.clone();
        }
        let old = d.layer.clone();
        egui::ComboBox::from_id_salt("cutout-layer")
            .width(ui.available_width())
            .selected_text(
                remaining
                    .iter()
                    .find(|(layer, _)| layer == &d.layer)
                    .map_or("Part", |(_, name)| name.as_str()),
            )
            .show_ui(ui, |ui| {
                for (layer, name) in &remaining {
                    ui.selectable_value(&mut d.layer, layer.clone(), name);
                }
            });
        if d.layer != old {
            d.joint = remaining
                .iter()
                .find(|(layer, _)| layer == &d.layer)
                .unwrap()
                .1
                .clone();
        }
        ui.label("Joint name");
        ui.text_edit_singleline(&mut d.joint);
        let parents: Vec<_> = std::iter::once(d.root_joint.clone())
            .chain(d.parts.iter().map(|p| p.name.clone()))
            .collect();
        if !parents.contains(&d.parent) {
            d.parent = d.root_joint.clone();
        }
        egui::ComboBox::from_id_salt("cutout-parent")
            .width(ui.available_width())
            .selected_text(format!("Parent: {}", d.parent))
            .show_ui(ui, |ui| {
                for parent in parents {
                    ui.selectable_value(&mut d.parent, parent.clone(), parent);
                }
            });
        ui.horizontal_wrapped(|ui| {
            ui.label("Pivot");
            ui.add(
                egui::DragValue::new(&mut d.pivot[0])
                    .range(-16384. ..=16384.)
                    .prefix("X "),
            );
            ui.add(
                egui::DragValue::new(&mut d.pivot[1])
                    .range(-16384. ..=16384.)
                    .prefix("Y "),
            );
        });
        if ui.button("Queue body part").clicked() {
            if d.joint.trim().is_empty()
                || d.joint == d.root_joint
                || d.parts.iter().any(|p| p.name == d.joint)
            {
                d.status = "Choose a distinct joint name".into();
            } else {
                d.parts.push(PartSpec {
                    layer: d.layer.clone(),
                    name: d.joint.clone(),
                    parent: d.parent.clone(),
                    pivot: d.pivot,
                });
                d.status = "Body part queued".into();
            }
        }
    }
    ui.strong(format!("{} queued joints", d.parts.len()));
    for part in &d.parts {
        ui.small(format!("{} → {}", part.parent, part.name));
    }
    if ui.small_button("Remove last part").clicked() {
        d.parts.pop();
    }
    if ui
        .add_enabled(!d.parts.is_empty(), egui::Button::new("Bind editable rig"))
        .clicked()
    {
        let before = s.snapshot();
        let dirty = s.dirty;
        let args = json!({"root_layer_id":root_id,"root_joint":d.root_joint,"name":d.name,"root_pivot_px":d.root_pivot,
            "joints":d.parts.iter().map(|p|json!({"joint":p.name,"layer_id":p.layer,"parent":p.parent,"pivot_px":p.pivot})).collect::<Vec<_>>()});
        match rig2d::create(s, &args) {
            Ok(id) => {
                s.select_layer(Some(id));
                s.tab = InspectorTab::Rig;
                s.record_snapshot(before);
                s.dirty = true;
                return;
            }
            Err(err) => {
                s.layers = before.layers;
                s.group_path = before.group_path;
                s.selected_layer = before.selected_layer;
                s.selected_ids = before.selected_ids;
                s.multi_select_mode = before.multi_select_mode;
                s.inspector_open = before.inspector_open;
                s.tab = before.tab;
                s.dirty = dirty;
                d.status = err;
            }
        }
    }
    if !d.status.is_empty() {
        ui.small(&d.status);
    }
    ui.data_mut(|data| data.insert_temp(id, d));
}
