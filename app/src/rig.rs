//! Non-destructive controller transforms in project pixels. Group containment
//! and timeline order are independent of the parent relationship.
use crate::motion_effects as fx;
use crate::state::{collect_layers, EditorState, Layer, LayerKind};
use crate::{theme, widgets};
use eframe::egui::{self, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Matrix(pub [f32; 6], pub f32);
impl Matrix {
    const ID: Self = Self([1., 0., 0., 1., 0., 0.], 0.);
    fn translation(x: f32, y: f32) -> Self {
        Self([1., 0., 0., 1., x, y], 0.)
    }
    fn compose(self, rhs: Self) -> Self {
        let [a, b, c, d, x, y] = self.0;
        let [e, f, g, h, u, v] = rhs.0;
        Self(
            [
                a * e + c * f,
                b * e + d * f,
                a * g + c * h,
                b * g + d * h,
                a * u + c * v + x,
                b * u + d * v + y,
            ],
            self.1 + rhs.1,
        )
    }
    fn point(self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d, u, v] = self.0;
        [a * x + c * y + u, b * x + d * y + v]
    }
    pub fn inverse(self) -> Option<Self> {
        let [a, b, c, d, x, y] = self.0;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-7 {
            return None;
        }
        Some(Self(
            [
                d / det,
                -b / det,
                -c / det,
                a / det,
                (c * y - d * x) / det,
                (b * x - a * y) / det,
            ],
            -self.1,
        ))
    }
    pub fn on_stage(self, stage: Rect, width: f32, p: Pos2) -> Pos2 {
        let s = stage.width() / width;
        let v = (p - stage.min) / s;
        let [x, y] = self.point(v.x, v.y);
        stage.min + Vec2::new(x, y) * s
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Binding {
    pub parent_id: Option<String>,
    inverse_bind: Matrix,
    // For Before, cancel only this controller's motion since binding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent_local_at_bind: Option<Matrix>,
    offset: Matrix,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    child_at_bind: Option<[f32; 2]>,
    locked: bool,
}

/// Named rigid cutout joint, stored alongside the native layer and binding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct JointLabel {
    pub(crate) joint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rig_name: Option<String>,
    // A detached/deleted joint cannot make a supposedly complete rig silently partial.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) expected_joints: Vec<String>,
}

/// The local anchor and its fixed compensation are in project pixels.
/// Moving the anchor preserves the pose at the current frame, including shear.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Pivot {
    anchor: [f32; 2],
    correction: [f32; 2],
}

fn linear(l: &Layer) -> Matrix {
    let [sx, sy] = l.scale;
    let (s, c) = l.rotation.to_radians().sin_cos();
    let kx = l.skew_x.clamp(-75., 75.).to_radians().tan();
    let ky = l.skew_y.clamp(-75., 75.).to_radians().tan();
    Matrix(
        [
            (c + kx * s) * sx,
            (s + ky * c) * sx,
            (kx * c - s) * sy,
            (c - ky * s) * sy,
            0.,
            0.,
        ],
        l.z,
    )
}

fn pivot_offset(l: &Layer) -> Matrix {
    let Some(p) = l.pivot else { return Matrix::ID };
    let [dx, dy] = linear(l).point(p.anchor[0], p.anchor[1]);
    Matrix::translation(p.correction[0] - dx, p.correction[1] - dy)
}

fn local(l: &Layer, size: [f32; 2]) -> Matrix {
    Matrix::translation(l.position[0] * size[0], l.position[1] * size[1])
        .compose(pivot_offset(l))
        .compose(linear(l))
}

impl Layer {
    pub(crate) fn anchor_offset(&self, scale: f32) -> Vec2 {
        let Some(p) = self.pivot else {
            return Vec2::ZERO;
        };
        let [x, y] = linear(self).point(p.anchor[0], p.anchor[1]);
        Vec2::new(x, y) * scale
    }
    pub(crate) fn set_anchor_offset(&mut self, delta: Vec2) {
        let Some(inverse) = linear(self).inverse() else {
            return;
        };
        let offset = pivot_offset(self);
        self.pivot = Some(Pivot {
            anchor: inverse.point(delta.x, delta.y),
            correction: offset.point(delta.x, delta.y),
        });
    }
}

// Apply the same motion as the artwork renderer to the parent at bind
// time and during playback, without cloning images or animated layers.
fn controller(l: &Layer, size: [f32; 2], state: &EditorState) -> Matrix {
    let base = assist(l, size, state);
    if l.effects.is_empty() {
        return base.compose(local(l, size));
    }
    let mut delta = fx::PoseDelta::default();
    let fps = state.fps();
    let time = (fx::visual_time(l, state.playhead_sec, fps) - l.start_sec).max(0.);
    for e in &l.effects {
        if e.enabled && e.strength > 0. && fx::controller_motion(fx::key(e)) {
            delta.add(e, time, fps, size.into());
        }
    }
    let [dx, dy] = l.pivot.map_or([0., 0.], |p| p.correction);
    let x = l.position[0] * size[0] + dx;
    let y = l.position[1] * size[1] + dy;
    let (s, c) = delta.rotation.to_radians().sin_cos();
    let [sx, sy] = delta.scale;
    base.compose(Matrix(
        [
            c * sx,
            s * sx,
            -s * sy,
            c * sy,
            x + delta.position[0] * size[0],
            y + delta.position[1] * size[1],
        ],
        delta.z,
    ))
    .compose(Matrix::translation(-x, -y))
    .compose(local(l, size))
}

fn sample_frame(state: &EditorState, layer: &Layer) -> f32 {
    let fps = state.fps();
    ((fx::visual_time(layer, state.playhead_sec, fps) - layer.start_sec) * fps).max(0.)
}

// Stretch in the layer's local axes about the compensated joint. Both
// artwork and children see this correction, without modifying source keys.
fn assist(l: &Layer, size: [f32; 2], state: &EditorState) -> Matrix {
    let Some(e) = fx::active(l, "scaleassist") else {
        return Matrix::ID;
    };
    let [x, y] = fx::stretch(e, sample_frame(state, l));
    if x == 1. && y == 1. {
        return Matrix::ID;
    }
    let [dx, dy] = l.pivot.map_or([0., 0.], |p| p.correction);
    let axes = Matrix::translation(l.position[0] * size[0] + dx, l.position[1] * size[1] + dy)
        .compose(linear(l));
    let Some(inv) = axes.inverse() else {
        return Matrix::ID;
    };
    axes.compose(Matrix([x, 0., 0., y, 0., 0.], 0.))
        .compose(inv)
}

