//! Rigid planar two-joint IK. This writes ordinary editable pose keys; no
//! hidden runtime constraints, weighted bones or geometry substitution.
use super::*;
use crate::animation::Curve;

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum JointAxis {
    X,
    Y,
    Z,
}

impl JointAxis {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IkTarget {
    pub upper: usize,
    pub lower: usize,
    pub end: usize,
    pub axis: JointAxis,
    pub target: Point,
    pub bend: i8,
    pub frame: i64,
    /// Optional end orientation relative to upper's parent around the axis.
    pub end_rotation: Option<f32>,
}

fn dot(a: Point, b: Point) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn inverse_point(m: motion::Matrix, p: Point) -> Result<Point, String> {
    let [a, b, c, origin] = m.0;
    let q = std::array::from_fn(|i| p[i] - origin[i]);
    let det = dot(a, cross(b, c));
    if !det.is_finite() || det.abs() < 1e-10 {
        return Err("Upper joint parent transform cannot be inverted".into());
    }
    Ok([
        dot(q, cross(b, c)) / det,
        dot(q, cross(c, a)) / det,
        dot(q, cross(a, b)) / det,
    ])
}
fn nearest_angle(angle: f32, previous: f32) -> f32 {
    let angle = (angle + 180.).rem_euclid(360.) - 180.;
    [-360., 0., 360.]
        .into_iter()
        .map(|v| angle + v)
        .filter(|v| (-360.0..=360.0).contains(v))
        .min_by(|a, b| (a - previous).abs().total_cmp(&(b - previous).abs()))
        .unwrap_or(angle)
}
impl Model {
    fn solve_planar_ik(&self, req: IkTarget) -> Result<[(usize, Point); 3], String> {
        let IkTarget {
            upper,
            lower,
            end,
            axis,
            target,
            bend,
            end_rotation,
            ..
        } = req;
        if !matches!(bend, -1 | 1) || !target.iter().all(|t| t.is_finite() && t.abs() <= 1.) {
            return Err("IK needs bend -1 or 1 and finite world target within ±1".into());
        }
        if self.shot.is_some() {
            return Err("IK requires an editable native mesh rig, not a baked shot".into());
        }
        let [a, b, c] = [upper, lower, end].map(|i| self.parts.get(i));
        let (Some(a), Some(b), Some(c)) = (a, b, c) else {
            return Err("Unknown IK part index".into());
        };
        if upper == lower
            || upper == end
            || lower == end
            || b.parent != Some(upper)
            || c.parent != Some(lower)
        {
            return Err("IK requires a direct upper → lower → end parent chain".into());
        }
        let normal = axis.index();
        let x = (normal + 1) % 3;
        let y = (normal + 2) % 3;
        if [a, b, c].into_iter().any(|p| {
            p.group
                || p.surface.is_some()
                || p.scale.iter().any(|v| (v - 1.).abs() > 1e-5)
                || !p
                    .angles
                    .iter()
                    .enumerate()
                    .all(|(i, v)| i == normal || v.abs() < 1e-5)
        }) || [b, c]
            .into_iter()
            .any(|p| p.offset.iter().any(|v| v.abs() > 1e-5))
        {
            return Err("IK currently requires unit-scale rigid meshes, rotations only around the chosen axis, and zero lower/end offsets".into());
        }
        if end_rotation.is_some_and(|r| !r.is_finite() || r.abs() > 360.) {
            return Err("Invalid end rotation".into());
        }
        let world = self.transforms(None);
        let target = if let Some(i) = a.parent {
            let parent = world.get(i).ok_or("Missing IK ancestor")?;
            inverse_point(*parent, target)?
        } else {
            target
        };
        let hip = a.center();
        // Parallel-to-axis offsets are retained by every planar rotation.
        let ax_a = b.pivot[normal] - a.pivot[normal];
        let ax_b = c.pivot[normal] - b.pivot[normal];
        if (target[normal] - hip[normal] - ax_a - ax_b).abs() > 1e-5 {
            return Err("IK target must lie in the end joint's rotation plane".into());
        }
        let u = [b.pivot[x] - a.pivot[x], b.pivot[y] - a.pivot[y]];
        let v = [c.pivot[x] - b.pivot[x], c.pivot[y] - b.pivot[y]];
        let l1 = u[0].hypot(u[1]);
        let l2 = v[0].hypot(v[1]);
        if l1 < 1e-6 || l2 < 1e-6 || !l1.is_finite() || !l2.is_finite() {
            return Err("IK requires separated authored upper, lower and end pivots".into());
        }
        let dx = target[x] - hip[x];
        let dy = target[y] - hip[y];
        let d = dx.hypot(dy);
        if !d.is_finite() || d < 1e-7 || d < (l1 - l2).abs() - 1e-6 || d > l1 + l2 + 1e-6 {
            return Err("IK target is outside the chain's reachable distance; reposition the root or choose a closer target".into());
        }
        let d = d.clamp((l1 - l2).abs().max(1e-7), l1 + l2);
        let alpha = dy.atan2(dx)
            + f32::from(bend)
                * ((l1 * l1 + d * d - l2 * l2) / (2. * l1 * d))
                    .clamp(-1., 1.)
                    .acos();
        let knee = [hip[x] + l1 * alpha.cos(), hip[y] + l1 * alpha.sin()];
        let beta = (target[y] - knee[1]).atan2(target[x] - knee[0]);
        let ra = (alpha - u[1].atan2(u[0])).to_degrees();
        let rb = (beta - v[1].atan2(v[0])).to_degrees() - ra;
        let mut arot = a.angles;
        let mut brot = b.angles;
        let mut crot = c.angles;
        arot[normal] = nearest_angle(ra, arot[normal]);
        brot[normal] = nearest_angle(rb, brot[normal]);
        if let Some(r) = end_rotation {
            crot[normal] = nearest_angle(r - arot[normal] - brot[normal], crot[normal]);
        }
        Ok([(upper, arot), (lower, brot), (end, crot)])
    }
}

impl Studio {
    pub(super) fn planar_ik(&mut self, req: IkTarget, curve: Option<Curve>) -> Result<(), String> {
        if !(self.seq.first..=self.seq.last).contains(&req.frame) {
            return Err("IK frame outside current scene".into());
        }
        self.seek(req.frame);
        let rotations = self.model.solve_planar_ik(req)?;
        // Check all tracks and the actual solved distance before touching keys.
        for (i, _) in rotations {
            let p = &self.model.parts[i];
            if p.keys.len() >= 4096 && !p.keys.iter().any(|k| self.seq.at(k.time) == req.frame) {
                return Err("IK track is full".into());
            }
        }
        let old = rotations.map(|(i, _)| self.model.parts[i].angles);
        for (i, r) in rotations {
            self.model.parts[i].angles = r
        }
        let actual = self.model.transforms(None)[req.end].point(self.model.parts[req.end].pivot);
        let err = (0..3)
            .map(|j| (actual[j] - req.target[j]).powi(2))
            .sum::<f32>()
            .sqrt();
        if !err.is_finite() || err > 2e-5 {
            for ((i, _), r) in rotations.into_iter().zip(old) {
                self.model.parts[i].angles = r
            }
            return Err(
                "IK solution did not reach the end joint; no pose keys were written".into(),
            );
        }
        for (i, _) in rotations {
            self.kit.level = self.model.parts[i].owner;
            self.select(i);
            self.record(self.key_index().is_err());
            if let Some(curve) = curve {
                let k = self.key_index().map_err(|_| "Failed to write IK key")?;
                self.keys_mut()[k].curve = curve;
            }
        }
        self.kit.level = self.model.parts[req.upper].owner;
        self.select(req.upper);
        Ok(())
    }
}

#[derive(Clone)]
struct IkPanel {
    upper: usize,
    lower: Option<usize>,
    end: Option<usize>,
    axis: usize,
    bend: i8,
    target: Point,
    lock_end: bool,
    end_rotation: f32,
    status: String,
}
impl Default for IkPanel {
    fn default() -> Self {
        Self {
            upper: usize::MAX,
            lower: None,
            end: None,
            axis: 2,
            bend: 1,
            target: [0.; 3],
            lock_end: true,
            end_rotation: 0.,
            status: String::new(),
        }
    }
}
impl Studio {
    // The human Studio and MCP use exactly the same validation, solver and
    // native key records. No independent animation format or magic state.
    pub(super) fn ik_controls(&mut self, ui: &mut egui::Ui) {
        let upper = self.active;
        let lowers: Vec<usize> = self
            .model
            .parts
            .iter()
            .enumerate()
            .filter_map(|(j, p)| {
                (p.parent == Some(upper) && self.model.parts.iter().any(|q| q.parent == Some(j)))
                    .then_some(j)
            })
            .collect();
        if lowers.is_empty() {
            return;
        }
        ui.collapsing("Two-joint IK", |ui|{
            let id=egui::Id::new("native-rigid-ik-panel");
            let mut state=ui.ctx().data_mut(|d|d.get_temp_mut_or_default::<IkPanel>(id).clone());
            let old=(state.upper,state.lower,state.end);
            state.upper=upper;
            if !state.lower.is_some_and(|i|lowers.contains(&i)){state.lower=Some(lowers[0])}
            egui::ComboBox::from_id_salt("ik-lower").selected_text(&self.model.parts[state.lower.unwrap()].name).show_ui(ui,|ui|{
                for &i in &lowers {ui.selectable_value(&mut state.lower,Some(i),&self.model.parts[i].name);}
            });
            let lower=state.lower.unwrap();
            let ends:Vec<usize>=self.model.parts.iter().enumerate().filter_map(|(i,p)|(p.parent==Some(lower)).then_some(i)).collect();
            if !state.end.is_some_and(|i|ends.contains(&i)){state.end=Some(ends[0])}
            egui::ComboBox::from_id_salt("ik-end").selected_text(&self.model.parts[state.end.unwrap()].name).show_ui(ui,|ui|{
                for &i in &ends {ui.selectable_value(&mut state.end,Some(i),&self.model.parts[i].name);}
            });
            let end=state.end.unwrap();
            let current=||self.model.transforms(None)[end].point(self.model.parts[end].pivot);
            if old!=(state.upper,state.lower,state.end) {state.target=current();state.status.clear()}
            ui.horizontal(|ui|{
                ui.label("Rotation axis");
                for (i,label) in ["X","Y","Z"].into_iter().enumerate(){ui.selectable_value(&mut state.axis,i,label);}
            });
            ui.horizontal(|ui|{
                ui.label("Bend");
                ui.selectable_value(&mut state.bend,1,"Positive");
                ui.selectable_value(&mut state.bend,-1,"Negative");
            });
            ui.label("World target XYZ");
            Self::axis_fields(ui,&mut state.target,-1.0..=1.,0.001);
            if ui.button("Use current end position").clicked(){state.target=current()}
            ui.checkbox(&mut state.lock_end,"Set end orientation");
            if state.lock_end {
                ui.add(egui::DragValue::new(&mut state.end_rotation).range(-360.0..=360.).speed(1.).suffix("°"));
            }
            if ui.button("Solve & key this frame").clicked(){
                let request=IkTarget{upper,lower,end,axis:[JointAxis::X,JointAxis::Y,JointAxis::Z][state.axis],target:state.target,bend:state.bend,frame:self.seq.frame,end_rotation:state.lock_end.then_some(state.end_rotation)};
                state.status=match self.planar_ik(request,None){Ok(())=>"Solved; editable joint keys saved in draft.".into(),Err(e)=>e};
                self.kit.rig=true;
            }
            ui.small("For rigid joints only. Move the target inside the rotation plane and reachable distance.");
            if !state.status.is_empty(){ui.label(&state.status);}
            ui.ctx().data_mut(|d|d.insert_temp(id,state));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        let mut m = Model::default();
        let p = [
            [-0.3, 0., 0.],
            [-0.2, 0., 0.],
            [0., 0., 0.],
            [0.2, 0., 0.],
            [0.3, 0., 0.],
        ];
        for i in 0..4 {
            m.parts
                .push(Part::new(i, ["Root", "Upper", "Lower", "End"][i]));
            m.parts[i].pivot = p[i];
            m.parts[i].parent = i.checked_sub(1);
            m.faces
                .push(([p[i], p[i + 1], [p[i][0], -0.04, 0.]], [80, 150, 210]));
        }
        m.parts[0].offset = [0.08, 0.05, 0.];
        m.parts[0].angles[2] = 18.;
        m.parts[0].scale = [0.9, 1.1, 1.];
        m
    }
    #[test]
    fn planar_ik_reaches_actual_mesh_end_with_transformed_ancestor_and_keys() {
        let mut m = model();
        // Derive a reachable world target from a known bent pose.
        m.parts[1].angles[2] = 30.;
        m.parts[2].angles[2] = -70.;
        let target = m.transforms(None)[3].point(m.parts[3].pivot);
        m.parts[1].angles = [0.; 3];
        m.parts[2].angles = [0.; 3];
        let mut st = Studio::new("IK regression".into(), m);
        let req = IkTarget {
            upper: 1,
            lower: 2,
            end: 3,
            axis: JointAxis::Z,
            target,
            bend: 1,
            frame: 12,
            end_rotation: Some(0.),
        };
        st.planar_ik(req, None).unwrap();
        let world = st.model.transforms(Some(st.seq.time()));
        let close = |a: Point, b: Point| {
            assert!(
                a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5),
                "{a:?} != {b:?}"
            )
        };
        close(world[3].point(st.model.parts[3].pivot), target);
        // Assert real triangle vertices, not only solver pivots.
        close(
            world[1].point(st.model.faces[1].0[1]),
            world[2].point(st.model.faces[2].0[0]),
        );
        close(
            world[2].point(st.model.faces[2].0[1]),
            world[3].point(st.model.faces[3].0[0]),
        );
        assert!(st.model.parts[1..].iter().all(|p| p.keys.len() == 1));
        assert!(
            st.model.parts[1..]
                .iter()
                .map(|p| p.angles[2])
                .sum::<f32>()
                .abs()
                < 1e-4
        );
        let before = st.model.parts.clone();
        assert!(st
            .planar_ik(
                IkTarget {
                    target: [1., 1., 0.],
                    ..req
                },
                None
            )
            .is_err());
        assert_eq!(before, st.model.parts);
        assert!(st
            .planar_ik(
                IkTarget {
                    target: [target[0], target[1], 0.2],
                    ..req
                },
                None
            )
            .is_err());
        assert_eq!(before, st.model.parts);
    }
}
