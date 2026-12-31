//! Native, non-destructive single-image portrait deformation. This is a
//! bounded 2D texture mesh, not Cubism, a segmentation model or 3D tracking.
use crate::state::{EditorState, Layer, LayerKind};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};
pub(crate) mod expressions;

pub const POINT_NAMES: [&str; 6] = ["Head", "Left eye", "Right eye", "Mouth", "Hair", "Body"];
pub const CONTROL_NAMES: [&str; 5] = ["Head", "Gaze", "Mouth", "Hair", "Body"];
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pose {
    pub head: [f32; 2],
    pub tilt: f32,
    pub gaze: [f32; 2],
    pub blink: f32,
    pub wink: f32,
    pub mouth: [f32; 2],
    pub hair: [f32; 2],
    pub body: [f32; 2],
}
impl Pose {
    pub fn valid(self) -> bool {
        self.head
            .into_iter()
            .chain(self.gaze)
            .chain(self.mouth)
            .chain(self.hair)
            .chain(self.body)
            .chain([self.tilt, self.wink])
            .all(|x| x.is_finite() && x.abs() <= 1.)
            && self.blink.is_finite()
            && (0. ..=1.).contains(&self.blink)
    }
    fn bounded(self) -> Self {
        fn b(v: f32) -> f32 {
            if v.is_finite() {
                v.clamp(-1., 1.)
            } else {
                0.
            }
        }
        Self {
            head: self.head.map(b),
            tilt: b(self.tilt),
            gaze: self.gaze.map(b),
            blink: b(self.blink).max(0.),
            wink: b(self.wink),
            mouth: self.mouth.map(b),
            hair: self.hair.map(b),
            body: self.body.map(b),
        }
    }
    fn mix(self, o: Self, t: f32) -> Self {
        let f = |a: f32, b: f32| a + (b - a) * t;
        let p = |a: [f32; 2], b: [f32; 2]| [f(a[0], b[0]), f(a[1], b[1])];
        Self {
            head: p(self.head, o.head),
            tilt: f(self.tilt, o.tilt),
            gaze: p(self.gaze, o.gaze),
            blink: f(self.blink, o.blink),
            wink: f(self.wink, o.wink),
            mouth: p(self.mouth, o.mouth),
            hair: p(self.hair, o.hair),
            body: p(self.body, o.body),
        }
    }
    pub fn control(&self, i: usize) -> [f32; 2] {
        match i {
            0 => self.head,
            1 => self.gaze,
            2 => self.mouth,
            3 => self.hair,
            _ => self.body,
        }
    }
    pub fn set_control(&mut self, i: usize, v: [f32; 2]) {
        match i {
            0 => {
                self.head = v;
                self.tilt = v[0] * 0.45
            }
            1 => self.gaze = v,
            2 => self.mouth = v,
            3 => self.hair = v,
            _ => self.body = v,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PoseKey {
    pub time: f32,
    pub pose: Pose,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PortraitRig {
    pub points: [[f32; 2]; 6],
    pub face_size: [f32; 2],
    pub base: Pose,
    pub keys: Vec<PoseKey>,
    pub idle: bool,
    pub estimated: bool,
    pub offset_sec: f32,
    pub refined_expression: bool,
    pub patches: Vec<expressions::Patch>,
    /// An optional source-space outline restricts mesh motion to the subject.
    pub motion_region: Vec<[f32; 2]>,
    pub hair_follow: bool,
    pub hair_strength: f32,
}
impl Default for PortraitRig {
    fn default() -> Self {
        Self {
            points: [
                [0.5, 0.32],
                [0.40, 0.37],
                [0.60, 0.37],
                [0.50, 0.50],
                [0.50, 0.14],
                [0.50, 0.75],
            ],
            face_size: [0.40, 0.35],
            base: Pose::default(),
            keys: vec![],
            idle: true,
            estimated: false,
            offset_sec: 0.,
            refined_expression: true,
            patches: vec![],
            motion_region: vec![],
            hair_follow: true,
            hair_strength: 0.7,
        }
    }
}
impl PortraitRig {
    pub fn set_points(
        &mut self,
        points: [[f32; 2]; 6],
        size: Option<[f32; 2]>,
    ) -> Result<(), String> {
        if points
            .iter()
            .flatten()
            .any(|n| !n.is_finite() || !(0. ..=1.).contains(n))
            || size.is_some_and(|v| {
                v.iter()
                    .any(|n| !n.is_finite() || !(0.08..=0.85).contains(n))
            })
        {
            return Err("Portrait landmarks or face size outside normalized bounds".into());
        }
        if points[1][0] >= points[2][0] {
            return Err("Left eye must be left of right eye".into());
        }
        self.points = points;
        if let Some(v) = size {
            self.face_size = v;
        }
        Ok(())
    }
    pub fn set_motion_region(&mut self, outline: Vec<[f32; 2]>) -> Result<(), String> {
        if outline.is_empty() {
            self.motion_region.clear();
            return Ok(());
        }
        if !(3..=48).contains(&outline.len())
            || outline
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err("Outline needs 3–48 normalized points".into());
        }
        let area: f32 = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
            .sum();
        if area.abs() < 0.002 {
            return Err("Outline is too small".into());
        }
        self.motion_region = outline;
        Ok(())
    }
    /// Scrub-independent delayed spring response, evaluated from authored keys.
    pub fn sample(&self, t: f32, idle: bool) -> Pose {
        let t = t + self.offset_sec;
        let mut p = if self.keys.is_empty() {
            self.base
        } else {
            let i = self.keys.partition_point(|k| k.time <= t);
            let a = &self.keys[i.saturating_sub(1)];
            if let Some(b) = self.keys.get(i).filter(|b| b.time > a.time) {
                let v = ((t - a.time) / (b.time - a.time)).clamp(0., 1.);
                a.pose.mix(b.pose, v * v * (3. - 2. * v))
            } else {
                a.pose
            }
        };
        if idle && self.idle {
            // A quick blink in a longer irregular-feeling breathing cycle.
            let cycle = (t + 1.).rem_euclid(7.1);
            let pulse = |at: f32| {
                let d = cycle - at;
                let width = if d < 0. { 0.105 } else { 0.145 };
                let x = (1. - d.abs() / width).clamp(0., 1.);
                x * x * (3. - 2. * x)
            };
            p.blink = p.blink.max(pulse(2.25)).max(pulse(5.58));
            p.body[1] += (t * 1.8).sin() * 0.11;
            p.head[1] += (t * 1.8 - 0.22).sin() * 0.036;
        }
        if idle && self.hair_follow {
            let strength = if self.hair_strength.is_finite() {
                self.hair_strength.clamp(0., 1.)
            } else {
                0.7
            };
            if self.idle {
                p.hair[0] +=
                    ((t * 1.38 - 0.25).sin() * 0.045 + (t * 2.17).sin() * 0.018) * strength;
                p.hair[1] += (t * 1.56).sin() * 0.018 * strength;
            }
            // Different time taps approximate an underdamped spring: delayed
            // drag, opposite rebound, then a smaller residual as it settles.
            // No simulation state; the result matches on seek and export.
            if !self.keys.is_empty() {
                let local = t - self.offset_sec;
                let [a, b, c, d] = [0., 0.10, 0.24, 0.43].map(|dt| self.sample(local - dt, false));
                for i in 0..2 {
                    let driver = |q: Pose| {
                        q.head[i] + q.body[i] * 0.30 + if i == 0 { q.tilt * 0.35 } else { 0. }
                    };
                    let lag = (driver(b) - driver(a)) * 0.95 - (driver(c) - driver(b)) * 0.42
                        + (driver(d) - driver(c)) * 0.14;
                    p.hair[i] += lag.clamp(-0.65, 0.65) * strength;
                }
            }
        }
        p.bounded()
    }
    pub fn put(&mut self, local_time: f32, pose: Pose) -> Result<(), String> {
        let time = local_time + self.offset_sec;
        if !local_time.is_finite() || local_time < 0. || !time.is_finite() || !pose.valid() {
            return Err("Invalid portrait pose or time".into());
        }
        let existing = self
            .keys
            .iter()
            .position(|k| (k.time - time).abs() < 0.0001);
        if let Some(i) = existing {
            self.keys[i].pose = pose;
            return Ok(());
        }
        if self.keys.len() >= 4096 {
            return Err("Portrait key limit exceeded".into());
        }
        let i = self.keys.partition_point(|k| k.time < time);
        self.keys.insert(i, PoseKey { time, pose });
        Ok(())
    }
    pub fn motion(&mut self, name: &str, start: f32, end: f32) -> Result<usize, String> {
        if !start.is_finite()
            || !end.is_finite()
            || start < 0.
            || end - start < 0.1
            || end - start > 60.
        {
            return Err("Motion duration must be 0.1–60 seconds".into());
        }
        let first = start + self.offset_sec;
        let last = end + self.offset_sec;
        if self
            .keys
            .iter()
            .any(|k| k.time >= first - 0.0001 && k.time <= last + 0.0001)
            || self.keys.iter().any(|k| k.time < first) && self.keys.iter().any(|k| k.time > last)
        {
            return Err("Choose a new interval before or after existing portrait keys".into());
        }
        let base = self.sample(start, false);
        let values: Vec<Pose> = match name {
            "yes" => vec![
                base,
                Pose {
                    head: [base.head[0], 0.85],
                    tilt: 0.22,
                    ..base
                },
                base,
                Pose {
                    head: [base.head[0], 0.65],
                    ..base
                },
                base,
            ],
            "no" => vec![
                base,
                Pose {
                    head: [-0.85, 0.],
                    tilt: -0.4,
                    gaze: [0.35, 0.],
                    ..base
                },
                Pose {
                    head: [0.85, 0.],
                    tilt: 0.4,
                    gaze: [-0.35, 0.],
                    ..base
                },
                base,
            ],
            "talk" => [0., 0.8, -0.7, 0.4, -0.4, 0.95, 0.15, -0.65, 0.65, 0.]
                .into_iter()
                .map(|v| Pose {
                    mouth: [v * 0.25, -v],
                    ..base
                })
                .collect(),
            "look-around" => vec![
                base,
                Pose {
                    gaze: [-0.9, -0.5],
                    head: [-0.25, -0.1],
                    ..base
                },
                Pose {
                    gaze: [0.9, 0.2],
                    head: [0.25, 0.1],
                    ..base
                },
                base,
            ],
            "laugh" => vec![
                base,
                Pose {
                    mouth: [0.7, -0.9],
                    blink: 0.42,
                    head: [0., -0.25],
                    body: [0., 0.55],
                    ..base
                },
                Pose {
                    mouth: [0.45, 0.2],
                    blink: 0.1,
                    body: [0., -0.2],
                    ..base
                },
                Pose {
                    mouth: [0.65, -0.9],
                    blink: 0.55,
                    body: [0., 0.6],
                    ..base
                },
                base,
            ],
            "body-sway" => vec![
                base,
                Pose {
                    body: [-0.32, 0.09],
                    ..base
                },
                Pose {
                    body: [0.32, -0.06],
                    ..base
                },
                base,
            ],
            "sway" => vec![
                base,
                Pose {
                    head: [-0.55, 0.],
                    tilt: -0.5,
                    hair: [0.75, 0.15],
                    body: [-0.35, 0.],
                    ..base
                },
                Pose {
                    head: [0.55, 0.],
                    tilt: 0.5,
                    hair: [-0.75, 0.],
                    body: [0.35, 0.],
                    ..base
                },
                base,
            ],
            "shake" => vec![
                base,
                Pose {
                    head: [0.7, 0.2],
                    hair: [-0.7, 0.],
                    ..base
                },
                Pose {
                    head: [-0.7, -0.2],
                    hair: [0.7, 0.],
                    ..base
                },
                Pose {
                    head: [0.45, 0.],
                    ..base
                },
                base,
            ],
            "dance" => vec![
                base,
                Pose {
                    head: [-0.65, -0.15],
                    tilt: -0.45,
                    body: [-0.65, -0.4],
                    hair: [0.7, 0.3],
                    ..base
                },
                Pose {
                    head: [0.6, 0.1],
                    tilt: 0.45,
                    body: [0.65, 0.45],
                    hair: [-0.7, 0.3],
                    ..base
                },
                Pose {
                    head: [-0.3, 0.1],
                    body: [-0.3, 0.4],
                    ..base
                },
                base,
            ],
            _ => return Err("Unsupported portrait motion".into()),
        };
        if self.keys.len() + values.len() > 4096 {
            return Err("Portrait key limit exceeded".into());
        }
        let n = values.len();
        for (i, p) in values.into_iter().enumerate() {
            self.put(start + (end - start) * i as f32 / (n - 1) as f32, p)?;
        }
        Ok(n)
    }
    pub fn expression(name: &str) -> Option<Pose> {
        let p = Pose::default();
        Some(match name {
            "neutral" => p,
            "happy" => Pose {
                mouth: [0.65, -0.2],
                blink: 0.12,
                ..p
            },
            "laughing" => Pose {
                mouth: [0.65, -0.85],
                blink: 0.42,
                ..p
            },
            "sad" => Pose {
                mouth: [-0.65, 0.65],
                head: [0., 0.2],
                gaze: [0., 0.35],
                ..p
            },
            "angry" => Pose {
                mouth: [-0.25, 0.5],
                blink: 0.3,
                tilt: -0.25,
                ..p
            },
            "surprised" => Pose {
                mouth: [-0.45, -0.95],
                head: [0., -0.15],
                ..p
            },
            "shy" => Pose {
                head: [-0.3, 0.12],
                gaze: [0.7, 0.4],
                blink: 0.2,
                mouth: [0.1, 0.55],
                ..p
            },
            "wink" => Pose {
                wink: 0.95,
                mouth: [0.45, 0.15],
                ..p
            },
            "sleepy" => Pose {
                blink: 0.86,
                head: [0., 0.18],
                mouth: [0., 0.65],
                ..p
            },
            "smug" => Pose {
                mouth: [0.7, 0.45],
                tilt: 0.3,
                gaze: [0.4, 0.],
                blink: 0.22,
                ..p
            },
            _ => return None,
        })
    }
}

/// Small CPU landmark suggestion, bounded to a 128² thumbnail; uses contrast
/// and a connected skin-tone region. Not a universal face detector. Manual
/// adjustment is always available and low-confidence returns generic points.
pub fn suggest(img: &image::DynamicImage) -> PortraitRig {
    const N: usize = 128;
    let a = img
        .resize_exact(N as u32, N as u32, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut m = vec![false; N * N];
    for y in 15..82 {
        for x in 15..N - 15 {
            let [r, g, b] = a.get_pixel(x as u32, y as u32).0.map(i32::from);
            m[y * N + x] =
                r > 100 && r - g > 7 && r - b > 12 && g - b < 32 && r - g < 75 && g >= b - 2;
        }
    }
    // Two passes of small closing to bridge lips/eyes while preserving edges.
    for dilate in [true, true, false, false] {
        let old = m.clone();
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                let vals = [
                    old[y * N + x],
                    old[y * N + x - 1],
                    old[y * N + x + 1],
                    old[(y - 1) * N + x],
                    old[(y + 1) * N + x],
                ];
                m[y * N + x] = if dilate {
                    vals.into_iter().any(|v| v)
                } else {
                    vals.into_iter().all(|v| v)
                };
            }
        }
    }
    let mut best = None;
    for i in 0..m.len() {
        if !m[i] {
            continue;
        }
        m[i] = false;
        let mut stack = vec![i];
        let mut count = 0;
        let (mut x0, mut x1, mut y0, mut y1) = (N, 0, N, 0);
        while let Some(j) = stack.pop() {
            let x = j % N;
            let y = j / N;
            count += 1;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < N && ny < N && m[ny * N + nx] {
                    m[ny * N + nx] = false;
                    stack.push(ny * N + nx);
                }
            }
        }
        let w = x1 - x0;
        let h = y1 - y0;
        let c = (x0 + x1) as f32 / (2. * N as f32);
        if count >= 130 && w >= 12 && h >= 12 && w < 85 && h < 80 && (0.22..=0.78).contains(&c) {
            let score = count as f32 * (1. - (c - 0.5).abs());
            if best.is_none_or(|(s, _, _, _, _)| score > s) {
                best = Some((score, x0, x1, y0, y1))
            }
        }
    }
    let Some((_, x0, x1, y0, y1)) = best else {
        return PortraitRig::default();
    };
    let x = x0 as f32 / N as f32;
    let y = y0 as f32 / N as f32;
    let w = (x1 - x0) as f32 / N as f32;
    let h = (y1 - y0) as f32 / N as f32;
    let pt = |u: f32, v: f32| [(x + w * u).clamp(0.03, 0.97), (y + h * v).clamp(0.03, 0.97)];
    PortraitRig {
        points: [
            pt(0.5, 0.27),
            pt(0.23, 0.38),
            pt(0.78, 0.37),
            pt(0.53, 0.78),
            pt(0.74, -0.43),
            pt(0.5, 1.65),
        ],
        face_size: [w.clamp(0.08, 0.85), h.clamp(0.08, 0.85)],
        estimated: true,
        ..Default::default()
    }
}
pub fn usable(l: &Layer) -> bool {
    l.kind == LayerKind::Media
        && !l.is_group
        && l.model.is_none()
        && l.rig2d.is_none()
        && l.source.as_ref().is_some_and(|s| {
            s.starts_with("data:image/png")
                || s.starts_with("data:image/jpeg")
                || s.starts_with("data:image/webp")
        })
}
pub fn create(s: &mut EditorState, id: &str) -> Result<Option<String>, String> {
    let l = s
        .active_layers()
        .iter()
        .find(|l| l.id == id)
        .ok_or("Select a still image in the current timeline")?;
    if !usable(l) {
        return Err("Portrait rig needs an embedded PNG/JPEG/WebP still image".into());
    }
    if l.portrait.is_some() {
        return Ok(None);
    }
    let source = l.source.as_ref().unwrap();
    let (_, payload) = source.split_once(',').ok_or("Invalid embedded portrait")?;
    let img = crate::media::decode_image(&crate::media::raw(payload)?)?;
    let mut suggested = suggest(&img);
    suggested.patches = expressions::build(&img, &suggested);
    // Native duplicate creates a real independent layer and one undo snapshot.
    // Keep the original art on its own hidden track, never delete it.
    s.select_layer(Some(id.to_owned()));
    s.duplicate_selected_layers();
    let new = s
        .selected_layer
        .clone()
        .ok_or("Could not create portrait layer")?;
    if new == id {
        return Err("Could not duplicate source image".into());
    }
    let source_name = crate::state::find_layer(&s.layers, id)
        .unwrap()
        .name
        .clone();
    crate::state::find_layer_mut(&mut s.layers, id)
        .unwrap()
        .visible = false;
    let l = s.selected_mut().unwrap();
    l.name = format!("Rig · {source_name}");
    l.portrait = Some(suggested);
    l.visible = true;
    s.tab = crate::state::InspectorTab::Portrait;
    s.inspector_open = true;
    s.dirty = true;
    Ok(Some(new))
}

pub fn refresh_expressions(s: &mut EditorState, id: &str) -> Result<usize, String> {
    let layer = crate::state::find_layer(&s.layers, id).ok_or("Missing portrait layer")?;
    let source = layer.source.as_ref().ok_or("Missing portrait source")?;
    let (_, payload) = source.split_once(',').ok_or("Invalid embedded portrait")?;
    let img = crate::media::decode_image(&crate::media::raw(payload)?)?;
    let rig = layer.portrait.as_ref().ok_or("Missing portrait rig")?;
    let patches = expressions::build(&img, rig);
    let n = patches.len();
    crate::state::find_layer_mut(&mut s.layers, id)
        .unwrap()
        .portrait
        .as_mut()
        .unwrap()
        .patches = patches;
    s.dirty = true;
    Ok(n)
}
fn point(v: [f32; 2]) -> Vec2 {
    egui::vec2(v[0].clamp(0., 1.), v[1].clamp(0., 1.))
}
fn soft(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn weight(p: Vec2, c: Vec2, r: Vec2) -> f32 {
    soft(1. - ((p - c) / r.max(Vec2::splat(0.01))).length())
}
fn edge(p: Vec2) -> f32 {
    soft((p.x.min(1. - p.x) / 0.055).clamp(0., 1.))
        * soft((p.y.min(1. - p.y) / 0.055).clamp(0., 1.))
}
fn scale_local(p: Vec2, c: Vec2, r: Vec2, scale: f32, axis: usize) -> Vec2 {
    // Monotonic piecewise inverse mapping: center compresses/expands, support edges fixed.
    let v = p - c;
    let (a, b) = if axis == 1 { (v.y, v.x) } else { (v.x, v.y) };
    let (ra, rb) = if axis == 1 { (r.y, r.x) } else { (r.x, r.y) };
    if a.abs() >= ra || b.abs() >= rb {
        return p;
    }
    let amount = soft((rb - b.abs()) / (rb * 0.42).max(0.001));
    let inner = ra * 0.42;
    let target = (inner * (1. + (scale - 1.) * amount)).clamp(ra * 0.045, ra * 0.86);
    let abs = a.abs();
    let q = if abs <= target {
        abs * inner / target
    } else {
        inner + (abs - target) * (ra - inner) / (ra - target)
    };
    let delta = q * a.signum() - a;
    if axis == 1 {
        p + egui::vec2(0., delta)
    } else {
        p + egui::vec2(delta, 0.)
    }
}
pub fn deform(r: &PortraitRig, p: Vec2, pose: Pose) -> Vec2 {
    let pts = r.points.map(point);
    let f = point(r.face_size).clamp(Vec2::splat(0.08), Vec2::splat(0.85));
    let pose = pose.bounded();
    let mut q = p;
    let head_radius = egui::vec2(f.x * 1.35, f.y * 1.7);
    let hw = weight(q, pts[0], head_radius) * edge(p);
    let rot = -pose.tilt * 0.19 * hw;
    let (sn, cs) = rot.sin_cos();
    let d = q - pts[0];
    q = pts[0] + egui::vec2(d.x * cs - d.y * sn, d.x * sn + d.y * cs)
        - egui::vec2(pose.head[0] * f.x * 0.23, pose.head[1] * f.y * 0.22) * hw;
    // Root controls are anchored to the scalp; loose side sections carry the
    // motion. The front face is protected, and tips flex more than roots.
    let crown = weight(q, pts[4], egui::vec2(f.x * 1.32, f.y * 0.91));
    let left = weight(
        q,
        pts[0] + egui::vec2(-f.x * 0.64, f.y * 0.24),
        egui::vec2(f.x * 0.65, f.y * 1.25),
    );
    let right = weight(
        q,
        pts[0] + egui::vec2(f.x * 0.68, f.y * 0.32),
        egui::vec2(f.x * 0.76, f.y * 1.42),
    );
    let face_protect = 1.
        - weight(
            q,
            pts[0] + egui::vec2(0., f.y * 0.20),
            egui::vec2(f.x * 0.55, f.y * 0.76),
        );
    let root_distance = soft((q - pts[4]).length() / (f.y * 0.82));
    let hair_w =
        (crown * 0.48 + left.max(right) * 0.86).min(1.) * face_protect * root_distance * edge(p);
    q -= egui::vec2(pose.hair[0] * f.x * 0.14, pose.hair[1] * f.y * 0.12) * hair_w;
    let neck_fade = soft((p.y - pts[3].y - f.y * 0.12) / (f.y * 0.42));
    let body_w = weight(q, pts[5], egui::vec2(f.x * 1.9, f.y * 1.45)) * edge(p) * neck_fade;
    q -= egui::vec2(pose.body[0] * f.x * 0.13, pose.body[1] * f.y * 0.13) * body_w;
    for (i, c) in [pts[1], pts[2]].into_iter().enumerate() {
        let refine = r.refined_expression && r.patches.iter().any(|p| p.feature as usize == i);
        let close = expressions::eye_amount(pose, i);
        let compression = if refine {
            1. - 0.63 * close * (1. - expressions::blend_amount(pose, i) * 0.65)
        } else {
            1. - 0.82 * close
        };
        let w = weight(q, c, egui::vec2(f.x * 0.19, f.y * 0.17));
        q -= egui::vec2(pose.gaze[0] * f.x * 0.055, pose.gaze[1] * f.y * 0.05) * w;
        q = scale_local(q, c, egui::vec2(f.x * 0.27, f.y * 0.24), compression, 1);
    }
    q = scale_local(
        q,
        pts[3],
        egui::vec2(f.x * 0.25, f.y * 0.24),
        1. + pose.mouth[0] * 0.62,
        0,
    );
    q = scale_local(
        q,
        pts[3],
        egui::vec2(f.x * 0.30, f.y * 0.29),
        1. - pose.mouth[1]
            * if r.refined_expression
                && r.patches.iter().any(|p| p.feature == 2)
                && pose.mouth[1] > 0.
            {
                0.62 * (1. - expressions::blend_amount(pose, 2) * 0.45)
            } else {
                0.82
            },
        1,
    );
    q = (p + (q - p) * region_weight(&r.motion_region, p)).clamp(Vec2::ZERO, Vec2::splat(1.));
    q
}
fn region_weight(outline: &[[f32; 2]], p: Vec2) -> f32 {
    if !(3..=48).contains(&outline.len()) {
        return 1.;
    }
    let mut inside = false;
    let mut distance = f32::INFINITY;
    for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        let (a, b) = (point(*a), point(*b));
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        let d = b - a;
        let t = ((p - a).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.);
        distance = distance.min((p - a - d * t).length());
    }
    // Feather *inside* the outlined subject only to pin the background.
    if inside {
        soft(distance / 0.035)
    } else {
        0.
    }
}
pub fn mesh(
    r: &PortraitRig,
    texture: egui::TextureId,
    center: Pos2,
    size: Vec2,
    rotation: f32,
    uv: Rect,
    opacity: f32,
    t: f32,
) -> egui::Mesh {
    let pose = r.sample(t, true);
    let mut m = egui::Mesh::with_texture(texture);
    // A fixed output grid with inverse UV deformation cannot tear or fold
    // the triangle positions. Include denser grid lines near facial landmarks.
    let axis = |i: usize| {
        let mut v = (0..=44).map(|n| n as f32 / 44.).collect::<Vec<_>>();
        for p in r.points.iter().skip(1).take(3) {
            for j in -6..=6 {
                v.push((p[i] + j as f32 * 0.0045).clamp(0., 1.));
            }
        }
        // Keep the mesh bounded: outline edges add only a few critical lines.
        // The fixed base grid and smooth inner feather protect the backdrop.
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.00001);
        v
    };
    let xs = axis(0);
    let ys = axis(1);
    let (sn, cs) = rotation.to_radians().sin_cos();
    let tint = Color32::from_white_alpha((opacity.clamp(0., 1.) * 255.).round() as u8);
    for &y in &ys {
        for &x in &xs {
            let u = uv.min.to_vec2() + egui::vec2(x, y) * uv.size();
            let d = deform(r, u, pose);
            let l = (egui::vec2(x, y) - Vec2::splat(0.5)) * size;
            m.vertices.push(egui::epaint::Vertex {
                pos: center + egui::vec2(l.x * cs - l.y * sn, l.x * sn + l.y * cs),
                uv: d.to_pos2(),
                color: tint,
            });
        }
    }
    let n = xs.len() as u32;
    for y in 0..ys.len() as u32 - 1 {
        for x in 0..n - 1 {
            let a = y * n + x;
            m.add_triangle(a, a + 1, a + n + 1);
            m.add_triangle(a, a + n + 1, a + n);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portrait_body_only_pins_background_and_face() {
        let mut r = PortraitRig::default();
        r.idle = false;
        r.set_motion_region(vec![[0.15, 0.58], [0.85, 0.58], [0.95, 0.98], [0.05, 0.98]])
            .unwrap();
        let body = Pose {
            body: [0.8, 0.2],
            ..Default::default()
        };
        for p in [
            egui::vec2(0.5, 0.32),
            egui::vec2(0.04, 0.80),
            egui::vec2(0.9, 0.20),
        ] {
            assert_eq!(deform(&r, p, body), p);
        }
        let p = egui::vec2(0.5, 0.75);
        assert!((deform(&r, p, body) - p).length() > 0.015);
        assert!(r.set_motion_region(vec![[0., 0.], [0.1, 0.1]]).is_err());
        r.motion("body-sway", 0., 2.).unwrap();
        for key in &r.keys {
            assert_eq!(key.pose.head, [0., 0.]);
            assert_eq!(key.pose.mouth, [0., 0.]);
        }
    }

    #[test]
    fn portrait_hair_follow_is_delayed_and_seek_deterministic() {
        let mut r = PortraitRig::default();
        r.idle = false;
        r.put(0., Pose::default()).unwrap();
        r.put(
            0.35,
            Pose {
                head: [0.85, 0.],
                ..Default::default()
            },
        )
        .unwrap();
        r.put(
            0.70,
            Pose {
                head: [0.85, 0.],
                ..Default::default()
            },
        )
        .unwrap();
        r.put(1.05, Pose::default()).unwrap();
        let during = r.sample(0.28, true);
        assert!(during.hair[0].abs() > 0.03);
        assert_eq!(r.sample(0.28, true), during);
        assert!(r.sample(1.7, true).hair[0].abs() < 0.001);
        r.hair_follow = false;
        assert_eq!(r.sample(0.28, true).hair, [0., 0.]);
    }

    #[test]
    fn portrait_mesh_neutral_and_motion_are_bounded() {
        let mut r = PortraitRig::default();
        r.idle = false;
        for i in 0..=100 {
            for j in 0..=100 {
                let p = egui::vec2(i as f32 / 100., j as f32 / 100.);
                assert!((deform(&r, p, Pose::default()) - p).length() < 1e-5);
                let v = deform(
                    &r,
                    p,
                    Pose {
                        head: [1., -1.],
                        tilt: 1.,
                        blink: 1.,
                        wink: -1.,
                        gaze: [-1., 1.],
                        mouth: [1., -1.],
                        hair: [1., 1.],
                        body: [-1., -1.],
                    },
                );
                assert!(v.is_finite() && v.min_elem() >= 0. && v.max_elem() <= 1.);
            }
        }
        assert!(
            (deform(
                &r,
                egui::vec2(0.5, 0.32),
                Pose {
                    head: [1., 0.],
                    ..Default::default()
                }
            ) - egui::vec2(0.5, 0.32))
            .length()
                > 0.015
        );
        let m = mesh(
            &r,
            egui::TextureId::Managed(0),
            Pos2::new(200., 200.),
            Vec2::splat(200.),
            0.,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            1.,
            0.,
        );
        assert!(m.is_valid() && m.vertices.len() < 10000);
    }
    #[test]
    fn portrait_timing_offset_keeps_split_motion_and_wink() {
        let mut r = PortraitRig::default();
        r.idle = false;
        r.put(0., Pose::default()).unwrap();
        r.put(
            1.,
            Pose {
                head: [0.8, 0.],
                wink: 0.9,
                ..Default::default()
            },
        )
        .unwrap();
        r.put(2., Pose::default()).unwrap();
        let mut split = r.clone();
        split.offset_sec = 0.7;
        for t in [0., 0.1, 0.3, 0.5, 1.1] {
            assert_eq!(split.sample(t, false), r.sample(t + 0.7, false));
        }
        assert!(
            split.motion("sway", 0.1, 0.2).is_err(),
            "reject bracketed authored motion"
        );
        assert_eq!(split.motion("sway", 1.5, 2.5).unwrap(), 4);
        assert_eq!(split.sample(0.3, false), r.sample(1., false));
        assert_eq!(PortraitRig::expression("wink").unwrap().wink, 0.95);
    }
}