// Measure signed travel at the compensated joint, after inheritance filtering
// and before camera projection. Using the bind pose makes seeking reversible.
fn wheel_roll(
    child: &Layer,
    binding: &Binding,
    world: Matrix,
    size: [f32; 2],
    state: &EditorState,
) -> Matrix {
    let Some(e) = fx::active(child, "parenthelper") else {
        return world;
    };
    let frame = sample_frame(state, child);
    let axis = match fx::value(e, "autoRotate", frame, 0.) as i32 {
        1 => 0,
        2 => 1,
        _ => return world,
    };
    // Older projects saved only the parent's bind transform.
    let start = binding
        .child_at_bind
        .unwrap_or_else(|| child.pose_at(child.start_sec).position);
    let [dx, dy] = child.pivot.map_or([0., 0.], |p| p.correction);
    let origin = binding
        .offset
        .point(start[0] * size[0] + dx, start[1] * size[1] + dy);
    let center = world.point(
        child.position[0] * size[0] + dx,
        child.position[1] * size[1] + dy,
    );
    let travel = center[axis] - origin[axis];
    if travel == 0. {
        return world;
    }
    // The contact radius is half the scaled dimension normal to travel.
    let normal = 1 - axis;
    let axes = world
        .compose(assist(child, size, state))
        .compose(linear(child))
        .0;
    let diameter = size[normal] * axes[normal * 2].hypot(axes[normal * 2 + 1]);
    let adjustment = fx::value(e, "radiusAdjust", frame, 0.).clamp(-1000., 1000.);
    let radius = (diameter * 0.5 + adjustment).max(1.);
    let angle = travel / radius * e.strength.clamp(0., 1.);
    if !angle.is_finite() {
        return world;
    }
    let (sin, cos) = angle.sin_cos();
    let [x, y] = center;
    Matrix::translation(x, y)
        .compose(Matrix([cos, sin, -sin, cos, 0., 0.], 0.))
        .compose(Matrix::translation(-x, -y))
        .compose(world)
}

// Resolve chains iteratively. Invalid or cyclic links in imported metadata
// cannot recurse indefinitely. An unlinked layer keeps its original pose.
fn inherited(
    layer: &Layer,
    all: &HashMap<&str, &Layer>,
    size: [f32; 2],
    state: &EditorState,
) -> Option<Matrix> {
    inherited_except(layer, all, size, state, None)
}

fn inherited_except(
    layer: &Layer,
    all: &HashMap<&str, &Layer>,
    size: [f32; 2],
    state: &EditorState,
    bypass: Option<&str>,
) -> Option<Matrix> {
    let mut chain = Vec::new();
    let mut current = layer;
    while let Some(binding) = &current.binding {
        if chain.len() >= all.len() {
            return None;
        }
        chain.push((current, binding));
        let Some(id) = binding.parent_id.as_deref() else {
            break;
        };
        current = *all.get(id)?;
    }
    let mut world = Matrix::ID;
    for (child, binding) in chain.into_iter().rev() {
        let Some(id) = binding.parent_id.as_deref() else {
            world = binding.offset;
            continue;
        };
        let parent = all[id];
        // For a before/after comparison, hold just this parent at the pose
        // where the child was attached. Keep ancestors and the child's offset.
        let local = if bypass == Some(id) {
            let Some(bind) = binding.parent_local_at_bind else {
                world = world.compose(binding.offset);
                continue;
            };
            bind
        } else {
            controller(parent, size, state)
        };
        let delta = world.compose(local).compose(binding.inverse_bind);
        world = delta.compose(binding.offset);
        let [position, rotation, scale] =
            fx::inheritance(child, sample_frame(state, child), binding.locked);
        if [position, rotation, scale] != [1., 1., 1.] {
            // Keep the attachment point moving while removing inherited rotation.
            let [dx, dy] = child.pivot.map_or([0., 0.], |p| p.correction);
            let x = child.position[0] * size[0] + dx;
            let y = child.position[1] * size[1] + dy;
            let [u, v] = world.point(x, y);
            let [a, b, c, d, _, _] = delta.0;
            let [base_x, base_y] = binding.offset.point(x, y);
            let (sin, cos) = (rotation * b.atan2(a)).sin_cos();
            let sx = 1. + (a.hypot(b) - 1.) * scale;
            let sy = 1. + (c.hypot(d) - 1.) * scale;
            let axes = if scale == 1. && rotation == 1. {
                [a, b, c, d, 0., 0.]
            } else {
                [cos * sx, sin * sx, -sin * sy, cos * sy, 0., 0.]
            };
            let filtered = Matrix(axes, delta.1 * position).compose(binding.offset);
            let [old_x, old_y] = filtered.point(x, y);
            world = Matrix::translation(
                base_x + (u - base_x) * position - old_x,
                base_y + (v - base_y) * position - old_y,
            )
            .compose(filtered);
        }
        world = wheel_roll(child, binding, world, size, state);
    }
    Some(world)
}

/// Sample a point on an already-evaluated rigid cutout, before projection.
pub(crate) fn canvas_contact(
    state: &EditorState,
    id: &str,
    offset_px: [f32; 2],
) -> Result<[f32; 2], String> {
    let all = layers_by_id(&state.layers);
    let layer = all.get(id).copied().ok_or("Missing contact layer")?;
    let size = [state.project.width as f32, state.project.height as f32];
    let matrix = inherited(layer, &all, size, state)
        .ok_or("Invalid contact hierarchy")?
        .compose(local(layer, size));
    let anchor = layer.pivot.map_or([0.; 2], |p| p.anchor);
    let p = matrix.point(anchor[0] + offset_px[0], anchor[1] + offset_px[1]);
    if p.iter().all(|x| x.is_finite()) {
        Ok(p)
    } else {
        Err("Nonfinite contact point".into())
    }
}

fn layers_by_id(layers: &[Layer]) -> HashMap<&str, &Layer> {
    let mut flat = Vec::new();
    collect_layers(layers, &mut flat);
    flat.into_iter().map(|l| (l.id.as_str(), l)).collect()
}

#[derive(Clone, Copy, Default)]
struct Lens {
    distance: f32,
    focus: Option<(f32, f32, f32)>,
    fog: Option<crate::state::FogSettings>,
}

#[derive(Default)]
pub(crate) struct DepthEffect {
    pub blur: f32,
    pub fog: Option<([u8; 3], f32)>,
}

