//! Low resolution source-time motion analysis. Camera motion is a consensus
//! of independent block matches. The selected patch stays tied to the first
//! source frame, so successive searches cannot gradually learn the background.
use super::{device::Decoder, Input};
use eframe::egui::{vec2, Color32, ColorImage, Context, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Config {
    pub level: u8,
    pub zoom: f32,
    pub position: [f32; 2],
    pub smoothing: f32,
}

#[derive(Clone, Copy)]
struct Pose {
    // Relative to frame center, measured in analysis pixels.
    shift: Vec2,
    angle: f32,
    scale: f32,
}
impl Pose {
    const IDENTITY: Self = Self {
        shift: Vec2::ZERO,
        angle: 0.,
        scale: 1.,
    };

    fn interpolate(self, other: Self, t: f32) -> Self {
        Self {
            shift: self.shift + (other.shift - self.shift) * t,
            angle: self.angle + (other.angle - self.angle) * t,
            scale: self.scale + (other.scale - self.scale) * t,
        }
    }
}

pub(super) struct Track {
    path: Vec<Pose>,
    first: u64,
    fps: f64,
    size: Vec2,
    face: bool,
    crop: [f32; 3],
}

struct Gray {
    stride: usize,
    height: usize,
    luma: Vec<u8>,
}

impl Gray {
    fn new(image: &ColorImage) -> Self {
        Self {
            stride: image.width(),
            height: image.height(),
            luma: image
                .pixels()
                .iter()
                .map(|p| {
                    ((77 * u32::from(p.r()) + 150 * u32::from(p.g()) + 29 * u32::from(p.b())) >> 8)
                        as u8
                })
                .collect(),
        }
    }

    fn half(&self) -> Self {
        let stride = self.stride / 2;
        let height = self.height / 2;
        let mut luma = Vec::with_capacity(stride * height);
        for y in 0..height {
            for x in 0..stride {
                let i = 2 * (y * self.stride + x);
                let sum = |i: usize| u16::from(self.luma[i]) + u16::from(self.luma[i + 1]);
                luma.push(((sum(i) + sum(i + self.stride) + 2) / 4) as u8);
            }
        }
        Self {
            stride,
            height,
            luma,
        }
    }
}

const N: usize = 9;
struct Patch {
    pixels: [[u8; N]; N],
    contrast: u32,
}
fn offsets(radius: f32) -> [i32; N] {
    std::array::from_fn(|i| ((i as f32 - 4.) * radius * 0.25).round() as i32)
}
impl Patch {
    fn extract(image: &Gray, center: Vec2, radius: f32) -> Self {
        let axis = offsets(radius);
        let pixels = axis.map(|dy| {
            let y = (center.y as i32 + dy) as usize;
            axis.map(|dx| image.luma[y * image.stride + (center.x as i32 + dx) as usize])
        });
        let min = *pixels.iter().flatten().min().unwrap();
        let max = *pixels.iter().flatten().max().unwrap();
        Self {
            pixels,
            contrast: u32::from(max - min),
        }
    }

    // Sum of absolute differences with early rejection. The precomputed
    // offsets also allow searching a scaled patch without resizing frames.
    fn cost(&self, image: &Gray, x: i32, y: i32, axis: &[i32; N], limit: u32) -> u32 {
        let mut sum = 0;
        for (&dy, row) in axis.iter().zip(&self.pixels) {
            let start = (y + dy) as usize * image.stride;
            for (&dx, &pixel) in axis.iter().zip(row) {
                sum += u32::from(pixel.abs_diff(image.luma[start + (x + dx) as usize]));
            }
            if sum >= limit {
                break;
            }
        }
        sum
    }

    fn find(&self, image: &Gray, center: Vec2, range: i32, radius: f32) -> Option<(Vec2, u32)> {
        let axis = offsets(radius);
        let edge = axis[N - 1];
        let xmax = image.stride as i32 - 1 - edge;
        let ymax = image.height as i32 - 1 - edge;
        let x0 = center.x.round() as i32;
        let y0 = center.y.round() as i32;
        let mut best = u32::MAX;
        let mut pos = (0, 0);
        for y in (y0 - range).max(edge)..=(y0 + range).min(ymax) {
            for x in (x0 - range).max(edge)..=(x0 + range).min(xmax) {
                // Resolve ties on repetitive textures toward the prediction.
                let distance = (x - x0).abs_diff(0) + (y - y0).abs_diff(0);
                let cost = self.cost(image, x, y, &axis, best) + distance;
                if cost < best {
                    best = cost;
                    pos = (x, y);
                }
            }
        }
        if best == u32::MAX {
            return None;
        }
        let (x, y) = pos;
        let score = |x, y| self.cost(image, x, y, &axis, u32::MAX) as f32;
        let c = score(x, y);
        if c == 0. {
            return Some((vec2(x as f32, y as f32), best));
        }
        let refine = |a: f32, b: f32| ((a - b) * 0.5 / (a + b - 2. * c).max(1.)).clamp(-0.5, 0.5);
        let dx = if x > edge && x < xmax {
            refine(score(x - 1, y), score(x + 1, y))
        } else {
            0.
        };
        let dy = if y > edge && y < ymax {
            refine(score(x, y - 1), score(x, y + 1))
        } else {
            0.
        };
        Some((vec2(x as f32 + dx, y as f32 + dy), best))
    }
}

fn rotate(p: Vec2, axis: Vec2) -> Vec2 {
    vec2(p.x * axis.x - p.y * axis.y, p.x * axis.y + p.y * axis.x)
}

fn camera(prev: &Gray, next: &Gray) -> Pose {
    let a = prev.half();
    let b = next.half();
    let center = vec2(prev.stride as f32 - 1., prev.height as f32 - 1.) * 0.5;
    let mut pairs = Vec::with_capacity(24);
    for j in 0..4 {
        for i in 0..6 {
            let p = vec2(
                (4 + i * (a.stride - 9) / 5) as f32,
                (4 + j * (a.height - 9) / 3) as f32,
            );
            let broad = Patch::extract(&a, p, 4.);
            if broad.contrast < 12 {
                continue;
            }
            let Some((coarse, _)) = broad.find(&b, p, 6, 4.) else {
                continue;
            };
            let point = p * 2.;
            let fine = Patch::extract(prev, point, 4.);
            if fine.contrast < 12 {
                continue;
            }
            if let Some((q, error)) = fine.find(next, coarse * 2., 2, 4.) {
                if error < (N * N) as u32 * (8 + fine.contrast / 6) {
                    pairs.push((point - center, q - center));
                }
            }
        }
    }
    fit_camera(&pairs)
}

// Examine every well-spaced pair. Agreement across the frame rejects
// independently moving foreground objects and isolated bad matches.
fn fit_camera(pairs: &[(Vec2, Vec2)]) -> Pose {
    let mut best = 0;
    let mut axis = Vec2::X;
    let mut shift = Vec2::ZERO;
    for (i, &(p, q)) in pairs.iter().enumerate() {
        for &(r, s) in &pairs[..i] {
            let u = p - r;
            let v = q - s;
            if u.length_sq() < 144. || (u.length() - v.length()).abs() > 3. {
                continue;
            }
            let dir = vec2(u.dot(v), u.x * v.y - u.y * v.x).normalized();
            if dir.x < 0.94 {
                continue;
            }
            let delta = (q + s - rotate(p + r, dir)) * 0.5;
            let votes = pairs
                .iter()
                .filter(|&&(x, y)| (rotate(x, dir) + delta - y).length_sq() < 2.25)
                .count();
            if votes > best {
                best = votes;
                axis = dir;
                shift = delta;
            }
        }
    }
    if best < 3 || best * 3 < pairs.len() {
        return Pose::IDENTITY;
    }
    // Orthogonal least-squares fit on the winning consensus.
    let inliers = || {
        pairs
            .iter()
            .copied()
            .filter(|&(p, q)| (rotate(p, axis) + shift - q).length_sq() < 2.25)
    };
    let mut from = Vec2::ZERO;
    let mut to = Vec2::ZERO;
    for (p, q) in inliers() {
        from += p;
        to += q;
    }
    from /= best as f32;
    to /= best as f32;
    let mut sum = Vec2::ZERO;
    for (p, q) in inliers() {
        let u = p - from;
        let v = q - to;
        sum += vec2(u.dot(v), u.x * v.y - u.y * v.x);
    }
    let angle = sum.angle();
    Pose {
        shift: to - rotate(from, Vec2::angled(angle)),
        angle,
        scale: 1.,
    }
}

struct Target {
    reference: Patch,
    radius: f32,
    point: Vec2,
    anchor: Vec2,
    scale: f32,
}
impl Target {
    fn pick(frame: &Gray, size: Vec2, uv: [f32; 2]) -> Self {
        let radius = (size.min_elem() * 0.1).round().clamp(4., 16.);
        let selected = Vec2::from(uv) * size - Vec2::splat(0.5);
        let point = selected
            .round()
            .max(Vec2::splat(radius))
            .min(size - Vec2::splat(radius + 1.));
        Self {
            reference: Patch::extract(frame, point, radius),
            radius,
            point,
            anchor: selected - point,
            scale: 1.,
        }
    }
    fn follow(&mut self, frame: &Gray) {
        if self.reference.contrast < 10 {
            return;
        }
        let mut best = u32::MAX;
        let mut next = (self.point, self.scale);
        let range = (self.radius as i32 + 3).min(18);
        for step in [0_i32, -1, 1, -2, 2] {
            let scale = (self.scale + step as f32 * 0.1).clamp(0.5, 2.);
            let Some((p, cost)) =
                self.reference
                    .find(frame, self.point, range, self.radius * scale)
            else {
                continue;
            };
            let penalty = step.unsigned_abs() * 32;
            if cost + penalty < best {
                best = cost + penalty;
                next = (p, scale);
            }
        }
        // Keep the last reliable position over temporary occlusions.
        if best < (N * N) as u32 * (8 + self.reference.contrast / 5) {
            (self.point, self.scale) = next;
        }
    }
    fn pose(&self, size: Vec2) -> Pose {
        Pose {
            shift: self.point + self.anchor * self.scale - (size - Vec2::splat(1.)) * 0.5,
            angle: 0.,
            scale: self.scale,
        }
    }
}

pub(super) fn analyze(
    src: &Input,
    start: f64,
    end: f64,
    target: Option<[f32; 2]>,
    cancel: &AtomicBool,
) -> Result<Track, String> {
    if !(start.is_finite()
        && end.is_finite()
        && start >= 0.
        && end > start
        && src.fps.is_finite()
        && src.fps > 0.)
    {
        return Err("Invalid motion analysis interval".into());
    }
    if target.is_some_and(|p| p.iter().any(|v| !(0.0..=1.0).contains(v))) {
        return Err("Choose a target inside the source frame".into());
    }
    let ratio = (192. / f64::from(src.size[0].max(src.size[1]))).min(1.);
    let dimensions = src.size.map(|v| (f64::from(v) * ratio).round() as u32);
    if dimensions.iter().any(|&v| v < 20) {
        return Err("Video is too narrow for motion analysis".into());
    }
    let fps = src.fps.min(30.).min(3600. / (end - start));
    let first = (start * fps + 0.0001).floor() as u64;
    let last = ((end * fps - 0.0001).ceil() as u64).max(first.saturating_add(1));
    let input = Input {
        size: dimensions,
        fps,
        uri: src.uri.clone(),
        gif_playback: Default::default(),
    };
    let size = vec2(dimensions[0] as f32, dimensions[1] as f32);
    let mut track = Track {
        path: Vec::new(),
        first,
        fps,
        size,
        face: target.is_some(),
        crop: [1.; 3],
    };
    let mut previous = None;
    let mut pose = Pose::IDENTITY;
    let mut picked: Option<Target> = None;
    if cancel.load(Ordering::Relaxed) {
        return Err("Motion analysis canceled".into());
    }
    let mut decoder = Decoder::new(&input, &Context::default(), true)?;
    for i in first..last.min(first.saturating_add(3601)) {
        if cancel.load(Ordering::Relaxed) {
            return Err("Motion analysis canceled".into());
        }
        let image = decoder
            .frame_at(i as f64 / fps, fps, false, 1.)?
            .ok_or("Missing motion analysis frame")?;
        let frame = Gray::new(&image);
        if let Some(uv) = target {
            if let Some(patch) = &mut picked {
                patch.follow(&frame);
            }
            let patch = picked.get_or_insert_with(|| Target::pick(&frame, size, uv));
            pose = patch.pose(size);
        } else {
            if let Some(prev) = &previous {
                let delta = camera(prev, &frame);
                pose.shift = rotate(pose.shift, Vec2::angled(delta.angle)) + delta.shift;
                pose.angle += delta.angle;
            }
            previous = Some(frame);
        }
        track.path.push(pose);
    }
    if track.path.is_empty() {
        return Err("Motion analysis found no frames".into());
    }
    if !track.face {
        track.measure_crop();
    }
    Ok(track)
}

impl Track {
    // Symmetric windows smooth an entire source trajectory independently of
    // playback direction. The integer samples on both sides share the same
    // timestamps as the decoder.
    fn smooth(&self, index: usize, width: f32) -> Pose {
        let radius = (width * self.fps as f32).round() as usize;
        if radius == 0 {
            return self.path[index];
        }
        let mut total = 0.;
        let mut pose = Pose::IDENTITY;
        for j in index.saturating_sub(radius)..=(index + radius).min(self.path.len() - 1) {
            let weight = (radius + 1 - index.abs_diff(j)) as f32;
            total += weight;
            pose = pose.interpolate(self.path[j], weight / total);
        }
        pose
    }

    // Inverse rigid transform from the smoothed camera into the input.
    fn correction(&self, index: usize, level: usize) -> Pose {
        let raw = self.path[index];
        let desired = raw.interpolate(
            self.smooth(index, [0.15, 0.32, 0.55][level]),
            [0.55, 0.8, 1.][level],
        );
        let angle = raw.angle - desired.angle;
        Pose {
            shift: raw.shift - rotate(desired.shift, Vec2::angled(angle)),
            angle,
            scale: 1.,
        }
    }

    // A single crop for each level avoids pulsing as the camera shakes.
    fn measure_crop(&mut self) {
        for level in 0..3 {
            for i in 0..self.path.len() {
                let correction = self.correction(i, level);
                let a = Vec2::angled(correction.angle).abs();
                let bounds = self.size * a.x + vec2(self.size.y, self.size.x) * a.y;
                let safe = (self.size - correction.shift.abs() * 2.).max(Vec2::splat(1.));
                self.crop[level] = self.crop[level].max((bounds / safe).max_elem().min(1.4));
            }
        }
    }

    pub(super) fn apply(&self, frame: &mut ColorImage, seconds: f64, params: Config) {
        if (!self.face && params.level == 0) || frame.width() == 0 || frame.height() == 0 {
            return;
        }
        let time = (seconds * self.fps - self.first as f64).clamp(0., (self.path.len() - 1) as f64);
        let i = time as usize;
        let j = (i + 1).min(self.path.len() - 1);
        let t = time.fract() as f32;
        let size = vec2(frame.width() as f32, frame.height() as f32);
        let center = (size - Vec2::splat(1.)) * 0.5;
        let (pose, anchor, zoom) = if self.face {
            let width = params.smoothing.clamp(0., 1.) * 0.4;
            let pose = self.smooth(i, width).interpolate(self.smooth(j, width), t);
            let anchor = Vec2::from(params.position) * size - Vec2::splat(0.5);
            (pose, anchor, params.zoom.clamp(0.1, 10.) / pose.scale)
        } else {
            let level = (params.level.min(3) - 1) as usize;
            let pose = self
                .correction(i, level)
                .interpolate(self.correction(j, level), t);
            (pose, center, self.crop[level])
        };
        let origin = center + pose.shift * size / self.size;
        if origin == anchor && pose.angle == 0. && zoom == 1. {
            return;
        }
        let step = Vec2::angled(pose.angle) / zoom;
        let limit = size - Vec2::splat(1.);
        let stride = frame.width();
        let mut out = ColorImage::filled(frame.resolution(), Color32::TRANSPARENT);
        let pixels = frame.pixels();
        for (y, row) in out.pixels_mut().chunks_exact_mut(stride).enumerate() {
            let left = origin + rotate(vec2(-anchor.x, y as f32 - anchor.y), step);
            for (x, pixel) in row.iter_mut().enumerate() {
                let p = left + step * x as f32;
                if self.face && (p.min_elem() < -0.5 || (p - limit).max_elem() > 0.5) {
                    continue;
                }
                let q = p.max(Vec2::ZERO).min(limit);
                let x = q.x as usize;
                let y = q.y as usize;
                let x1 = (x + 1).min(stride - 1);
                let y1 = (y + 1).min(frame.height() - 1);
                let lerp = |j: usize| {
                    pixels[j * stride + x].lerp_to_gamma(pixels[j * stride + x1], q.x.fract())
                };
                *pixel = lerp(y).lerp_to_gamma(lerp(y1), q.y.fract());
            }
        }
        *frame = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    // Pass the fixtures through the same streaming decoder as a real clip.
    fn clip(frames: &[ColorImage]) -> Input {
        let mut bytes = Vec::new();
        {
            let palette: Vec<_> = (0..=255u8).flat_map(|n| [n; 3]).collect();
            let mut writer = gif::Encoder::new(&mut bytes, 128, 96, &palette).unwrap();
            for image in frames {
                writer
                    .write_frame(&gif::Frame {
                        width: 128,
                        height: 96,
                        delay: 10,
                        buffer: std::borrow::Cow::Owned(
                            image.pixels().iter().map(|p| p.r()).collect(),
                        ),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        Input {
            size: [128, 96],
            fps: 10.,
            uri: format!("data:image/gif;base64,{}", STANDARD.encode(bytes)).into(),
            gif_playback: Default::default(),
        }
    }

    fn scene(dx: i32, patch: bool, angle: f32) -> ColorImage {
        let mut img = ColorImage::filled([128, 96], Color32::BLACK);
        let (s, c) = angle.sin_cos();
        for (i, pixel) in img.pixels_mut().iter_mut().enumerate() {
            let x = (i % 128) as f32 - 63.5 - dx as f32;
            let y = (i / 128) as f32 - 47.5;
            let u = (63.5 + c * x + s * y).round() as i32;
            let v = (47.5 - s * x + c * y).round() as i32;
            let value = if (u - 64).abs() <= 2 && (v - 48).abs() <= 2 {
                255
            } else if patch && ((u - 64).abs() > 10 || (v - 48).abs() > 10) {
                25
            } else {
                let a = u.div_euclid(4);
                let b = v.div_euclid(4);
                (20 + (a * 109 + b * 37 + a * b * 29).rem_euclid(147)) as u8
            };
            *pixel = Color32::from_gray(value);
        }
        img
    }

    fn marker(image: &ColorImage) -> f32 {
        let mut count = 0.;
        let mut total = 0.;
        for (i, pixel) in image.pixels().iter().enumerate() {
            if pixel.r() > 200 {
                count += 1.;
                total += (i % image.width()) as f32;
            }
        }
        assert!(count >= 9.);
        total / count
    }

    const SETTINGS: Config = Config {
        level: 3,
        zoom: 1.,
        position: [64.5 / 128., 48.5 / 96.],
        smoothing: 0.,
    };
    #[test]
    fn local_stabilizer() {
        let frames = [0, 4, -4, 4, -4, 4, 0].map(|dx| scene(dx, false, 0.));
        let input = clip(&frames);
        let analysis = analyze(&input, 0., 0.7, None, &AtomicBool::new(false)).unwrap();
        assert_eq!(analysis.path.len(), 7);
        let displacement = |level| {
            let mut a = frames[2].clone();
            let mut b = frames[3].clone();
            let params = Config { level, ..SETTINGS };
            analysis.apply(&mut b, 0.3, params);
            analysis.apply(&mut a, 0.2, params);
            assert!(a.pixels().iter().all(|p| p.a() == 255));
            (marker(&a) - marker(&b)).abs()
        };
        assert_eq!(displacement(0), 8.);
        assert!(displacement(1) < 8.);
        assert!(displacement(3) < 2.);
        let turn = 4_f32.to_radians();
        let rotated = scene(2, false, turn);
        let motion = camera(&Gray::new(&frames[0]), &Gray::new(&rotated));
        assert!(
            (motion.angle - turn).abs() < 0.025,
            "angle {}",
            motion.angle
        );
        assert!(
            (motion.shift - vec2(2., 0.)).length() < 1.25,
            "shift {:?}",
            motion.shift
        );
        assert!(analyze(&input, 0., 0.7, None, &AtomicBool::new(true)).is_err());
    }

    #[test]
    fn local_facetrack() {
        let frames = [-28, -20, -12, -4, 4, 12].map(|dx| scene(dx, true, 0.));
        let input = clip(&frames);
        let point = [44.5 / 128., 48.5 / 96.];
        let analysis = analyze(&input, 0.1, 0.6, Some(point), &AtomicBool::new(false)).unwrap();
        let render = |i: usize, settings| {
            let mut image = frames[i].clone();
            analysis.apply(&mut image, i as f64 * 0.1, settings);
            image
        };
        let end = render(5, SETTINGS);
        for i in [1, 4, 2, 3, 5] {
            assert!((marker(&render(i, SETTINGS)) - 64.).abs() < 0.6);
        }
        assert_eq!(end, render(5, SETTINGS));
        let reframed = render(
            5,
            Config {
                position: point,
                zoom: 2.,
                ..SETTINGS
            },
        );
        assert!((marker(&reframed) - 44.).abs() < 0.6);
        let coverage = |image: &ColorImage| image.pixels().iter().filter(|p| p.r() > 200).count();
        assert!(coverage(&reframed) > coverage(&end) * 2);
        let soft = render(
            5,
            Config {
                smoothing: 1.,
                ..SETTINGS
            },
        );
        assert!(marker(&soft) > marker(&end) + 2.);
    }
}
