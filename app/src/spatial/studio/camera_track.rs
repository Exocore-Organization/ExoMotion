//! Native look-at choreography. Bake into ordinary Studio camera keys so the
//! exact same track renders, seeks, exports and remains manually editable.
use super::*;
use crate::{animation::Curve, state::BorderShadowEasing};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Track {
    pub start_frame: i64,
    pub end_frame: i64,
    pub eye_start: Point,
    pub eye_end: Point,
    pub target_part: Option<usize>,
    pub target: Option<Point>,
    #[serde(default)]
    pub target_offset: Point,
    #[serde(default)]
    pub relative_eye: bool,
    pub lens_start: f32,
    pub lens_end: f32,
    #[serde(default = "default_step")]
    pub step: i64,
    #[serde(default = "ease")]
    pub easing: BorderShadowEasing,
}
fn default_step() -> i64 {
    1
}
fn ease() -> BorderShadowEasing {
    BorderShadowEasing::EaseInOut
}
fn range(p: Point, max: f32) -> bool {
    p.iter().all(|x| x.is_finite() && x.abs() <= max)
}
/// FlightView defines the camera's back vector using these same axes.
fn look_at(eye: Point, target: Point, prior_yaw: f32) -> Result<[f32; 2], String> {
    let d = std::array::from_fn::<_, 3, _>(|i| eye[i] - target[i]);
    let length = (d.iter().map(|x| x * x).sum::<f32>()).sqrt();
    if length < 0.025 || !length.is_finite() {
        return Err("Camera eye crosses its target".into());
    }
    let pitch = (d[1] / length).clamp(-1., 1.).asin().to_degrees();
    let raw = if d[0].hypot(d[2]) < 1e-5 {
        prior_yaw
    } else {
        (-d[0]).atan2(d[2]).to_degrees()
    };
    // Equivalent angle nearest the previous key, avoiding a ±180 jump.
    let yaw = prior_yaw + (raw - prior_yaw + 180.).rem_euclid(360.) - 180.;
    Ok([pitch, yaw])
}
impl Studio {
    pub(super) fn author_camera_track(&mut self, t: &Track) -> Result<usize, String> {
        if t.start_frame > t.end_frame
            || t.start_frame < self.seq.first
            || t.end_frame > self.seq.last
            || !(1..=120).contains(&t.step)
        {
            return Err("Choose ordered frames inside this scene and step 1–120".into());
        }
        let span = t.end_frame - t.start_frame;
        let count = span / t.step + 1 + i64::from(span % t.step != 0);
        if count > 240 {
            return Err(
                "Camera track supports at most 240 samples; increase step or split the shot".into(),
            );
        }
        if !range(t.eye_start, 100.)
            || !range(t.eye_end, 100.)
            || !range(t.target_offset, 100.)
            || t.target.is_some_and(|v| !range(v, 100.))
            || ![t.lens_start, t.lens_end]
                .iter()
                .all(|v| (-600. ..=600.).contains(v))
        {
            return Err("Invalid camera eye, target or lens".into());
        }
        let part = match (t.target_part, t.target) {
            (Some(i), None) if i < self.model.parts.len() => Some(i),
            (None, Some(_)) => None,
            _ => return Err("Choose exactly one existing target_part or fixed target".into()),
        };
        let mut sampled = Vec::with_capacity(count as usize);
        let previous = self
            .seq
            .camera_keys
            .iter()
            .rev()
            .find(|k| self.seq.at(k.time) < t.start_frame);
        let mut yaw = previous.map_or(0., |k| k.pose.angles[1]);
        for n in 0..count {
            let frame = (t.start_frame + n * t.step).min(t.end_frame);
            let local = frame as f32 / self.seq.fps - self.seq.origin;
            let u = if span == 0 {
                0.
            } else {
                t.easing
                    .sample((frame - t.start_frame) as f32 / span as f32)
            };
            let target = if let Some(i) = part {
                let world = self.model.at_time(local, true);
                world[i].point(self.model.parts[i].pivot)
            } else {
                t.target.unwrap()
            };
            let target = std::array::from_fn(|i| target[i] + t.target_offset[i]);
            let eye = std::array::from_fn(|i| {
                t.eye_start[i]
                    + (t.eye_end[i] - t.eye_start[i]) * u
                    + if t.relative_eye { target[i] } else { 0. }
            });
            if !range(eye, 100.) || !range(target, 200.) {
                return Err("Camera tracking path exceeds bounded native coordinates".into());
            }
            let [pitch, next_yaw] = look_at(eye, target, yaw)?;
            if next_yaw.abs() > 3600. {
                return Err("Excessive unwrapped camera yaw".into());
            }
            yaw = next_yaw;
            sampled.push(motion::Key {
                time: local,
                pose: motion::Pose {
                    eye: Some(eye),
                    offset: [0.; 3],
                    angles: [pitch, yaw, t.lens_start + (t.lens_end - t.lens_start) * u],
                    scale: [1.; 3],
                },
                curve: Curve::Preset(BorderShadowEasing::Linear),
            });
        }
        let mut track: Vec<_> = self
            .seq
            .camera_keys
            .iter()
            .copied()
            .filter(|k| !(t.start_frame..=t.end_frame).contains(&self.seq.at(k.time)))
            .collect();
        if track.len() + sampled.len() > 4096 {
            return Err("Camera track exceeds native key limit".into());
        }
        // Validation finishes before touching the draft. Outside keys remain
        // intact, only this interval's camera keys are replaced.
        track.extend(sampled);
        track.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.seq.camera_keys = track;
        self.seq.camera_dirty = true;
        self.seq.playing = None;
        self.kit.level = None;
        self.select_camera();
        self.seek(t.start_frame);
        self.message = format!("{count} editable look-at camera keys");
        Ok(count as usize)
    }