/// Use the editor's reference lens at 60 degrees and distance 935. The guide
/// and the active preview are inverse views, independent of workspace zoom.
pub(crate) fn lens_scale(state: &EditorState, camera: &Layer) -> f32 {
    let half_angle = state.fov.clamp(1., 179.).to_radians() * 0.5;
    let distance = (state.camera_distance - camera.z).max(1.);
    (935. / distance * (30_f32.to_radians().tan() / half_angle.tan())).clamp(0.125, 20.)
}

fn active_camera(layers: &[Layer], time: f32) -> Option<&Layer> {
    // Layers are stored front to back. A hidden or trimmed group hides its cameras too.
    layers.iter().find_map(|l| {
        if !l.visible || time < l.start_sec || time >= l.end_sec {
            None
        } else if l.kind == LayerKind::Camera {
            Some(l)
        } else {
            active_camera(&l.children, time)
        }
    })
}

#[derive(Default)]
pub(crate) struct Frame {
    pub width: f32,
    pub fps: f32,
    camera_active: bool,
    transforms: HashMap<String, Matrix>,
    lens: Lens,
    depths: HashMap<String, f32>,
    // None is a full composition. An empty solo set must draw nothing.
    solo: Option<HashSet<String>>,
}
impl Frame {
    pub(crate) fn camera_active(&self) -> bool { self.camera_active }

    pub(crate) fn includes(&self, layer: &Layer) -> bool {
        self.solo.as_ref().is_none_or(|ids| ids.contains(&layer.id))
    }

    fn isolate(&mut self, state: &EditorState) {
        let mut ids = HashSet::new();
        if let Some(controller) = state.preview_controller() {
            // Keep enclosing group opacity and masks, without drawing siblings.
            ids.extend(state.group_path.iter().cloned());
            ids.extend(
                state
                    .active_layers()
                    .iter()
                    .filter(|l| state.follows_null(l, &controller.id))
                    .map(|l| l.id.clone()),
            );
        }
        self.solo = Some(ids);
    }

    pub fn preview(state: &EditorState) -> Self {
        Self::editor_view(state, None)
    }

    pub fn new(state: &EditorState) -> Self {
        Self::evaluate(state, None, true)
    }

    pub(crate) fn before_null(state: &EditorState, controller: &str) -> Self {
        Self::editor_view(state, Some(controller))
    }

    fn editor_view(state: &EditorState, bypass: Option<&str>) -> Self {
        let mut frame = Self::evaluate(state, bypass, state.null_preview || state.camera_view);
        if state.null_preview && state.null_solo {
            frame.isolate(state);
        }
        frame
    }

    fn evaluate(state: &EditorState, bypass: Option<&str>, through_camera: bool) -> Self {
        let size = [state.project.width as f32, state.project.height as f32];
        let mut result = Self {
            width: size[0],
            fps: state.fps(),
            camera_active: false,
            transforms: HashMap::new(),
            depths: HashMap::new(),
            solo: None,
            lens: Lens {
                distance: state.camera_distance,
                focus: (state.focus_blur
                    && active_camera(&state.layers, state.playhead_sec).is_some())
                .then_some((
                    state.focus_distance,
                    state.depth_of_field,
                    state.blur_strength,
                )),
                fog: state.fog.then_some(state.fog_settings),
            },
        };
        fn depth_motion(l: &Layer) -> bool {
            l.effects.iter().any(|e| {
                e.enabled
                    && e.strength > 0.
                    && matches!(fx::key(e), "oscillate" | "autoshake" | "randomjitter")
            })
        }
        fn needs(l: &Layer) -> bool {
            l.binding.is_some()
                || l.pivot.is_some()
                || l.z != 0.
                || depth_motion(l)
                || fx::active(l, "scaleassist").is_some()
                || l.children.iter().any(needs)
        }
        let camera = active_camera(&state.layers, state.playhead_sec).filter(|_| through_camera);
        result.camera_active = camera.is_some();
        if camera.is_none() && !state.layers.iter().any(needs) {
            return result;
        }
        let all = layers_by_id(&state.layers);
        // Transform into the moving camera's coordinates before projecting
        // individual depths. Panning after projection loses parallax.
        let distance = state.camera_distance.max(1.);
        let [cx, cy] = size.map(|v| v * 0.5);
        let (view, focal) = camera.map_or((Matrix::ID, distance), |camera| {
            let parent = inherited_except(camera, &all, size, state, bypass).unwrap_or(Matrix::ID);
            let (sin, cos) = camera.rotation.to_radians().sin_cos();
            let pose = parent.compose(Matrix(
                [
                    cos,
                    sin,
                    -sin,
                    cos,
                    camera.position[0] * size[0],
                    camera.position[1] * size[1],
                ],
                camera.z,
            ));
            let view = Matrix::translation(cx, cy).compose(pose.inverse().unwrap_or(Matrix::ID));
            let f = 935. * 30_f32.to_radians().tan()
                / (state.fov.clamp(1., 179.).to_radians() * 0.5).tan();
            (view, f)
        });
        for l in all.values().filter(|l| {
            !l.is_group
                && (camera.is_some()
                    || l.binding.is_some()
                    || l.pivot.is_some()
                    || l.z != 0.
                    || depth_motion(l)
                    || fx::active(l, "scaleassist").is_some())
        }) {
            let inherited = inherited_except(l, &all, size, state, bypass).unwrap_or(Matrix::ID);
            // Positive layer Z recedes. Camera Z moves the lens forward.
            let mut extra = fx::PoseDelta::default();
            if depth_motion(l) {
                let at = fx::visual_time(l, state.playhead_sec, result.fps);
                for e in l.effects.iter().filter(|e| {
                    e.enabled
                        && e.strength > 0.
                        && matches!(fx::key(e), "oscillate" | "autoshake" | "randomjitter")
                }) {
                    extra.add(
                        e,
                        (at - l.start_sec).max(0.),
                        result.fps,
                        egui::Vec2::from(size),
                    );
                }
            }
            let depth = distance + l.z + inherited.1 + extra.z + view.1;
            result.depths.insert(l.id.clone(), depth);
            // The Null is a control point, never a visible surface. Keep its
            // handle usable even as its children cross the camera plane.
            let factor = if matches!(l.kind, LayerKind::Null | LayerKind::Camera) {
                1.
            } else {
                (focal / depth.max(1.)).min(20.)
            };
            let projection = Matrix(
                [
                    factor,
                    0.,
                    0.,
                    factor,
                    (1. - factor) * size[0] * 0.5,
                    (1. - factor) * size[1] * 0.5,
                ],
                0.,
            );
            let matrix = projection
                .compose(view)
                .compose(inherited)
                .compose(assist(l, size, state))
                .compose(pivot_offset(l));
            if matrix.0.iter().all(|x| x.is_finite()) {
                result.transforms.insert(l.id.clone(), matrix);
            }
        }
        result
    }
    pub(crate) fn behind_camera(&self, layer: &Layer) -> bool {
        !matches!(layer.kind, LayerKind::Camera | LayerKind::Null)
            && self.depths.get(&layer.id).is_some_and(|depth| *depth <= 0.)
    }
    /// Project units measure distance along the view axis. The focus band
    /// straddles the focal plane. Blur grows with relative defocus outside it.
    pub fn depth_effect(&self, layer: &Layer) -> DepthEffect {
        if layer.kind == LayerKind::Camera {
            return DepthEffect::default();
        }
        let z = self
            .depths
            .get(&layer.id)
            .copied()
            .unwrap_or(self.lens.distance)
            .max(1.);
        let blur = self.lens.focus.map_or(0., |(focus, band, strength)| {
            let outside = ((z - focus).abs() - band * 0.5).max(0.);
            (outside / z * strength).clamp(0., 1.)
        });
        let fog = self.lens.fog.and_then(|f| {
            let a = ((z - f.near) / (f.far - f.near).max(1.)).clamp(0., 1.);
            (a > 0.).then_some((f.color, a))
        });
        DepthEffect { blur, fog }
    }
    #[cfg(test)]
    pub fn get(&self, id: &str) -> Matrix {
        self.transforms.get(id).copied().unwrap_or(Matrix::ID)
    }
    pub fn active(&self, id: &str) -> bool {
        self.transforms.contains_key(id)
    }
    pub fn map(&self, layer: &Layer, stage: Rect, p: Pos2) -> Pos2 {
        if let Some(m) = self.transforms.get(&layer.id) {
            m.on_stage(stage, self.width, p)
        } else {
            p
        }
    }
    pub fn unmap(&self, id: &str, stage: Rect, p: Pos2) -> Pos2 {
        if let Some(m) = self.transforms.get(id).and_then(|m| m.inverse()) {
            m.on_stage(stage, self.width, p)
        } else {
            p
        }
    }
}

