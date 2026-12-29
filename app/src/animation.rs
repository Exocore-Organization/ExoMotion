//! Transform tracks share the legacy key list. A dedicated track overrides
//! just its own values. Removing its last key restores the combined track.
use crate::{
    state::{BorderShadowEasing, EditorState, Layer, TransformKeyframe},
    theme,
};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
mod motion_curve;
pub use motion_curve::Motion;
mod graph;
pub(crate) use graph::panel;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    All,
    X,
    Y,
    Z,
    Rotation,
    Scale,
    Skew,
}
const CHANNELS: [(Channel, &str); 7] = [
    (Channel::All, "All"),
    (Channel::X, "X"),
    (Channel::Y, "Y"),
    (Channel::Z, "Z"),
    (Channel::Rotation, "Rot"),
    (Channel::Scale, "Size"),
    (Channel::Skew, "Skew"),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Curve {
    Preset(BorderShadowEasing),
    Hold,
    Cubic([f32; 4]),
    Motion {
        mode: Motion,
        handle: [f32; 2],
        reversed: bool,
    },
}
impl Curve {
    pub(crate) fn sample(self, t: f32) -> f32 {
        if t <= 0. {
            return 0.;
        }
        if t >= 1. {
            return 1.;
        }
        match self {
            Self::Preset(p) => p.sample(t),
            Self::Hold => 0.,
            Self::Motion {
                mode,
                handle,
                reversed,
            } => {
                if reversed {
                    1. - mode.sample(handle, 1. - t)
                } else {
                    mode.sample(handle, t)
                }
            }
            Self::Cubic(points) => {
                let [a, b, c, d] = points.map(|v| f64::from(v.clamp(0., 1.)));
                exomotion_shared::easing::cubic_bezier(a, b, c, d, t.into()) as f32
            }
        }
    }
    fn handles(self) -> [f32; 4] {
        match self {
            Self::Cubic(points) => points,
            Self::Preset(BorderShadowEasing::EaseIn) => [0.42, 0., 1., 1.],
            Self::Preset(BorderShadowEasing::EaseOut) => [0., 0., 0.58, 1.],
            Self::Preset(BorderShadowEasing::EaseInOut) => [0.42, 0., 0.58, 1.],
            _ => [0.27, 0.27, 0.73, 0.73],
        }
    }
}

impl EditorState {
    pub(crate) fn fps(&self) -> f32 {
        let rate = self.project.frame_rate;
        rate.numerator.max(1) as f32 / rate.denominator.max(1) as f32
    }
}

/// Borrow track values without changing the editor playhead or copying media.
pub(crate) struct SampledPose<'a> {
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub rotation: f32,
    pub z: f32,
    orbit: [f32; 3],
    skew_x: f32,
    skew_y: f32,
    aspect_lock: bool,
    shape: Option<&'a str>,
}
impl Layer {
    pub(crate) fn pose_at(&self, time: f32) -> SampledPose<'_> {
        let mut pose = SampledPose {
            position: self.position,
            scale: self.scale,
            rotation: self.rotation,
            z: self.z,
            orbit: self.orbit,
            skew_x: self.skew_x,
            skew_y: self.skew_y,
            aspect_lock: self.aspect_lock,
            shape: None,
        };
        for (channel, _) in CHANNELS {
            let mut left: Option<&TransformKeyframe> = None;
            let mut right: Option<&TransformKeyframe> = None;
            for k in self
                .transform_keyframes
                .iter()
                .filter(|k| k.channel == channel)
            {
                if k.time_sec <= time && left.is_none_or(|l| l.time_sec < k.time_sec) {
                    left = Some(k)
                }
                if k.time_sec >= time && right.is_none_or(|r| r.time_sec > k.time_sec) {
                    right = Some(k)
                }
            }
            let Some(a) = left.or(right) else { continue };
            let b = right.unwrap_or(a);
            let t = if b.time_sec > a.time_sec {
                a.curve
                    .unwrap_or(Curve::Preset(self.transform_easing))
                    .sample((time - a.time_sec) / (b.time_sec - a.time_sec))
            } else {
                0.
            };
            let lerp = |x: f32, y: f32| x + (y - x) * t;
            let applies = |c| channel == Channel::All || channel == c;
            if applies(Channel::X) {
                pose.position[0] = lerp(a.position[0], b.position[0]);
            }
            if applies(Channel::Y) {
                pose.position[1] = lerp(a.position[1], b.position[1]);
            }
            if applies(Channel::Z) {
                pose.z = lerp(a.z, b.z);
            }
            if applies(Channel::Rotation) {
                pose.rotation = lerp(a.rotation, b.rotation);
                pose.orbit = std::array::from_fn(|i| lerp(a.orbit[i], b.orbit[i]));
            }
            if applies(Channel::Scale) {
                pose.scale = std::array::from_fn(|i| lerp(a.scale[i], b.scale[i]));
                pose.aspect_lock = a.aspect_lock;
            }
            if applies(Channel::Skew) {
                pose.skew_x = lerp(a.skew_x, b.skew_x);
                pose.skew_y = lerp(a.skew_y, b.skew_y);
            }
            if channel == Channel::All {
                pose.shape = Some(&a.shape);
            }
        }
        pose
    }
    pub(crate) fn sample_transform(&mut self, time: f32) {
        if self.transform_keyframes.is_empty() {
            return;
        }
        let pose = self.pose_at(time);
        let shape = pose.shape.filter(|s| *s != self.shape).map(str::to_owned);
        (
            self.position,
            self.scale,
            self.rotation,
            self.z,
            self.orbit,
            self.skew_x,
            self.skew_y,
            self.aspect_lock,
        ) = (
            pose.position,
            pose.scale,
            pose.rotation,
            pose.z,
            pose.orbit,
            pose.skew_x,
            pose.skew_y,
            pose.aspect_lock,
        );
        if let Some(shape) = shape {
            self.shape = shape;
        }
    }

    pub(crate) fn update_pose_keys(&mut self, time: f32, tolerance: f32) {
        // An override must not overwrite the value the combined track will
        // restore when the user removes the last key on the dedicated track.
        let mut overridden = [false; CHANNELS.len()];
        for key in &self.transform_keyframes {
            overridden[key.channel as usize] = true;
        }
        // Only write properties that actually moved. Sampling an unarmed
        // property returns the live value and must not start a new track.
        let sampled = self.pose_at(time);
        let changes = [
            (Channel::X, sampled.position[0] != self.position[0]),
            (Channel::Y, sampled.position[1] != self.position[1]),
            (Channel::Z, sampled.z != self.z),
            (
                Channel::Rotation,
                sampled.rotation != self.rotation || sampled.orbit != self.orbit,
            ),
            (
                Channel::Scale,
                sampled.scale != self.scale || sampled.aspect_lock != self.aspect_lock,
            ),
            (
                Channel::Skew,
                sampled.skew_x != self.skew_x || sampled.skew_y != self.skew_y,
            ),
        ];
        for (axis, changed) in changes {
            let track = if overridden[axis as usize] {
                axis
            } else {
                Channel::All
            };
            if changed
                && overridden[track as usize]
                && !self
                    .transform_keyframes
                    .iter()
                    .any(|k| k.channel == track && (k.time_sec - time).abs() < tolerance)
            {
                crate::inspector::insert_transform_key(self, time, track);
            }
        }
        for key in &mut self.transform_keyframes {
            if (key.time_sec - time).abs() >= tolerance {
                continue;
            }
            let channel = key.channel;
            let applies = |c| channel == c || (channel == Channel::All && !overridden[c as usize]);
            if applies(Channel::X) {
                key.position[0] = self.position[0];
            }
            if applies(Channel::Y) {
                key.position[1] = self.position[1];
            }
            if applies(Channel::Rotation) {
                key.rotation = self.rotation;
                key.orbit = self.orbit;
            }
            if applies(Channel::Z) {
                key.z = self.z;
            }
            if applies(Channel::Scale) {
                key.scale = self.scale;
                key.aspect_lock = self.aspect_lock;
            }
            if applies(Channel::Skew) {
                key.skew_x = self.skew_x;
                key.skew_y = self.skew_y;
            }
        }
    }
}