    pub(super) fn camera_tracking_controls(&mut self, ui: &mut egui::Ui) {
        let id =
            ui.make_persistent_id(("look-at-track", self.target.as_deref(), self.name.as_str()));
        egui::CollapsingHeader::new("Camera shot tracking").id_salt(id).show(ui,|ui|{
            let mut track=ui.data(|d|d.get_temp::<Track>(id)).unwrap_or_else(||Track{
                start_frame:self.seq.frame,end_frame:(self.seq.frame+2*self.seq.fps as i64).min(self.seq.last),
                eye_start:[0.,-0.12,1.8],eye_end:[0.35,-0.08,1.5],target_part:Some(self.active),
                target:None,target_offset:[0.;3],relative_eye:true,lens_start:0.,lens_end:0.,
                step:1,easing:ease()});
            if track.target.is_none() && track.target_part.is_none_or(|i|i>=self.model.parts.len()){track.target_part=Some(self.active.min(self.model.parts.len().saturating_sub(1)));}
            ui.small("Bake an eased camera path aimed at a selected moving object. Native editable keys; replaces camera keys only in this range.");
            let mut fixed=track.target.is_some();
            if ui.checkbox(&mut fixed,"Aim at fixed world point").changed(){
                if fixed{track.target=Some([0.;3]);track.target_part=None;}
                else{track.target=None;track.target_part=Some(self.active.min(self.model.parts.len().saturating_sub(1)));}
            }
            if fixed{
                ui.horizontal_wrapped(|ui|{
                    for (axis,v) in ["X","Y","Z"].into_iter().zip(track.target.as_mut().unwrap()){
                        ui.add(egui::DragValue::new(v).speed(0.01).range(-100. ..=100.).prefix(format!("{axis} ")));
                    }
                });
            }else{
            egui::ComboBox::from_id_salt("tracking-target")
                .width(ui.available_width().max(80.))
                .selected_text(track.target_part.and_then(|i|self.model.parts.get(i)).map_or("Select target",|p|p.name.as_str()))
                .show_ui(ui,|ui|{
                    for (i,p) in self.model.parts.iter().enumerate() {
                        ui.selectable_value(&mut track.target_part,Some(i),format!("{} {}",i+1,p.name));
                    }
                });
            }
            ui.horizontal_wrapped(|ui|{
                ui.label("Start");ui.add(egui::DragValue::new(&mut track.start_frame).range(self.seq.first..=self.seq.last));
                ui.label("End");ui.add(egui::DragValue::new(&mut track.end_frame).range(self.seq.first..=self.seq.last));
                if ui.small_button("Use playhead").clicked(){track.start_frame=self.seq.frame;track.end_frame=(self.seq.frame+2*self.seq.fps as i64).min(self.seq.last);}
            });
            ui.checkbox(&mut track.relative_eye,"Follow target with eye offsets");
            for (title,point) in [("Start eye",&mut track.eye_start),("End eye",&mut track.eye_end),("Aim offset",&mut track.target_offset)] {
                ui.label(title);
                ui.horizontal_wrapped(|ui|{
                    for (axis,v) in ["X","Y","Z"].into_iter().zip(point) {
                        ui.add(egui::DragValue::new(v).speed(0.01).range(-100. ..=100.).prefix(format!("{axis} ")));
                    }
                });
            }
            ui.horizontal_wrapped(|ui|{
                ui.label("Lens");ui.add(egui::DragValue::new(&mut track.lens_start).range(-600. ..=600.).suffix("%"));
                ui.label("→");ui.add(egui::DragValue::new(&mut track.lens_end).range(-600. ..=600.).suffix("%"));
                ui.label("Every");ui.add(egui::DragValue::new(&mut track.step).range(1..=120).suffix(" frames"));
            });
            egui::ComboBox::from_id_salt("track-easing").selected_text(format!("{:?}",track.easing)).show_ui(ui,|ui|{
                for (v,name) in [(BorderShadowEasing::Linear,"Linear"),(BorderShadowEasing::EaseIn,"Ease in"),(BorderShadowEasing::EaseOut,"Ease out"),(BorderShadowEasing::EaseInOut,"Ease in/out")] {
                    ui.selectable_value(&mut track.easing,v,name);
                }
            });
            if ui.add_sized([ui.available_width(),34.],egui::Button::new("Bake camera shot keys")).clicked() {
                if let Err(e)=self.author_camera_track(&track){self.message=e;}
            }
            ui.data_mut(|d|d.insert_temp(id,track));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mcp_look_at_track_bakes_native_keys_reopens_and_renders() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::{json, Value};
        crate::server::with_temporary_library(|| {
            let call = |name: &str, args: Value| {
                let mut r = crate::server::test_mcp(name, args);
                assert_eq!(r["isError"], false, "{name}: {r}");
                r["structuredContent"].take()
            };
            let project = call(
                "project_create",
                json!({"title":"Native tracked shot","width":256,"height":192,"fps":24}),
            )["id"]
                .clone();
            let scene = call(
                "scene3d_create",
                json!({"project_id":project,"seed":"cube","start_frame":0,"end_frame":32}),
            );
            let layer = scene["layer_id"].clone();
            let args = json!({"project_id":project,"layer_id":layer,"revision":scene["revision"],"actions":[
                {"op":"transform","part":0,"position":[-0.2,0.,0.],"frame":0},
                {"op":"transform","part":0,"position":[0.2,0.1,0.],"frame":24},
                {"op":"camera_track","track":{"start_frame":0,"end_frame":24,"target_part":0,"relative_eye":true,"eye_start":[0.0,-0.1,1.2],"eye_end":[0.55,-0.2,1.0],"lens_start":0.,"lens_end":10.,"step":1,"easing":"ease-in-out"}}
            ]});
            let mut trial = args.clone();
            trial["validate_only"] = json!(true);
            assert_eq!(call("scene3d_edit", trial)["committed"], false);
            let before = call(
                "scene3d_get",
                json!({"project_id":project,"layer_id":layer,"frame":0}),
            );
            assert_eq!(before["camera"]["keys"].as_array().unwrap().len(), 0);
            let result = call("scene3d_edit", args);
            assert_eq!(result["committed"], true);
            let check = |p: &Value| {
                for frame in [0, 6, 12, 18, 24] {
                    let sample = call(
                        "scene3d_get",
                        json!({"project_id":p,"layer_id":layer,"part":0,"frame":frame}),
                    );
                    assert_eq!(sample["camera"]["keys"].as_array().unwrap().len(), 25);
                    let target: Point =
                        serde_json::from_value(sample["parts"][0]["world_pivot"].clone()).unwrap();
                    let eye: Point =
                        serde_json::from_value(sample["camera"]["eye"].clone()).unwrap();
                    let rot: Point =
                        serde_json::from_value(sample["camera"]["rotation"].clone()).unwrap();
                    let lens = sample["camera"]["lens"].as_f64().unwrap() as f32;
                    let view = super::super::super::flight::FlightView::new(
                        eye,
                        [rot[0], rot[1], lens],
                        [0.; 2],
                    );
                    let distance = (0..3)
                        .map(|i| (eye[i] - target[i]).powi(2))
                        .sum::<f32>()
                        .sqrt();
                    let aimed = view.point(0., 0., distance);
                    assert!(
                        (0..3).all(|i| (aimed[i] - target[i]).abs() < 1e-4),
                        "{frame}: {aimed:?} vs {target:?}"
                    );
                }
            };
            check(&project);
            let preview = |p: &Value, frame| {
                let r = crate::server::test_mcp(
                    "project_preview",
                    json!({"project_id":p,"frame":frame,"max_size":256}),
                );
                assert_eq!(r["isError"], false);
                r["content"][1]["data"].clone()
            };
            let first = preview(&project, 0);
            let last = preview(&project, 24);
            assert_ne!(first, last, "camera track must change actual rendered view");
            let bytes = crate::archive::zip(&crate::server::active_project().unwrap()).unwrap();
            let saved=call("project_archive_import",json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(bytes))}))["id"].clone();
            check(&saved);
            assert_eq!(preview(&saved, 24), last);
        });
    }

    #[test]
    fn aim_uses_native_flight_axes_and_wraps_short_path() {
        let eye = [0.001, 0.1, -2.];
        let target = [0.; 3];
        let [p, y] = look_at(eye, target, -179.).unwrap();
        assert!((y + 180.).abs() < 1.);
        let [p2, y2] = look_at([-0.001, 0.1, -2.], target, y).unwrap();
        assert!((y2 - y).abs() < 1.);
        for (e, pitch, yaw) in [(eye, p, y), ([-0.001, 0.1, -2.], p2, y2)] {
            let view = super::super::super::flight::FlightView::new(e, [pitch, yaw, 0.], [0.; 2]);
            let ray = view.point(0., 0., (e.iter().map(|v| v * v).sum::<f32>()).sqrt());
            assert!(ray.iter().all(|v| v.abs() < 1e-5), "{ray:?}");
        }
    }
}