fn can_link(layer: &Layer) -> bool {
    !layer.is_group && !crate::audio::is_audio(layer)
}
fn valid_parent(parent: &Layer, selected: &[String], layers: &[Layer]) -> bool {
    let mut cursor = parent;
    for _ in 0..layers.len() {
        if selected.contains(&cursor.id) || !can_link(cursor) {
            return false;
        }
        let Some(id) = cursor.binding.as_ref().and_then(|b| b.parent_id.as_deref()) else {
            return true;
        };
        let Some(next) = layers.iter().find(|l| l.id == id) else {
            return false;
        };
        cursor = next;
    }
    false
}

impl EditorState {
    pub(crate) fn bind_selected(&mut self, parent: Option<&str>, locked: bool) -> bool {
        self.apply_binding(&self.selected_ids.clone(), parent, locked, true)
    }

    pub(crate) fn bind_selected_without_history(&mut self, parent: Option<&str>) -> bool {
        self.apply_binding(&self.selected_ids.clone(), parent, false, false)
    }

    pub(crate) fn new_null_parent(&mut self) -> bool {
        if self.selected_ids.is_empty()
            || self
                .active_layers()
                .iter()
                .any(|l| self.selected_ids.contains(&l.id) && !can_link(l))
        {
            return false;
        }
        let before = self.snapshot();
        let number = self
            .active_layers()
            .iter()
            .filter(|l| l.kind == LayerKind::Null)
            .count()
            + 1;
        let null = Layer::new(
            format!("Null {number}"),
            LayerKind::Null,
            "Null",
            LayerKind::Null.timeline_color(),
            0.,
            self.duration_sec,
        );
        let id = null.id.clone();
        self.active_layers_mut().insert(0, null);
        if !self.apply_binding(&self.selected_ids.clone(), Some(&id), false, false) {
            self.active_layers_mut().remove(0);
            return false;
        }
        self.record_snapshot(before);
        self.multi_select_mode = false;
        self.select_layer(Some(id));
        self.tab = crate::state::InspectorTab::Transform;
        self.transform_subtab = crate::state::TransformSubTab::Position;
        true
    }

    fn apply_binding(
        &mut self,
        children: &[String],
        parent: Option<&str>,
        locked: bool,
        history: bool,
    ) -> bool {
        let size = [self.project.width as f32, self.project.height as f32];
        let all = layers_by_id(&self.layers);
        let (inverse_bind, parent_local_at_bind) = if let Some(id) = parent {
            let Some(l) = self.active_layers().iter().find(|l| l.id == id) else {
                return false;
            };
            if !valid_parent(l, children, self.active_layers()) {
                return false;
            }
            let pose = controller(l, size, self);
            let Some(inverse) =
                inherited(l, &all, size, self).and_then(|m| m.compose(pose).inverse())
            else {
                return false;
            };
            (inverse, Some(pose))
        } else {
            (Matrix::ID, None)
        };
        let mut changes = Vec::new();
        for (i, l) in self.active_layers().iter().enumerate() {
            if !children.contains(&l.id) {
                continue;
            }
            if !can_link(l) {
                return false;
            }
            if parent.is_none()
                && l.binding
                    .as_ref()
                    .and_then(|b| b.parent_id.as_ref())
                    .is_none()
            {
                continue;
            }
            let offset = inherited(l, &all, size, self).unwrap_or(Matrix::ID);
            let binding = (parent.is_some() || offset != Matrix::ID).then(|| Binding {
                parent_id: parent.map(str::to_owned),
                inverse_bind,
                parent_local_at_bind,
                offset,
                child_at_bind: parent.map(|_| l.position),
                locked,
            });
            changes.push((i, binding));
        }
        if changes.is_empty() {
            return false;
        }
        if history {
            self.record_history();
        }
        for (i, binding) in changes {
            self.active_layers_mut()[i].binding = binding;
        }
        self.dirty = true;
        true
    }