fn track_menu(ui: &mut egui::Ui, current: Channel) -> Option<Channel> {
    for (channel, name) in CHANNELS {
        if ui.selectable_label(current == channel, name).clicked() {
            ui.close();
            return Some(channel);
        }
    }
    None
}

fn switch_track(s: &mut EditorState, c: Channel) {
    if c != s.transform_channel && s.key_selection.is_some() {
        s.key_selection = Some(Default::default());
    }
    s.transform_channel = c;
    s.depth_pad = c == Channel::Z;
    use crate::state::TransformSubTab::*;
    s.transform_subtab = match c {
        Channel::Rotation => Rotation,
        Channel::Scale => Scale,
        Channel::Skew => Skew,
        _ => Position,
    };
}

pub fn track_menu_button(ui: &mut egui::Ui, s: &mut EditorState) {
    let current = s.transform_channel;
    let name = CHANNELS.iter().find(|(c, _)| *c == current).unwrap().1;
    let button = ui
        .button(format!("{name} ▾"))
        .on_hover_text("Transform track");
    egui::Popup::menu(&button).show(|ui| {
        if let Some(c) = track_menu(ui, current) {
            switch_track(s, c);
        }
    });
}

pub fn graph_open(s: &EditorState) -> bool {
    use crate::state::InspectorTab::*;
    match s.tab {
        Transform => s.transform_curve_open,
        Blending => s.blending_curve_open,
        ColorFill => s.color_curve_open,
        EditShape => s.shape_curve_open,
        Audio => s.audio_curve_open,
        Speed => s.speed_curve_open,
        BorderShadow => s.border_shadow_curve_open,
        _ => false,
    }
}

