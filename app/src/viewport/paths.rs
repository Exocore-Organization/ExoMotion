//! Transient path geometry. Arc lengths and offsets are in composition pixels.
use super::{egui, fx, Layer, LayerKind, Pos2, Rect, Vec2};
use crate::vector::{Contour, Path};

pub(crate) struct Guide {
    points: Vec<Vec2>,
    distances: Vec<f32>,
    closed: bool,
}

impl Guide {
    pub(crate) fn new(mut points: Vec<Vec2>, closed: bool) -> Option<Self> {
        points.dedup();
        if points.len() < 2 {
            return None;
        }
        if closed && points.first() != points.last() {
            points.push(points[0]);
        }
        let mut distances = Vec::with_capacity(points.len());
        distances.push(0.);
        for edge in points.windows(2) {
            distances.push(distances.last().unwrap() + (edge[1] - edge[0]).length());
        }
        if !distances.last().is_some_and(|v| v.is_finite() && *v > 1e-5) {
            return None;
        }
        Some(Self {
            points,
            distances,
            closed,
        })
    }

    pub(crate) fn length(&self) -> f32 {
        *self.distances.last().unwrap()
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    /// Use the outgoing tangent at corners and the incoming one at an open end.
    pub(crate) fn sample(&self, t: f32) -> (Vec2, Vec2) {
        let t = if self.closed {
            t.rem_euclid(1.)
        } else {
            t.clamp(0., 1.)
        };
        let dist = t * self.length();
        let j = self
            .distances
            .partition_point(|d| *d <= dist)
            .clamp(1, self.points.len() - 1);
        let i = j - 1;
        let delta = self.points[j] - self.points[i];
        let u = (dist - self.distances[i]) / (self.distances[j] - self.distances[i]).max(1e-7);
        (self.points[i] + delta * u, delta.normalized())
    }

    fn for_layer(layer: &Layer, canvas: Vec2) -> Option<Self> {
        if layer.kind == LayerKind::Drawing {
            return layer.strokes.iter().find_map(|s| {
                let points = s.points.iter().map(|p| Vec2::from(*p) * canvas).collect();
                Self::new(points, s.points.first() == s.points.last())
            });
        }
        if !matches!(
            layer.kind,
            LayerKind::Shape | LayerKind::Media | LayerKind::Text
        ) || crate::audio::is_audio(layer)
        {
            return None;
        }
        let stage = Rect::from_min_size(Pos2::ZERO, canvas);
        if let Some(v) = &layer.vector {
            let center = super::layer_bounds(stage, layer).center();
            return v
                .outlines(Vec2::from(layer.scale).abs() * canvas)
                .into_iter()
                .find_map(|outline| {
                    let closed = outline.len() > 2;
                    let points = outline
                        .into_iter()
                        .map(|p| {
                            super::skew_point(
                                layer,
                                center,
                                super::world_point(center, p, layer.rotation),
                            )
                            .to_vec2()
                        })
                        .collect();
                    Self::new(points, closed)
                });
        }
        Self::new(
            super::layer_polygon(stage, layer)
                .into_iter()
                .map(Pos2::to_vec2)
                .collect(),
            true,
        )
    }
}

fn primitive(shape: &str, size: Vec2) -> Path {
    let points = super::shape_local_points(size, shape)
        .into_iter()
        .map(|p| (p.to_vec2() / size + Vec2::splat(0.5)).into())
        .collect();
    Path {
        keys: vec![],
        contours: vec![Contour {
            smooth: false,
            points,
        }],
    }
}

fn centroid(points: &[[f32; 2]]) -> Vec2 {
    points
        .iter()
        .fold(Vec2::ZERO, |sum, &p| sum + Vec2::from(p))
        / points.len().max(1) as f32
}

// Express the target's control points in the source layer's local frame. This
// also preserves smooth handles when the two paths have matching topology.
fn morph_target(layer: &Layer, below: &Layer, canvas: Vec2, size: Vec2) -> Option<Path> {
    let origin = Vec2::from(layer.position) * canvas;
    let [kx, ky] = [layer.skew_x, layer.skew_y].map(|deg| deg.clamp(-75., 75.).to_radians().tan());
    let determinant = 1. - kx * ky;
    if determinant.abs() < 1e-5 {
        return None;
    }
    let undo_rotation = egui::emath::Rot2::from_angle(-layer.rotation.to_radians());
    let local = |p: Vec2| -> [f32; 2] {
        let d = p - origin;
        let unskewed = Vec2::new(d.x - kx * d.y, d.y - ky * d.x) / determinant;
        (undo_rotation * unskewed / size + Vec2::splat(0.5)).into()
    };
    let mut path = if below.kind == LayerKind::Drawing {
        let contours = below
            .strokes
            .iter()
            .map(|s| Contour {
                smooth: false,
                points: s
                    .points
                    .iter()
                    .map(|&p| local(Vec2::from(p) * canvas))
                    .collect(),
            })
            .collect();
        Path {
            contours,
            keys: vec![],
        }
    } else if below.kind == LayerKind::Shape {
        let target_size = (Vec2::from(below.scale).abs() * canvas).max(Vec2::splat(0.001));
        let mut path = match &below.vector {
            Some(path) => Path {
                contours: path.contours.clone(),
                keys: vec![],
            },
            None => primitive(&below.shape, target_size),
        };
        let center = (Vec2::from(below.position) * canvas).to_pos2();
        for p in path.contours.iter_mut().flat_map(|c| &mut c.points) {
            let offset = (Vec2::from(*p) - Vec2::splat(0.5)) * target_size;
            let point = super::world_point(center, offset.to_pos2(), below.rotation);
            *p = local(super::skew_point(below, center, point).to_vec2());
        }
        path
    } else {
        return None;
    };
    path.contours.retain(|c| c.points.len() >= 2);
    (!path.contours.is_empty()).then_some(path)
}

fn morph(path: &mut Path, target: Path, size: Vec2, amount: f32) {
    if amount == 1. {
        path.contours = target.contours;
        return;
    }
    // Extra contours enter or leave at their own centroid. No pair shares a
    // target, which would cause overlapping paths to cancel under even-odd fill.
    path.contours.retain(|c| c.points.len() >= 2);
    let collapsed = |c: &Contour| Contour {
        smooth: c.smooth,
        points: vec![centroid(&c.points).into(); c.points.len()],
    };
    for c in target.contours.iter().skip(path.contours.len()) {
        path.contours.push(collapsed(c));
    }
    let mut target = target;
    for c in path.contours.iter().skip(target.contours.len()) {
        target.contours.push(collapsed(c));
    }
    let compatible =
        |a: &Contour, b: &Contour| a.smooth == b.smooth && a.points.len() == b.points.len();
    let outlines = path
        .contours
        .iter()
        .zip(&target.contours)
        .any(|(a, b)| !compatible(a, b))
        .then(|| (path.outlines(size), target.outlines(size)));
    for (i, (a, b)) in path.contours.iter_mut().zip(&target.contours).enumerate() {
        if compatible(a, b) {
            for (p, q) in a.points.iter_mut().zip(&b.points) {
                *p = egui::lerp(Vec2::from(*p)..=Vec2::from(*q), amount).into();
            }
            continue;
        }
        // Match by perimeter distance when point counts differ. Include every
        // corner from both outlines so a triangle stays sharp as it changes.
        let (from, to) = outlines.as_ref().unwrap();
        let outline = |line: &[Pos2]| Guide::new(line.iter().map(|p| p.to_vec2()).collect(), true);
        let (Some(from), Some(to)) = (outline(&from[i]), outline(&to[i])) else {
            continue;
        };
        let mut knots = Vec::new();
        for curve in [&from, &to] {
            knots.extend(
                curve.distances[..curve.distances.len() - 1]
                    .iter()
                    .map(|d| *d / curve.length()),
            );
        }
        knots.sort_unstable_by(f32::total_cmp);
        knots.dedup();
        a.points = knots
            .into_iter()
            .map(|t| {
                let p = egui::lerp(from.sample(t).0..=to.sample(t).0, amount);
                (p / size + Vec2::splat(0.5)).into()
            })
            .collect();
        a.smooth = false;
    }
}

pub(super) fn adjust(
    layer: &Layer,
    below: Option<&Layer>,
    canvas: Vec2,
    frame: f32,
) -> (Option<Layer>, Option<Guide>) {
    let mut out = None;
    let mut guide = None;
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0.)
    {
        let key = fx::key(e);
        let value = |id, d| fx::value(e, id, frame, d);
        if matches!(key, "movealongpath" | "repeatalongpath" | "textpath") {
            if key == "textpath" && value("shape", 0.).round() != 2. {
                continue;
            }
            if guide.is_none() {
                guide = below.and_then(|l| Guide::for_layer(l, canvas));
            }
            if key != "movealongpath" || guide.is_none() {
                continue;
            }
        } else if layer.kind != LayerKind::Shape
            || !matches!(key, "growparts" | "shakeparts" | "morphpath")
        {
            continue;
        }
        let progress = value("progress", 0.).clamp(0., 1.);
        let gain = e.strength.clamp(0., 1.);
        if (key == "morphpath" && (progress == 0. || below.is_none()))
            || (key == "growparts" && progress == 1.)
            || (key == "shakeparts" && value("magnitude", 10.) == 0.)
        {
            continue;
        }
        let current = out.get_or_insert_with(|| layer.clone());
        if key == "movealongpath" {
            let (pos, dir) = guide.as_ref().unwrap().sample(progress);
            let bias = Vec2::from(fx::pair(e, "offset", frame, [0.; 2]));
            let mut dst = pos + normal(dir) * value("inset", 0.) + bias;
            if value("legacyCoordinates", 0.) > 0.5 {
                dst += (Vec2::from(current.position) - Vec2::splat(0.5)) * canvas;
            }
            let old = current.pose();
            current.position = egui::lerp(Vec2::from(current.position)..=dst / canvas, gain).into();
            current.rotation += gain
                * (value("orientation", 0.)
                    + if value("rotate", 1.) > 0.5 {
                        dir.angle().to_degrees()
                    } else {
                        0.
                    });
            current.transform_contents(old, canvas.x / canvas.y.max(1.));
            continue;
        }
        let size = (Vec2::from(current.scale).abs() * canvas).max(Vec2::splat(0.001));
        let target = if key == "morphpath" {
            let Some(target) = morph_target(current, below.unwrap(), canvas, size) else {
                continue;
            };
            Some(target)
        } else {
            None
        };
        let path = current
            .vector
            .get_or_insert_with(|| primitive(&current.shape, size));
        if let Some(target) = target {
            morph(path, target, size, gain * progress);
            continue;
        }
        let n = path.contours.iter().filter(|c| c.points.len() >= 2).count();
        let depth = if n > 1 {
            value("depth", 1.).clamp(0., 32.)
        } else {
            0.
        };
        let evolution = value("evolution", 0.);
        let magnitude = value("magnitude", 10.) * gain;
        for (i, c) in path
            .contours
            .iter_mut()
            .filter(|c| c.points.len() >= 2)
            .enumerate()
        {
            if key == "growparts" {
                let center = centroid(&c.points);
                let shift = i as f32 / n.saturating_sub(1).max(1) as f32;
                let amount = (progress * (1. + depth) - shift * depth).clamp(0., 1.);
                for p in &mut c.points {
                    *p = egui::lerp(Vec2::from(*p)..=center, (1. - amount) * gain).into();
                }
            } else {
                let tick = evolution.floor() as i32;
                let t = evolution - evolution.floor();
                let noise = |axis| {
                    let a = fx::noise(i as i32, tick, axis);
                    let b = fx::noise(i as i32, tick.saturating_add(1), axis);
                    2. * (a + (b - a) * t * t * (3. - 2. * t)) - 1.
                };
                let shift = Vec2::new(noise(1), noise(2)) * magnitude / size;
                for p in &mut c.points {
                    *p = (Vec2::from(*p) + shift).into();
                }
            }
        }
    }
    (out, guide)
}