    pub(crate) fn detach_deleted(&mut self, ids: &HashSet<String>) {
        let size = [self.project.width as f32, self.project.height as f32];
        let all = layers_by_id(&self.layers);
        let offsets: HashMap<_, _> = all
            .values()
            .filter(|l| {
                l.binding
                    .as_ref()
                    .and_then(|b| b.parent_id.as_ref())
                    .is_some_and(|id| ids.contains(id))
            })
            .map(|l| {
                (
                    l.id.clone(),
                    inherited(l, &all, size, self).unwrap_or(Matrix::ID),
                )
            })
            .collect();
        fn detach(layers: &mut [Layer], offsets: &HashMap<String, Matrix>) {
            for l in layers {
                if let Some(&offset) = offsets.get(&l.id) {
                    l.binding = (offset != Matrix::ID).then_some(Binding {
                        parent_id: None,
                        offset,
                        inverse_bind: Matrix::ID,
                        parent_local_at_bind: None,
                        child_at_bind: None,
                        locked: false,
                    });
                }
                detach(&mut l.children, offsets);
            }
        }
        if !offsets.is_empty() {
            detach(&mut self.layers, &offsets);
        }
    }
}

pub(crate) fn group_controllers(layers: &[Layer]) -> HashSet<String> {
    let mut flat = Vec::new();
    collect_layers(layers, &mut flat);
    let parents: HashSet<_> = flat
        .iter()
        .filter_map(|l| l.binding.as_ref()?.parent_id.as_deref())
        .collect();
    flat.iter()
        .filter(|l| parents.contains(l.id.as_str()))
        .map(|l| l.id.clone())
        .collect()
}

impl Layer {
    pub(crate) fn inherits_from(&self, controllers: &HashSet<String>) -> bool {
        self.binding
            .as_ref()
            .and_then(|b| b.parent_id.as_ref())
            .is_some_and(|id| controllers.contains(id))
    }
}

pub fn remap(layers: &mut [Layer], mapping: &[(String, String)]) {
    for layer in layers {
        if let Some(id) = layer.binding.as_mut().and_then(|b| b.parent_id.as_mut()) {
            if let Some((_, new)) = mapping.iter().find(|(old, _)| old == id) {
                id.clone_from(new);
            }
        }
        remap(&mut layer.children, mapping);
    }
}