pub fn graph(ui: &mut egui::Ui, s: &mut EditorState) {
    use crate::state::InspectorTab::*;
    let tab = s.tab;
    let Some(l) = s.selected() else { return };
    let channel = if tab == EditShape {
        Channel::All
    } else {
        s.transform_channel
    };
    let mut keys: Vec<(usize, f32, Option<Curve>)> = Vec::new();
    macro_rules! read {
        ($list:expr, $keep:expr) => {{
            for (i, k) in $list.iter().enumerate() {
                if ($keep)(k) {
                    keys.push((i, k.time_sec, k.curve));
                }
            }
        }};
    }
    let default = match tab {
        ColorFill => {
            read!(l.color_keyframes, |_| true);
            BorderShadowEasing::Linear
        }
        Blending => {
            read!(l.opacity_keyframes, |_| true);
            l.opacity_easing
        }
        Speed => {
            read!(l.speed_keyframes, |_| true);
            l.speed_easing
        }
        Audio => {
            read!(l.volume_keyframes, |_| true);
            l.volume_easing
        }
        BorderShadow => {
            read!(
                l.border_shadow_keyframes,
                |k: &crate::state::BorderShadowKeyframe| k.tab == s.border_shadow_tab
                    && k.style.is_some()
            );
            l.border_shadow_easing
        }
        _ => {
            read!(l.transform_keyframes, |k: &TransformKeyframe| k.channel
                == channel);
            l.transform_easing
        }
    };
    keys.sort_by(|a, b| a.1.total_cmp(&b.1));
    keys.dedup_by(|a, b| a.1 == b.1);
    let time = s.playhead_sec;
    let pos = keys
        .partition_point(|k| k.1 <= time)
        .saturating_sub(1)
        .min(keys.len().saturating_sub(2));
    let (initial, progress) =
        if keys.len() >= 2 && time >= keys[0].1 && time <= keys.last().unwrap().1 {
            let (_, a, c) = keys[pos];
            (
                Some(c.unwrap_or(Curve::Preset(default))),
                (time - a) / (keys[pos + 1].1 - a),
            )
        } else {
            (None, 0.)
        };
    let out = panel(
        ui,
        initial,
        keys.len(),
        progress,
        s.curve_clipboard,
        (tab == Transform).then_some(channel),
    );
    if out.back {
        crate::mobile::back(s);
        return;
    }
    if let Some(c) = out.track {
        switch_track(s, c);
        return;
    }
    if let Some(c) = out.copy {
        s.curve_clipboard = Some(c);
    }
    if out.jump != 0 {
        let next = if time < keys[0].1 {
            0
        } else if time > keys.last().unwrap().1 {
            keys.len() - 1
        } else if out.jump > 0 {
            pos + 1
        } else if time <= keys[pos].1 {
            pos.saturating_sub(1)
        } else {
            pos
        };
        s.playing = false;
        s.seek(keys[next].1);
    }
    if let Some(c) = out.change {
        let before = s.edit_snapshot(ui);
        let l = s.selected_mut().unwrap();
        for &(i, _, _) in &keys[..keys.len() - 1] {
            if out.all || i == keys[pos].0 {
                match tab {
                    ColorFill => l.color_keyframes[i].curve = Some(c),
                    Blending => l.opacity_keyframes[i].curve = Some(c),
                    Audio => l.volume_keyframes[i].curve = Some(c),
                    Speed => l.speed_keyframes[i].curve = Some(c),
                    BorderShadow => l.border_shadow_keyframes[i].curve = Some(c),
                    _ => l.transform_keyframes[i].curve = Some(c),
                }
            }
        }
        s.record_edit(ui, before);
        s.playing = false;
        s.seek(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspector, state::LayerKind};
    use exomotion_shared::project::{FrameRate, Project};

    #[test]
    fn pad_only_autokeys_the_armed_axis() {
        let p = Project::new(
            "pad",
            "Pad",
            720,
            720,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        let mut s = EditorState::new(p, None);
        s.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
        let l = s.selected_mut().unwrap();
        inspector::toggle_transform_keyframe(l, 0., Channel::X, 30.);
        for x in [0.6, 0.7, 0.8] {
            l.position = [x, 0.1];
            l.update_pose_keys(1., 0.5 / 30.);
        }
        assert_eq!(l.transform_keyframes.len(), 2);
        assert!(l
            .transform_keyframes
            .iter()
            .all(|k| k.channel == Channel::X));
        assert_eq!(l.pose_at(1.).position[0], 0.8);
    }
    #[test]
    fn independent_null_tracks_hold_and_reopen_with_per_segment_curves() {
        let mut p = Project::new(
            "channel",
            "Tracks",
            720,
            720,
            FrameRate {
                numerator: 60,
                denominator: 1,
            },
        );
        p.duration_frames = 300;
        let mut s = EditorState::new(p, None);
        s.add_layer(LayerKind::Null, "Null", "Null", Color32::WHITE);
        for (channel, time, val) in [
            (Channel::X, 0., 0.1),
            (Channel::X, 2., 0.9),
            (Channel::Z, 0.5, 100.),
            (Channel::Z, 1., 300.),
            (Channel::Z, 3., 900.),
            (Channel::Rotation, 2., 42.),
        ] {
            s.transform_channel = channel;
            s.seek(time);
            let l = s.selected_mut().unwrap();
            match channel {
                Channel::X => l.position[0] = val,
                Channel::Z => l.z = val,
                _ => l.rotation = val,
            }
            inspector::keyframe(&mut s);
        }
        let curve = Curve::Cubic([0., 0., 0., 1.]);
        assert_eq!(curve.sample(0.), 0.);
        assert_eq!(curve.sample(1.), 1.);
        assert!((curve.sample(0.125) - 0.5).abs() < 0.001);
        s.layers[0].transform_keyframes[0].curve = Some(curve);
        s.layers[0].transform_keyframes[1].curve = Some(Curve::Hold);
        s.sync_project().unwrap();
        let mut s = EditorState::new(
            serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap(),
            None,
        );
        s.seek(0.25);
        assert!((s.layers[0].position[0] - 0.5).abs() < 0.001);
        assert_eq!(s.layers[0].rotation, 42.);
        s.seek(0.75);
        assert_eq!(s.layers[0].z, 100.);
        s.seek(1.);
        assert_eq!(s.layers[0].z, 300.);
        s.seek(2.);
        assert_eq!(s.layers[0].z, 600.);
        assert_eq!(s.layers[0].position[0], 0.9);
        s.seek(4.);
        assert_eq!(s.layers[0].z, 900.);
    }
}
