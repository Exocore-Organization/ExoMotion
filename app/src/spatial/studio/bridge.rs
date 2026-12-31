//! Headless access to the native Studio draft. No independent camera or animation format.
use super::*;
mod builder;
use crate::animation::Curve;
pub(crate) use builder::{build, PRESETS};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
    Transform {
        part: usize,
        position: Option<Point>,
        rotation: Option<Point>,
        scale: Option<Point>,
        frame: Option<i64>,
        curve: Option<Curve>,
    },
    Aspect {
        size: [u32; 2],
    },
    Mesh {
        name: String,
        vertices: Vec<Point>,
        triangles: Vec<[usize; 3]>,
        rgb: [u8; 3],
        part: Option<usize>,
    },
    Camera {
        position: Option<[f32; 2]>,
        rotation: Option<Point>,
        lens: Option<f32>,
        eye: Option<Point>,
        reset: Option<bool>,
        frame: Option<i64>,
        curve: Option<Curve>,
    },
    CameraTrack {
        track: super::camera_track::Track,
    },
    Key {
        part: Option<usize>,
        frame: i64,
        action: KeyEdit,
    },
    Marker {
        frame: i64,
        enabled: bool,
    },
    Rename {
        part: usize,
        name: String,
    },
    Visible {
        part: usize,
        visible: bool,
    },
    Color {
        part: usize,
        rgb: Option<[u8; 3]>,
    },
    Light {
        direction: Option<Point>,
    },
    Look {
        settings: Option<crate::spatial::look::Look>,
    },
    Sky {
        settings: Option<crate::spatial::environment::Environment>,
    },
    PracticalLight {
        settings: Option<crate::spatial::practical::Settings>,
        frame: Option<i64>,
        power: Option<f32>,
    },
    Finish {
        settings: Option<crate::spatial::shader_finish::Settings>,
    },
    PlanarReflection {
        part: usize,
        settings: Option<crate::spatial::reflection::Reflection>,
    },
    Material {
        part: usize,
        settings: Option<crate::spatial::material::Material>,
    },
    ImportedSurface {
        part: usize,
        region: usize,
        metallic: Option<f32>,
        roughness: Option<f32>,
    },
    Pivot {
        part: usize,
        point: Point,
    },
    Parent {
        part: usize,
        parent: Option<usize>,
    },
    Arrange {
        parts: BTreeSet<usize>,
        axis: Axis,
        mode: Arrangement,
        frame: Option<i64>,
    },
    PlanarIk {
        upper: usize,
        lower: usize,
        end: usize,
        axis: super::rig::JointAxis,
        target: Point,
        bend: i8,
        frame: i64,
        end_rotation: Option<f32>,
        curve: Option<Curve>,
    },
    CopyPose {
        from: usize,
        to: usize,
        source_frame: i64,
        frame: i64,
        mirror_x: Option<bool>,
    },
    Group {
        parts: BTreeSet<usize>,
    },
    Ungroup {
        part: usize,
    },
    Delete {
        part: usize,
    },
    Duplicate {
        part: usize,
    },
    Cube,
    Character,
    CharacterGrouped,
    Text {
        text: String,
        depth: f32,
        font: Option<String>,
        font_upload_id: Option<String>,
        #[serde(skip)]
        custom_face: Option<String>,
        split: Option<bool>,
        part: Option<usize>,
    },
    SplitLetters {
        part: usize,
    },
    Extrude {
        name: String,
        points: Vec<[f32; 2]>,
        depth: f32,
    },
    MediaStart {
        part: usize,
        frame: i64,
    },
    Fit,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Axis {
    X,
    Y,
    Z,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Arrangement {
    Align,
    Distribute,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum KeyEdit {
    Delete,
    Move(i64),
    Duplicate(i64),
    Curve(Curve),
}

fn bounded<const N: usize>(v: [f32; N], min: f32, max: f32) -> Result<[f32; N], String> {
    if v.iter().all(|x| (min..=max).contains(x)) {
        Ok(v)
    } else {
        Err(format!("Expected finite values in {min}..{max}"))
    }
}
fn curve_ok(c: Curve) -> Result<Curve, String> {
    match c {
        Curve::Cubic([x, y, a, b]) => {
            bounded([x, a], 0., 1.)?;
            bounded([y, b], -10., 10.)?;
        }
        Curve::Motion { handle, .. } => {
            bounded(handle, 0., 1.)?;
        }
        _ => {}
    }
    Ok(c)
}
fn label(s: String) -> Result<String, String> {
    if s.trim().is_empty() || s.chars().count() > 80 || s.chars().any(char::is_control) {
        return Err("Use 1–80 printable characters".into());
    }
    Ok(s)
}
pub(crate) fn seed(kind: &str) -> Result<Model, String> {
    match kind {
        "cube" => Ok(Model::cube()),
        "actions" => Ok(Model::default()),
        "character" => Ok(Model::figure()),
        "character_grouped" => Model::figure().as_group("Character"),
        _ => Err("Choose cube or character, or use model_import".into()),
    }
}
pub(crate) fn extract(model: &Model, part: Option<usize>) -> Result<Model, String> {
    if !model.valid_parts() {
        return Err("Invalid part ranges".into());
    }
    match part {
        Some(i) if i < model.parts.len() => Ok(model.branch(i)),
        Some(_) => Err("Unknown part".into()),
        None => Ok(model.clone()),
    }
}
pub(crate) fn stats(m: &Model) -> Value {
    json!({"triangles":m.faces.len(),"objects":m.parts.len(),"media":m.surfaces().count(),"import_note":m.import_note,"import_normalization":m.import_normalization,"imported_textures":m.textures.len(),"imported_surface_regions":m.parts.iter().map(|p|p.imported.len()).sum::<usize>()})
}
pub(crate) fn inspect(
    s: &EditorState,
    part: Option<usize>,
    frame: Option<i64>,
) -> Result<Value, String> {
    let mut st = draft(s, false)?;
    if let Some(t) = frame {
        st.go(t)?;
    }
    if let Some(i) = part {
        st.pick(i)?;
    }
    let world = st.model.at_time(st.seq.time(), false);
    let hidden = st.model.group_styles().0;
    let tracks=st.model.parts.iter().enumerate().filter(|(i,_)|part.is_none_or(|p|p==*i)).map(|(i,p)|{
        let mut row=json!({"part":i,"name":p.name,"parent":p.parent,"group":p.group,"owner":p.owner,
        "world_pivot":world[i].point(p.pivot),"pivot":p.pivot,"position":p.offset,"rotation":p.angles,"scale":p.scale,"visible":!p.hidden,"visible_in_scene":!p.hidden&&!hidden[i],
        "color_override":p.color,"material":p.material,"reflection":p.reflection,"reflection_supported":st.model.shot.is_none()&&st.model.planar_receiver(i),"material_supported":st.model.shot.is_none()&&!p.group&&p.surface.is_none(),"smooth_supported":st.model.shot.is_none()&&!p.group&&p.surface.is_none()&&st.model.end(i)-p.start<=65_536,"font":p.face.as_deref().map(|f|match f.as_str(){"Inter"|"Lora"|"Mono"=>f.as_str(),_=>"custom"}),"text":p.text,"key_count":p.keys.len(),"triangles":st.model.end(i)-p.start});
        if !p.imported.is_empty(){row["imported_surfaces"]=json!(p.imported.iter().enumerate().map(|(region,r)|json!({"region":region,"triangles":r.count,"textured":r.texture.is_some(),"authored_normals":r.normals.is_some(),"metallic":r.metallic,"roughness":r.roughness,"alpha_cutoff":r.cutoff,"unlit":r.unlit})).collect::<Vec<_>>());}
        if let Some(surface)=&p.surface{row["media"]=json!({"size":surface.size,"start":surface.start,"duration_ms":surface.duration_ms,"silent":true});}
        if part.is_some(){
            row["keys"]=st.track(&p.keys);
            if !p.group {
                let mut lo=[f32::MAX;3];let mut hi=[f32::MIN;3];
                let mut wlo=lo;let mut whi=hi;
                for (tri,_) in &st.model.faces[p.start..st.model.end(i)]{
                    for v in tri {
                        let w=world[i].point(*v);
                        for j in 0..3{
                            lo[j]=lo[j].min(v[j]);
                            hi[j]=hi[j].max(v[j]);
                            wlo[j]=wlo[j].min(w[j]);
                            whi[j]=whi[j].max(w[j]);
                        }
                    }
                }
                row["world_bounds"]=json!([wlo,whi]);
                row["source_bounds"]=json!([lo,hi]);
                row["first_face_rgb"]=json!(st.model.faces[p.start].1);
            }
        }
        row
    }).collect::<Vec<_>>();
    Ok(
        json!({"layer_id":st.target,"stats":stats(&st.model),"parts":tracks,"light":st.model.light,"look":st.model.look,"sky":st.model.sky,"sky_supported":st.model.shot.is_none(),"finish":st.model.finish,"finish_last_render":crate::spatial::shader_finish::last_report(),"look_supported":st.model.shot.is_none(),"practical_light":st.model.practical.as_ref().map(|l|json!({"settings":l.settings,"power":l.sample(st.seq.time()),"keys":l.keys.iter().map(|k|json!({"frame":st.seq.at(k.time),"power":k.power})).collect::<Vec<_>>()})),
        "frame":st.seq.frame,"first_frame":st.seq.first,"last_frame":st.seq.last,"fps":st.seq.fps,
        "markers":s.markers.iter().map(|t|s.frame(*t)).collect::<Vec<_>>(),
        "camera":{"frame_size":st.views.project,"position":st.seq.position,"eye":st.seq.eye,"rotation":[st.pose[0],st.pose[1],st.seq.roll],"lens":st.pose[2],"keys":st.track(&st.seq.camera_keys)}}),
    )
}
fn draft(s: &EditorState, creating: bool) -> Result<Studio, String> {
    let l = s.selected().ok_or("Select a 3D layer")?;
    let model = l.model.as_deref().ok_or("Layer is not a native 3D scene")?;
    if !model.valid_parts() || (!creating && model.parts.is_empty()) {
        return Err("Invalid scene object ranges".into());
    }
    let mut st = Studio::new(l.name.clone(), model.clone());
    st.target = Some(l.id.clone());
    st.pose = l.orbit;
    st.initialize(s);
    Ok(st)
}
pub(crate) fn replace_media(s: &mut EditorState, part: usize, mut m: Model) -> Result<(), String> {
    let scene = s
        .selected_mut()
        .and_then(|l| l.model.as_mut())
        .ok_or("Missing scene")?;
    let scene = Arc::make_mut(scene);
    let p = scene
        .parts
        .get(part)
        .filter(|p| p.surface.is_some())
        .ok_or("Choose a media part")?;
    if scene.end(part) - p.start != 2 {
        return Err("Invalid media surface".into());
    }
    if scene
        .surfaces()
        .filter(|(i, _)| *i != part)
        .chain(m.surfaces())
        .map(|(_, s)| s.uri.len())
        .sum::<usize>()
        > 32 << 20
    {
        return Err("Scene media exceeds 24 MiB".into());
    }
    let start = p.start;
    scene.faces[start..start + 2].copy_from_slice(&m.faces);
    scene.parts[part].surface = m.parts[0].surface.take();
    Ok(())
}
pub(crate) fn edit(
    s: &mut EditorState,
    add: Option<Model>,
    ops: Vec<Action>,
) -> Result<(), String> {
    let mut st = draft(s, true)?;
    if st.model.parts.is_empty()
        && !matches!(
            ops.first(),
            Some(
                Action::Cube
                    | Action::Character
                    | Action::CharacterGrouped
                    | Action::Text { part: None, .. }
                    | Action::Mesh { part: None, .. }
                    | Action::Extrude { .. }
            )
        )
    {
        return Err("Start the scene with a cube, character, mesh, extrusion or text".into());
    }
    let mut aspect = None;
    if let Some(m) = add {
        st.append_checked(m)?;
    }
    for (i, op) in ops.into_iter().enumerate() {
        if let Action::Aspect { size } = &op {
            aspect = Some(*size);
        }
        st.apply_action(op)
            .map_err(|e| format!("Action {i}: {e}"))?;
    }
    if st.model.parts.is_empty() || !st.model.valid_parts() {
        return Err("Empty or invalid scene. Delete the layer to remove the whole scene.".into());
    }
    st.seek(s.frame(s.playhead_sec));
    if let Some([w, h]) = aspect {
        s.project.width = w;
        s.project.height = h;
    }
    let l = s.selected_mut().ok_or("Missing scene")?;
    if aspect.is_some() {
        l.scale = [1.; 2];
    }
    l.model = Some(Arc::new(st.model));
    st.seq.write_camera(l, st.pose);
    s.markers = st.seq.marks;
    Ok(())
}
impl Studio {
    fn track(&self, keys: &[motion::Key]) -> Value {
        Value::Array(
            keys.iter()
                .map(|k| json!({"frame":self.seq.at(k.time),"pose":k.pose,"curve":k.curve}))
                .collect(),
        )
    }
    fn pick(&mut self, i: usize) -> Result<(), String> {
        if i >= self.model.parts.len() {
            return Err(format!(
                "Unknown part {i}. Refresh scene3d_get after structural edits."
            ));
        }
        self.kit.level = self.model.parts[i].owner;
        self.select(i);
        Ok(())
    }
    fn go(&mut self, t: i64) -> Result<(), String> {
        if !(self.seq.first..=self.seq.last).contains(&t) {
            return Err(format!(
                "Frame outside scene {}..{}",
                self.seq.first, self.seq.last
            ));
        }
        self.seek(t);
        Ok(())
    }
    fn append_checked(&mut self, m: Model) -> Result<(), String> {
        let before = self.model.parts.len();
        self.kit.level = None;
        self.add(m);
        if self.model.parts.len() <= before {
            return Err(self.message.clone());
        }
        Ok(())
    }
    fn commit_key(&mut self, frame: Option<i64>, curve: Option<Curve>) -> Result<(), String> {
        if frame.is_none() && (!self.keys().is_empty() || curve.is_some()) {
            return Err("Specify frame to edit an animated track or set a curve".into());
        }
        if self.seq.camera {
            self.seq.camera_dirty = true;
        }
        if frame.is_some() {
            self.message.clear();
            self.record(self.key_index().is_err());
            if !self.message.is_empty() {
                return Err(self.message.clone());
            }
            let i = self.key_index().map_err(|_| "Failed to set key")?;
            if let Some(c) = curve {
                self.keys_mut()[i].curve = curve_ok(c)?;
            }
        }
        Ok(())
    }
    fn apply_action(&mut self, op: Action) -> Result<(), String> {
        use Action::*;
        match op {
            Transform {
                part,
                position,
                rotation,
                scale,
                frame,
                curve,
            } => {
                if position.is_none() && rotation.is_none() && scale.is_none() {
                    return Err("Provide position, rotation or scale".into());
                }
                self.pick(part)?;
                if let Some(t) = frame {
                    self.go(t)?;
                }
                let p = &mut self.model.parts[part];
                if let Some(v) = position {
                    p.offset = bounded(v, -1., 1.)?;
                }
                if let Some(v) = rotation {
                    p.angles = bounded(v, -360., 360.)?;
                }
                if let Some(v) = scale {
                    p.scale = bounded(v, 0.01, 5.)?;
                }
                self.commit_key(frame, curve)?;
            }
            Aspect { size: [w, h] } => {
                if ![w, h].iter().all(|v| (64..=4096).contains(v) && v % 2 == 0)
                    || w.max(h) > 16 * w.min(h)
                {
                    return Err(
                        "Use even dimensions from 64 to 4096 and aspect at most 16:1".into(),
                    );
                }
                self.model.camera_frame = Some([w, h]);
            }
            Mesh {
                name,
                vertices,
                triangles,
                rgb,
                part,
            } => {
                let mut mesh = Model::default();
                if vertices.len() < 3 || triangles.is_empty() || triangles.len() > MAX_TRIANGLES {
                    return Err("Provide vertices and at least one indexed triangle".into());
                }
                for v in &vertices {
                    bounded(*v, -MAX_AUTHORED_VERTEX, MAX_AUTHORED_VERTEX)?;
                }
                for ids in triangles {
                    if ids.iter().any(|&i| i >= vertices.len())
                        || ids[0] == ids[1]
                        || ids[0] == ids[2]
                        || ids[1] == ids[2]
                    {
                        return Err("Invalid mesh triangle indices".into());
                    }
                    mesh.faces.push((ids.map(|i| vertices[i]), rgb));
                }
                let name = label(name)?;
                if let Some(i) = part {
                    self.pick(i)?;
                    let p = &self.model.parts[i];
                    if p.group || p.surface.is_some() || p.text.is_some() {
                        return Err("Choose a mesh part".into());
                    }
                    let start = p.start;
                    let end = self.model.end(i);
                    let n = mesh.faces.len();
                    if self.model.faces.len() - (end - start) + n > MAX_SCENE_FACES {
                        return Err("Scene triangle limit reached".into());
                    }
                    self.model.faces.splice(start..end, mesh.faces);
                    for p in &mut self.model.parts[i + 1..] {
                        p.start = p.start - (end - start) + n;
                    }
                    self.model.parts[i].name = name;
                    self.model.parts[i].imported.clear();
                } else {
                    mesh.parts.push(Part::new(0, &name));
                    mesh.centers()?;
                    self.append_checked(mesh)?;
                }
            }
            Camera {
                position,
                rotation,
                lens,
                eye,
                reset,
                frame,
                curve,
            } => {
                if position.is_none()
                    && rotation.is_none()
                    && lens.is_none()
                    && eye.is_none()
                    && reset != Some(true)
                {
                    return Err("Provide a camera change".into());
                }
                self.kit.level = None;
                self.select_camera();
                if let Some(t) = frame {
                    self.go(t)?;
                }
                if reset == Some(true) {
                    self.pose = [0.; 3];
                    self.seq.eye = None;
                    self.seq.roll = 0.;
                    self.seq.position = [0.; 2];
                }
                if let Some(v) = eye {
                    self.seq.eye = Some(bounded(v, -100., 100.)?);
                }
                if let Some(v) = position {
                    self.seq.position = bounded(v, -2., 2.)?;
                }
                if let Some(v) = rotation {
                    let [x, y, z] = bounded(v, -360., 360.)?;
                    self.pose[0] = x;
                    self.pose[1] = y;
                    self.seq.roll = z;
                }
                if let Some(v) = lens {
                    self.pose[2] = bounded([v], -1000., 1000.)?[0];
                }
                self.commit_key(frame, curve)?;
            }
            CameraTrack { track } => {
                self.author_camera_track(&track)?;
            }
            Key {
                part,
                frame,
                action,
            } => {
                if let Some(i) = part {
                    self.pick(i)?;
                } else {
                    self.kit.level = None;
                    self.select_camera();
                }
                self.go(frame)?;
                let i = self.key_index().map_err(|_| "No key at frame")?;
                match action {
                    KeyEdit::Curve(c) => self.keys_mut()[i].curve = curve_ok(c)?,
                    KeyEdit::Delete => {
                        self.keys_mut().remove(i);
                    }
                    KeyEdit::Move(t) | KeyEdit::Duplicate(t) => {
                        self.go(t)?;
                        if self.key_index().is_ok() {
                            return Err("Destination frame occupied".into());
                        }
                        let mut key = self.keys()[i];
                        if matches!(action, KeyEdit::Move(_)) {
                            self.keys_mut().remove(i);
                        }
                        if self.keys().len() >= 4096 {
                            return Err("Track is full".into());
                        }
                        key.time = self.seq.time();
                        let j = self.keys().partition_point(|k| k.time < key.time);
                        self.keys_mut().insert(j, key);
                    }
                }
            }
            Marker { frame, enabled } => {
                self.go(frame)?;
                let fps = self.seq.fps;
                self.seq
                    .marks
                    .retain(|t| (*t * fps).round() as i64 != frame);
                if enabled {
                    self.seq.marks.push(frame as f32 / fps);
                    self.seq.marks.sort_by(f32::total_cmp);
                }
            }
            Rename { part, name } => {
                self.pick(part)?;
                self.model.parts[part].name = label(name)?;
            }
            Visible { part, visible } => {
                self.pick(part)?;
                self.model.parts[part].hidden = !visible;
            }
            Color { part, rgb } => {
                self.pick(part)?;
                self.model.parts[part].color = rgb;
            }
            Light { direction } => {
                if direction == Some([0.; 3]) {
                    return Err("Use a nonzero light direction".into());
                }
                self.model.light = direction.map(|v| bounded(v, -1., 1.)).transpose()?;
            }
            Look { settings } => {
                if self.model.shot.is_some() {
                    return Err("Cinematic look applies to native editable mesh scenes, not imported sampled shot cameras".into());
                }
                self.model.look = settings
                    .map(crate::spatial::look::Look::validate)
                    .transpose()?;
            }
            Sky { settings } => {
                if settings.is_some() && self.model.shot.is_some() {
                    return Err("Sky environment requires a native editable mesh scene; imported sampled-shot cameras are unsupported".into());
                }
                self.model.sky = settings
                    .map(crate::spatial::environment::Environment::validate)
                    .transpose()?;
            }
            PracticalLight {
                settings,
                frame,
                power,
            } => {
                if self.model.shot.is_some() {
                    return Err("Practical light requires a native editable mesh scene".into());
                }
                if let Some(settings) = settings {
                    let settings = settings.validate()?;
                    self.model
                        .practical
                        .get_or_insert_with(Default::default)
                        .settings = settings;
                }
                match (frame, power) {
                    (Some(frame), Some(power)) => {
                        self.go(frame)?;
                        let time = self.seq.time();
                        self.model
                            .practical
                            .as_mut()
                            .ok_or("Configure the practical light before setting a key")?
                            .key(time, power)?;
                    }
                    (None, None) => {
                        if settings.is_none() {
                            self.model.practical = None;
                        }
                    }
                    _ => {
                        return Err(
                            "Provide both frame and power to set a practical-light intensity key"
                                .into(),
                        )
                    }
                }
            }
            Finish { settings } => {
                if settings.is_some() && self.model.shot.is_some() {
                    return Err("Advanced finish requires native editable mesh rendering".into());
                }
                self.model.finish = settings
                    .map(crate::spatial::shader_finish::Settings::validate)
                    .transpose()?;
            }
            PlanarReflection { part, settings } => {
                self.pick(part)?;
                if settings.is_some() {
                    if self.model.shot.is_some() || !self.model.planar_receiver(part) {
                        return Err("Planar reflection requires a separate coplanar solid mesh receiver (not a cube, group, or media plane).".into());
                    }
                    if self.model.parts[part].reflection.is_none()
                        && self
                            .model
                            .parts
                            .iter()
                            .filter(|p| p.reflection.is_some())
                            .count()
                            >= crate::spatial::reflection::MAX_RECEIVERS
                    {
                        return Err("Two actual planar reflection receivers are supported per scene. Disable another receiver first.".into());
                    }
                }
                self.model.parts[part].reflection = settings
                    .map(crate::spatial::reflection::Reflection::validate)
                    .transpose()?;
            }
            Material { part, settings } => {
                self.pick(part)?;
                if self.model.shot.is_some()
                    || self.model.parts[part].group
                    || self.model.parts[part].surface.is_some()
                {
                    return Err(
                        "Procedural materials require a solid mesh part in a native editable scene"
                            .into(),
                    );
                }
                if settings.is_some_and(|m| m.smooth)
                    && self.model.end(part) - self.model.parts[part].start > 65_536
                {
                    return Err("Smooth lighting supports parts up to 65,536 triangles. Use flat procedural material for larger parts or split them into editable objects.".into());
                }
                self.model.parts[part].material = settings
                    .map(crate::spatial::material::Material::validate)
                    .transpose()?;
            }
            ImportedSurface {
                part,
                region,
                metallic,
                roughness,
            } => {
                self.pick(part)?;
                let p = &mut self.model.parts[part];
                if p.material.is_some() {
                    return Err("Disable procedural material override first".into());
                }
                let r = p
                    .imported
                    .get_mut(region)
                    .ok_or("Unknown imported surface region")?;
                let valid = |v: f32| v.is_finite() && (0. ..=1.).contains(&v);
                if metallic.is_some_and(|v| !valid(v)) || roughness.is_some_and(|v| !valid(v)) {
                    return Err("Metallic and roughness must be 0–1".into());
                }
                if let Some(v) = metallic {
                    r.metallic = v;
                }
                if let Some(v) = roughness {
                    r.roughness = v;
                }
            }
            Pivot { part, point } => {
                self.pick(part)?;
                self.model.parts[part].move_pivot(bounded(point, -1., 1.)?);
            }
            Parent { part, parent } => {
                self.pick(part)?;
                if parent.is_some_and(|j| !kit::can_link(&self.model.parts, j, part)) {
                    return Err("Invalid parent or cycle".into());
                }
                self.model.parts[part].parent = parent;
            }
            CopyPose {
                from,
                to,
                source_frame,
                frame,
                mirror_x,
            } => {
                self.pick(from)?;
                self.go(source_frame)?;
                let mut pose = self.model.parts[from].pose();
                if mirror_x == Some(true) {
                    pose.offset[0] = -pose.offset[0];
                    pose.angles[1] = -pose.angles[1];
                    pose.angles[2] = -pose.angles[2];
                }
                self.pick(to)?;
                self.go(frame)?;
                self.model.parts[to].set_pose(pose);
                self.commit_key(Some(frame), None)?;
            }
            Arrange {
                parts,
                axis,
                mode,
                frame,
            } => {
                let axis = match axis {
                    Axis::X => 0,
                    Axis::Y => 1,
                    Axis::Z => 2,
                };
                let distribute = matches!(mode, Arrangement::Distribute);
                let n = parts.len();
                if n < 2 + usize::from(distribute) {
                    return Err("Align at least two parts or distribute at least three".into());
                }
                if let Some(t) = frame {
                    self.go(t)?;
                }
                let mut ordered = Vec::with_capacity(n);
                let mut parent = None;
                for i in parts {
                    self.pick(i)?;
                    let p = &self.model.parts[i];
                    if parent
                        .replace(p.parent)
                        .is_some_and(|prev| prev != p.parent)
                    {
                        return Err("Arrange requires parts sharing a transform parent".into());
                    }
                    ordered.push((p.center()[axis], i));
                }
                ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (low, high) = (ordered[0].0, ordered[n - 1].0);
                for (rank, (_, i)) in ordered.into_iter().enumerate() {
                    self.pick(i)?;
                    let p = &mut self.model.parts[i];
                    let factor = if distribute {
                        rank as f32 / (n - 1) as f32
                    } else {
                        0.5
                    };
                    p.offset[axis] =
                        bounded([low + (high - low) * factor - p.pivot[axis]], -1., 1.)?[0];
                    self.commit_key(frame, None)?;
                }
            }
            PlanarIk {
                upper,
                lower,
                end,
                axis,
                target,
                bend,
                frame,
                end_rotation,
                curve,
            } => {
                self.planar_ik(
                    super::rig::IkTarget {
                        upper,
                        lower,
                        end,
                        axis,
                        target,
                        bend,
                        frame,
                        end_rotation,
                    },
                    curve.map(curve_ok).transpose()?,
                )?;
            }
            Group { parts } => {
                if parts.len() < 2 {
                    return Err("Select two or more sibling parts".into());
                }
                for &i in &parts {
                    self.pick(i)?;
                }
                self.kit.selected = parts.into_iter().collect();
                self.group_selected()?;
            }
            Ungroup { part } => {
                self.pick(part)?;
                if !self.model.parts[part].group {
                    return Err("Expected a group".into());
                }
                let count = self.model.parts.len();
                self.remove();
                if self.model.parts.len() == count {
                    return Err(self.message.clone());
                }
            }
            Delete { part } => {
                self.pick(part)?;
                self.kit.selected = vec![part];
                self.delete_parts();
                if self.model.parts.is_empty() {
                    return Err("Use layer_delete to remove the last object".into());
                }
            }
            Duplicate { part } => {
                self.pick(part)?;
                self.append_checked(self.model.branch(part))?;
            }
            Cube => self.append_checked(Model::cube())?,
            Character => self.append_checked(Model::figure())?,
            CharacterGrouped => self.append_checked(Model::figure().as_group("Character")?)?,
            Text {
                text,
                depth,
                font,
                font_upload_id,
                custom_face,
                split,
                part,
            } => {
                let text = label(text)?;
                bounded([depth], 0.01, 0.5)?;
                if font
                    .as_deref()
                    .is_some_and(|f| !matches!(f, "Inter" | "Mono" | "Lora"))
                {
                    return Err("Choose Inter, Mono or Lora".into());
                }
                if font_upload_id.is_some() != custom_face.is_some()
                    || (font.is_some() && custom_face.is_some())
                {
                    return Err("Choose one built-in font or font_upload_id".into());
                }
                let font = font.or(custom_face);
                if let Some(i) = part {
                    self.pick(i)?;
                    if self.model.parts[i].text.is_none() {
                        return Err("Expected editable 3D text".into());
                    }
                    self.text = text;
                    self.depth = depth;
                    if let Some(f) = font {
                        self.model.parts[i].face = Some(Arc::new(f));
                    }
                    self.set_text();
                    if !self.message.is_empty() {
                        return Err(self.message.clone());
                    }
                    if split == Some(true) {
                        let n = self.model.parts.len();
                        self.split_letters();
                        if self.model.parts.len() <= n {
                            return Err(self.message.clone());
                        }
                    }
                } else {
                    let mut m = lettering::with_face(
                        &text,
                        depth,
                        split.unwrap_or(false),
                        font.as_deref(),
                    )?;
                    if !split.unwrap_or(false) {
                        m.parts[0].face = font.map(Arc::new);
                    }
                    self.append_checked(m)?;
                }
            }
            SplitLetters { part } => {
                self.pick(part)?;
                if self.model.parts[part].text.is_none() {
                    return Err("Expected editable 3D text".into());
                }
                let n = self.model.parts.len();
                self.split_letters();
                if self.model.parts.len() <= n {
                    return Err(self.message.clone());
                }
            }
            Extrude {
                name,
                points,
                depth,
            } => {
                bounded([depth], 0.01, 0.5)?;
                if !(3..=128).contains(&points.len()) {
                    return Err("Use 3 to 128 points".into());
                }
                let path = points
                    .into_iter()
                    .map(|p| bounded(p, -1., 1.).map(Pos2::from))
                    .collect::<Result<Vec<_>, _>>()?;
                self.append_checked(kit::extrude(&path, depth, &label(name)?)?)?;
            }
            MediaStart { part, frame } => {
                self.pick(part)?;
                self.go(frame)?;
                let surface = self.model.parts[part]
                    .surface
                    .as_mut()
                    .ok_or("Expected scene media")?;
                Arc::make_mut(surface).start = self.seq.time();
            }
            Fit => {
                if self.model.parts.iter().any(|p| !p.keys.is_empty()) {
                    return Err("Use Fit before animating".into());
                }
                self.fit_objects();
            }
        }
        Ok(())
    }
}