pub(crate) fn parent_button(ui: &mut egui::Ui, state: &mut EditorState, width: f32) {
    if state.selected_ids.is_empty()
        || state
            .active_layers()
            .iter()
            .any(|l| state.selected_ids.contains(&l.id) && !can_link(l))
    {
        return;
    }
    let current = state
        .selected()
        .and_then(|l| l.binding.as_ref())
        .and_then(|b| b.parent_id.clone());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.), egui::Sense::click());
    let color = if state.is_multi() {
        theme::palette().ink
    } else if current.is_some() || response.hovered() {
        theme::palette().accent
    } else {
        theme::palette().text_muted
    };
    widgets::paint_icon(
        ui.painter(),
        widgets::Icon::Parent,
        Rect::from_center_size(rect.center(), Vec2::splat(width.min(19.))),
        color,
    );
    let response = response.on_hover_text("Layer parenting");
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(208.);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            ui.spacing_mut().interact_size.y = 32.;
            let controller = state
                .selected()
                .filter(|l| l.kind == LayerKind::Null && !state.is_multi());
            if let Some(null) = controller {
                let tab = ui.make_persistent_id(("show-parent", &null.id));
                let mut parents = ui.data(|d| d.get_temp::<bool>(tab)).unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut parents, false, "Link layers");
                    ui.selectable_value(&mut parents, true, "Parent layer");
                });
                ui.data_mut(|d| d.insert_temp(tab, parents));
                if !parents {
                    let id = null.id.clone();
                    let mut change = None;
                    let mut children = Vec::new();
                    ui.separator();
                    let layers = state.active_layers();
                    egui::ScrollArea::vertical()
                        .id_salt("children")
                        .max_height(220.)
                        .show(ui, |ui| {
                            let mut any = false;
                            for child in layers.iter().filter(|l| {
                                can_link(l)
                                    && !crate::audio::is_audio(l)
                                    && valid_parent(null, std::slice::from_ref(&l.id), layers)
                            }) {
                                any = true;
                                let old = child.binding.as_ref().and_then(|b| b.parent_id.as_ref());
                                let mut linked = old == Some(&id);
                                if linked {
                                    children.push(child.id.clone());
                                }
                                let label = if let Some(parent) = old
                                    .filter(|_| !linked)
                                    .and_then(|parent| layers.iter().find(|l| l.id == *parent))
                                {
                                    format!("{}  ·  from {}", child.name, parent.name)
                                } else {
                                    child.name.clone()
                                };
                                if ui
                                    .push_id(&child.id, |ui| ui.checkbox(&mut linked, label))
                                    .inner
                                    .changed()
                                {
                                    change = Some((child.id.clone(), linked));
                                }
                            }
                            if !any {
                                ui.label("Add a layer to link it here.");
                            }
                        });
                    if let Some((child, link)) = change {
                        if !state.apply_binding(&[child], link.then_some(id.as_str()), false, true)
                        {
                            state.status =
                                Some("Cannot link at this transform. Check the Null scale.".into());
                        }
                    } else if !children.is_empty()
                        && ui
                            .button(format!("Select linked layers ({})", children.len()))
                            .clicked()
                    {
                        let _ = state.select_siblings(children);
                        ui.close();
                    }
                    return;
                }
            } else {
                ui.strong("Parent layer");
            }

            if let Some(id) = current.as_ref().filter(|_| state.selected_ids.len() == 1) {
                if ui.button("Edit parent transform").clicked() {
                    state.select_layer(Some(id.clone()));
                    state.tab = crate::state::InspectorTab::Transform;
                    state.transform_subtab = crate::state::TransformSubTab::Position;
                    ui.close();
                    return;
                }
            }
            let mut choice = None;
            if ui.selectable_label(current.is_none(), "None").clicked() {
                choice = Some((None, false));
            }
            if let Some(id) = current.as_ref().filter(|_| state.selected_ids.len() == 1) {
                let mut locked = state
                    .selected()
                    .and_then(|l| l.binding.as_ref())
                    .is_some_and(|b| b.locked);
                if ui.checkbox(&mut locked, "Lock rotation").changed() {
                    choice = Some((Some(id.clone()), locked));
                }
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(220.)
                .show(ui, |ui| {
                    let layers = state.active_layers();
                    for nulls in [true, false] {
                        for parent in layers.iter().filter(|l| {
                            (l.kind == LayerKind::Null) == nulls
                                && valid_parent(l, &state.selected_ids, layers)
                        }) {
                            if ui
                                .push_id(&parent.id, |ui| {
                                    ui.selectable_label(
                                        current.as_ref() == Some(&parent.id),
                                        &parent.name,
                                    )
                                })
                                .inner
                                .clicked()
                            {
                                choice = Some((Some(parent.id.clone()), false));
                            }
                        }
                    }
                });
            if ui.button("+ New Null parent").clicked() {
                state.new_null_parent();
                ui.close();
            } else if let Some((id, locked)) = choice {
                state.bind_selected(id.as_deref(), locked);
                ui.close();
            }
            if state.selected_ids.len() == 1
                && state.selected().is_some_and(|l| l.kind != LayerKind::Null)
                && ui.button("Adjust pivot").clicked()
            {
                state.tab = crate::state::InspectorTab::Transform;
                state.transform_subtab = crate::state::TransformSubTab::Rotation;
                ui.close();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspector, viewport};
    use exomotion_shared::project::{FrameRate, Project};

    fn scene() -> EditorState {
        let mut p = Project::new(
            "test",
            "Links",
            1000,
            500,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        p.duration_frames = 180;
        let mut state = EditorState::new(p, None);
        for _ in 0..2 {
            state.add_layer(LayerKind::Shape, "Circle", "Circle", egui::Color32::WHITE);
        }
        state.layers[0].position = [0.6, 0.5];
        state
    }
    fn near(p: [f32; 2], q: [f32; 2]) {
        assert!(
            (p[0] - q[0]).abs() < 0.001 && (p[1] - q[1]).abs() < 0.001,
            "{p:?} != {q:?}"
        );
    }

    #[test]
    fn selected_null_replays_just_its_keyed_move_including_the_final_key() {
        let mut s = scene();
        assert!(s.new_null_parent());
        s.seek(1.);
        inspector::keyframe(&mut s);
        s.seek(2.);
        s.layers[0].z = 100.;
        inspector::keyframe(&mut s);
        s.null_preview = true;
        assert_eq!(s.null_range(), Some(30..61));
        s.seek(0.);
        s.focus_null();
        assert_eq!(s.frame(s.playhead_sec), 30);
        s.looping = false;
        s.toggle_playback();
        s.advance_playback(4.);
        assert!(!s.playing);
        assert_eq!(s.frame(s.playhead_sec), 60);
    }

    #[test]
    fn null_result_keeps_context_and_transmits_effects_through_a_chain() {
        let mut s = scene();
        let child = s.layers[0].id.clone();
        let background = s.layers[1].id.clone();
        assert!(s.new_null_parent());
        assert!(s.new_null_parent());
        let outer = s.layers[0].id.clone();
        assert!(inspector::add_catalog_effect(&mut s, "oscillate"));
        let e = &mut s.layers[0].effects[0];
        for (key, val) in [("angle", 0.), ("freq", 1.), ("mag", 80.), ("phase", 0.)] {
            fx::edit_number(e, key, 0, val, false);
        }
        s.null_preview = true;
        s.seek(0.25);
        let frame = Frame::preview(&s);
        assert!(s.layers.iter().all(|l| frame.includes(l)));
        near(frame.get(&child).point(600., 250.), [680., 250.]);
        near(frame.get(&background).point(500., 250.), [500., 250.]);
        near(
            Frame::before_null(&s, &outer).get(&child).point(600., 250.),
            [600., 250.],
        );
        assert_eq!(frame.get(&child), Frame::new(&s).get(&child));
        s.null_solo = true;
        assert!(!Frame::preview(&s).includes(s.layers.last().unwrap()));
    }

    #[test]
    fn null_driven_camera_projects_depth_identically_in_result_and_export() {
        let mut s = scene();
        s.layers[1].z = 935.;
        s.add_layer(LayerKind::Camera, "Camera", "Camera", egui::Color32::WHITE);
        assert!(s.new_null_parent());
        s.layers[0].position[0] = 0.6;
        let check = |s: &EditorState, frame: Frame| {
            near(frame.get(&s.layers[2].id).point(600., 250.), [500., 250.]);
            near(frame.get(&s.layers[3].id).point(500., 250.), [450., 250.]);
        };
        check(&s, Frame::new(&s));
        s.null_preview = true;
        assert!(s.null_range().is_some());
        check(&s, Frame::preview(&s));
        s.null_preview = false;
        s.camera_view = true;
        check(&s, Frame::preview(&s));
        s.layers[0].z = 467.5;
        near(
            Frame::preview(&s).get(&s.layers[2].id).point(620., 250.),
            [540., 250.],
        );
    }

    #[test]
    fn solo_null_tracks_selection_and_never_applies_to_export() {
        let mut s = scene();
        s.layers[0].start_sec = 1.;
        s.layers[0].end_sec = 2.;
        s.layers[1].start_sec = 3.;
        s.layers[1].end_sec = 4.;
        let a = s.layers[0].id.clone();
        let b = s.layers[1].id.clone();
        assert!(s.new_null_parent());
        assert!(s.new_null_parent());
        let outer = s.selected_layer.clone().unwrap();
        s.select_layer(Some(b.clone()));
        assert!(s.new_null_parent());
        let other = s.selected_layer.clone().unwrap();
        s.null_preview = true;
        s.null_solo = true;
        s.select_layer(Some(outer));
        let check = |s: &EditorState, first: bool| {
            for before in [false, true] {
                let rig = crate::preview::null_frame(s, before);
                for l in &s.layers {
                    if l.id == a || l.id == b {
                        assert_eq!(rig.includes(l), (l.id == a) == first);
                        assert!(Frame::new(s).includes(l));
                    }
                }
            }
        };
        check(&s, true);
        assert_eq!(s.null_range(), Some(30..60));
        assert_eq!(s.playhead_sec, 1.);
        s.select_layer(Some(other));
        check(&s, false);
        assert_eq!(s.playhead_sec, 3.);
        s.toggle_playback();
        s.advance_playback(4.);
        assert!(!s.playing);
        assert_eq!(s.frame(s.playhead_sec), 119);
        s.select_layer(None);
        s.toggle_playback();
        assert!(!s.playing);
        assert!(s.layers.iter().all(|l| !Frame::preview(&s).includes(l)));
    }

    #[test]
    fn null_comparison_preserves_ancestor_motion_and_playback_range() {
        let mut s = scene();
        s.layers[0].end_sec = 4.;
        let child = s.selected_layer.clone().unwrap();
        assert!(s.new_null_parent());
        let inner = s.selected_layer.clone().unwrap();
        assert!(s.new_null_parent());
        s.layers[0].position[0] += 0.1;
        s.layers[1].position[0] += 0.2;
        s.layers[1].start_sec = 1.;
        s.layers[1].end_sec = 3.;
        s.select_layer(Some(child.clone()));
        s.null_preview = true;
        let pos = |before| {
            crate::preview::null_frame(&s, before)
                .get(&child)
                .point(600., 250.)
        };
        near(pos(false), [900., 250.]);
        near(pos(true), [700., 250.]);
        near(pos(false), [900., 250.]);
        assert_eq!(s.null_range(), Some(30..90));
        s.looping = false;
        s.toggle_playback();
        assert_eq!(s.frame(s.playhead_sec), 30);
        s.advance_playback(3.1);
        assert!(!s.playing);
        assert_eq!(s.frame(s.playhead_sec), 89);
        s.looping = true;
        s.toggle_playback();
        s.advance_playback(3.);
        assert!(s.playing);
        assert_eq!(s.frame(s.playhead_sec), 30);
        assert_eq!(s.layers[1].id, inner);
        assert!(!crate::mobile::navigate_back(&mut s));
        assert!(!s.playing && !s.null_preview);
        assert_eq!(s.selected_layer.as_ref(), Some(&child));
    }

    #[test]
    fn connect_from_null_keeps_selection_and_rejects_cycles() {
        let mut s = scene();
        let child = s.layers[0].id.clone();
        s.add_layer(LayerKind::Null, "Null", "Null", egui::Color32::WHITE);
        let null = s.selected_layer.clone().unwrap();
        let link = |s: &mut EditorState, enabled: bool| {
            s.apply_binding(
                std::slice::from_ref(&child),
                enabled.then_some(null.as_str()),
                false,
                true,
            )
        };
        assert!(link(&mut s, true));
        assert_eq!(s.selected_layer.as_ref(), Some(&null));
        assert!(!s.bind_selected(Some(&child), false));
        s.selected_mut().unwrap().position[0] += 0.2;
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 500.));
        let point = |s: &EditorState| {
            Frame::new(s)
                .map(&s.layers[1], stage, egui::pos2(600., 250.))
                .x
        };
        assert!((point(&s) - 800.).abs() < 0.01);
        assert!(link(&mut s, false));
        s.selected_mut().unwrap().position[0] += 0.2;
        assert!((point(&s) - 800.).abs() < 0.01);
        s.undo();
        assert_eq!(
            s.layers[1].binding.as_ref().unwrap().parent_id.as_ref(),
            Some(&null)
        );
    }

    #[test]
    fn moving_pivot_preserves_sheared_pose_and_joint_position() {
        let mut state = scene();
        let l = &mut state.layers[0];
        l.rotation = 35.;
        l.scale = [0.6, 0.2];
        l.skew_x = 21.;
        let size = [1000., 500.];
        let before = local(l, size);
        l.set_anchor_offset(Vec2::new(83., -34.));
        let p = l.pivot.unwrap().anchor;
        near(before.point(5., 6.), local(l, size).point(5., 6.));
        l.rotation = 118.;
        l.scale = [0.8, 0.1];
        near(local(l, size).point(p[0], p[1]), [683., 216.]);
        let next = local(l, size);
        l.set_anchor_offset(Vec2::ZERO);
        near(next.point(15., 3.), local(l, size).point(15., 3.));
    }

    #[test]
    fn nested_motion_preserves_links_order_history_and_saved_pose() {
        let mut state = scene();
        let children: Vec<_> = state.layers.iter().map(|l| l.id.clone()).collect();
        state.selected_ids = children.clone();
        assert!(state.new_null_parent());
        let mid = state.selected_layer.clone().unwrap();
        state.undo();
        assert_eq!(state.layers.len(), 2);
        assert!(state.layers.iter().all(|l| l.binding.is_none()));
        state.redo();
        state.select_layer(Some(mid.clone()));
        assert!(state.new_null_parent());
        assert!(!state.bind_selected(Some(&children[0]), false));
        state.layers[1].position[0] += 0.1;
        state.layers[0].rotation = 90.;
        state.layers[0].scale = [2., 0.5];
        let frame = Frame::new(&state);
        near(frame.get(&children[0]).point(600., 250.), [500., 650.]);
        near(frame.get(&children[1]).point(500., 250.), [500., 450.]);
        let stage = Rect::from_min_size(egui::pos2(15., 26.), egui::vec2(400., 200.));
        let p = egui::pos2(301., 91.);
        let mapped = frame.map(&state.layers[2], stage, p);
        assert!(frame.unmap(&children[0], stage, mapped).distance(p) < 0.001);
        let svg = viewport::export_svg(&state).unwrap();
        assert_eq!(svg.matches("<ellipse").count(), 2);
        assert_eq!(svg.matches("matrix(").count(), 2);
        assert!(!svg.contains("<rect"));
        state.sync_project().unwrap();
        let json = serde_json::to_string(&state.project).unwrap();
        let mut saved = EditorState::new(serde_json::from_str(&json).unwrap(), None);
        assert_eq!(viewport::export_svg(&saved).unwrap(), svg);
        saved.select_layer(Some(mid));
        saved.delete_selected_layers();
        near(
            Frame::new(&saved).get(&children[0]).point(600., 250.),
            [500., 650.],
        );
        assert_eq!(saved.layers[1].id, children[0]);
        assert_eq!(saved.layers[2].id, children[1]);
    }

    #[test]
    fn grouped_null_moves_linked_art_once_and_duplicate_has_its_own_controller() {
        let mut state = scene();
        let child = state.layers[0].id.clone();
        assert!(state.new_null_parent());
        let parent = state.selected_layer.clone().unwrap();
        state.selected_ids = vec![parent.clone(), child.clone()];
        assert!(state.create_group_from_selection(crate::state::GroupMode::Normal));
        let group = &mut state.layers[0];
        let old = group.pose();
        group.position[0] += 0.1;
        group.transform_contents(old, 2.);
        let center = |s: &EditorState, index: usize| {
            let art = &s.layers[index].children[1];
            Frame::new(s)
                .get(&art.id)
                .point(art.position[0] * 1000., art.position[1] * 500.)
        };
        near(center(&state, 0), [700., 250.]);
        state.duplicate_selected_layers();
        let copy = &mut state.layers[0];
        assert_ne!(copy.children[0].id, parent);
        copy.children[0].position[1] += 0.2;
        near(center(&state, 0), [700., 350.]);
        near(center(&state, 1), [700., 250.]);
        state.seek(1.);
        state.split_at_playhead();
        state.layers[0].children[0].position[0] += 0.1;
        near(center(&state, 0), [800., 350.]);
        near(center(&state, 1), [700., 350.]);
        state.undo();
        near(center(&state, 0), [700., 350.]);
    }

    #[test]
    fn scale_assist_and_parenting_helper_respect_attachment_and_independent_locks() {
        let mut s = scene();
        let id = s.layers[0].id.clone();
        assert!(s.new_null_parent());
        assert!(inspector::add_catalog_effect(&mut s, "scaleassist"));
        s.layers[0].effects[0]
            .parameters
            .insert("scale".into(), 2.into());
        s.layers[0].rotation = 90.;
        s.select_layer(Some(id.clone()));
        assert!(inspector::add_catalog_effect(&mut s, "parenthelper"));
        let check = |s: &EditorState, x| Frame::new(s).get(&id).point(x, 250.);
        near(check(&s, 600.), [500., 450.]);
        near(check(&s, 610.), [500., 470.]);
        s.layers[1].effects[0]
            .parameters
            .insert("rotateMode".into(), 1.into());
        near(check(&s, 610.), [520., 450.]);
        s.layers[1].effects[0]
            .parameters
            .insert("scaleMode".into(), 1.into());
        near(check(&s, 610.), [510., 450.]);
        s.layers[1].effects[0]
            .parameters
            .insert("followPosition".into(), false.into());
        near(check(&s, 610.), [610., 250.]);
        s.layers[1].effects[0].enabled = false;
        near(check(&s, 610.), [500., 470.]);
    }

    #[test]
    fn parenting_helper_rolls_by_signed_parent_and_child_travel() {
        let mut s = scene();
        let id = s.layers[0].id.clone();
        let parent = s.layers[1].id.clone();
        s.layers[0].scale = [0.1, 0.2]; // 100 px diameter
        assert!(s.bind_selected(Some(&parent), true));
        assert!(inspector::add_catalog_effect(&mut s, "parenthelper"));
        s.layers[1].position = [0.6, 0.65]; // parent moves (+100, +75)
        s.layers[0].position = [0.55, 0.25]; // child moves (-50, -125)
        let check = |s: &EditorState, x: f32, y: f32, angle: f32| {
            let matrix = Frame::new(s).get(&id);
            near(matrix.point(550., 125.), [x, y]);
            near(
                matrix.point(560., 125.),
                [x + 10. * angle.cos(), y + 10. * angle.sin()],
            );
        };
        check(&s, 650., 200., 0.);
        fx::edit_number(&mut s.layers[0].effects[0], "autoRotate", 0, 1., false);
        check(&s, 650., 200., 1.);
        fx::edit_number(&mut s.layers[0].effects[0], "autoRotate", 0, 2., false);
        check(&s, 650., 200., -1.);
        fx::edit_number(&mut s.layers[0].effects[0], "radiusAdjust", 0, -50., false);
        check(&s, 650., 200., -50.); // radius bottoms out at one pixel
        fx::edit_number(&mut s.layers[0].effects[0], "radiusAdjust", 0, 50., false);
        check(&s, 650., 200., -0.5);
        s.layers[0].effects[0].strength = 0.5;
        check(&s, 650., 200., -0.25);
        s.layers[0].effects[0].strength = 1.;
        s.layers[0].effects[0]
            .parameters
            .insert("followPosition".into(), false.into());
        check(&s, 550., 125., -1.25);
        s.layers[0].effects[0].enabled = false;
        check(&s, 650., 200., 0.);
    }

    #[test]
    fn parenting_helper_roll_preserves_pivot_through_seek_and_rebind() {
        let mut s = scene();
        let id = s.layers[0].id.clone();
        let parent = s.layers[1].id.clone();
        s.layers[0].scale = [0.1, 0.2];
        s.layers[0].set_anchor_offset(Vec2::new(30., 0.));
        assert!(s.bind_selected(Some(&parent), false));
        assert!(inspector::add_catalog_effect(&mut s, "parenthelper"));
        let e = &mut s.layers[0].effects[0];
        fx::edit_number(e, "autoRotate", 0, 1., false);
        fx::edit_number(e, "radiusAdjust", 0, 0., true);
        fx::edit_number(e, "radiusAdjust", 60, 100., true);
        inspector::keyframe(&mut s);
        s.seek(2.);
        s.layers[0].position[0] = 0.8;
        inspector::keyframe(&mut s);
        let check = |s: &EditorState| {
            let matrix = Frame::new(s).get(&id);
            near(matrix.point(730., 250.), [730., 250.]);
            near(
                matrix.point(740., 250.),
                [730. + 10. * 1_f32.cos(), 250. + 10. * 1_f32.sin()],
            );
        };
        s.seek(1.);
        check(&s);
        s.seek(0.);
        near(Frame::new(&s).get(&id).point(640., 250.), [640., 250.]);
        s.layers[0].binding.as_mut().unwrap().child_at_bind = None;
        s.seek(1.);
        check(&s);
        assert!(s.bind_selected(None, false));
        check(&s);
        assert!(s.bind_selected(Some(&parent), false));
        check(&s);
    }

    #[test]
    fn rotation_lock_follows_position_and_rebinding_does_not_jump() {
        let mut state = scene();
        let id = state.layers[0].id.clone();
        let parent = state.layers[1].id.clone();
        state.layers[1].scale = [0., 1.];
        assert!(!state.bind_selected(Some(&parent), true));
        state.layers[1].scale = [1., 1.];
        assert!(state.bind_selected(Some(&parent), true));
        state.layers[1].rotation = 90.;
        let at = |s: &EditorState, x| Frame::new(s).get(&id).point(x, 250.);
        near(at(&state, 600.), [500., 350.]);
        near(at(&state, 610.), [510., 350.]);
        assert!(state.bind_selected(None, false));
        state.layers[1].rotation = 170.;
        near(at(&state, 610.), [510., 350.]);
        assert!(state.bind_selected(Some(&parent), false));
        near(at(&state, 610.), [510., 350.]);
    }

    #[test]
    fn keyframed_null_moves_near_planes_faster_and_limits_projection() {
        let mut state = scene();
        state.camera_distance = 1000.;
        state.selected_ids = state.layers.iter().map(|l| l.id.clone()).collect();
        assert!(state.new_null_parent());
        state.layers[1].z = -500.;
        state.layers[2].z = 1000.;
        inspector::keyframe(&mut state);
        state.seek(2.);
        state.layers[0].position[0] = 0.7;
        inspector::keyframe(&mut state);
        state.seek(1.);
        let frame = Frame::new(&state);
        near(
            frame.get(&state.layers[1].id).point(500., 250.),
            [700., 250.],
        );
        near(
            frame.get(&state.layers[2].id).point(500., 250.),
            [550., 250.],
        );
        state.layers[0].z = -5000.;
        let frame = Frame::new(&state);
        assert_eq!(frame.get(&state.layers[1].id).0[0], 20.);
    }
}