fn normal(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}

fn taper(t: f32, start: f32, end: f32, power: f32) -> f32 {
    let rise = if start > 0. { t / start } else { 1. };
    let fall = if end < 1. { (1. - t) / (1. - end) } else { 1. };
    rise.min(fall).clamp(0., 1.).powf(1. + power * 0.05)
}

pub(super) fn taper_active(layer: &Layer, frame: f32) -> bool {
    fx::active(layer, "stroketaper").is_some_and(|e| {
        fx::value(e, "start", frame, 0.) > 0. || fx::value(e, "end", frame, 1.) < 1.
    })
}

pub(super) fn tapered(
    p: &egui::Painter,
    layer: &Layer,
    points: &[Pos2],
    stroke: egui::Stroke,
    frame: f32,
) -> bool {
    let Some(e) = fx::active(layer, "stroketaper") else {
        return false;
    };
    let start = fx::value(e, "start", frame, 0.).clamp(0., 1.);
    let end = fx::value(e, "end", frame, 1.).clamp(0., 1.);
    if start == 0. && end == 1. {
        return false;
    }
    let power = fx::value(e, "squeeze", frame, 0.).clamp(0., 100.);
    let gain = e.strength.clamp(0., 1.);
    let Some(path) = Guide::new(points.iter().map(|p| p.to_vec2()).collect(), false) else {
        return false;
    };
    // Share a single pair of vertices at each bend so translucent strokes
    // don't darken at the joins. Limit the miter length on acute turns.
    let mut mesh = egui::Mesh::default();
    let mut prev = Vec2::ZERO;
    for (i, edge) in path.points.windows(2).enumerate() {
        let delta = edge[1] - edge[0];
        let side = normal(delta.normalized());
        let sum = prev + side;
        let join = if i == 0 || sum.length_sq() < 1e-6 {
            side
        } else {
            sum.normalized() / sum.normalized().dot(side).max(0.5)
        };
        prev = side;
        let lo = path.distances[i] / path.length();
        let hi = path.distances[i + 1] / path.length();
        let steps = ((hi - lo) * 48.).ceil().max(1.) as usize;
        let last = i + 2 == path.points.len();
        for j in 0..steps + usize::from(last) {
            let u = j as f32 / steps as f32;
            let t = lo + (hi - lo) * u;
            let radius = stroke.width * 0.5 * (1. - gain * (1. - taper(t, start, end, power)));
            let at = (edge[0] + delta * u).to_pos2();
            let width = if j == 0 { join } else { side } * radius;
            let v = mesh.vertices.len() as u32;
            mesh.colored_vertex(at - width, stroke.color);
            mesh.colored_vertex(at + width, stroke.color);
            if v > 0 {
                mesh.add_triangle(v - 2, v - 1, v);
                mesh.add_triangle(v, v - 1, v + 1);
            }
        }
    }
    p.add(egui::Shape::mesh(mesh));
    true
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
