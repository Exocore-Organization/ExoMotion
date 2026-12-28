//! Repeat layouts in design pixels. A single reusable layer carries sampled
//! poses to the normal drawing path. Never materialize copies in the project.
use super::{egui, fx, paths, BlendMode, Layer, Rect, Vec2};
use exomotion_shared::effect_runtime::{stage, Stage};
use exomotion_shared::project::Effect;

// The linear Repeat streams its copies without allocating a permutation.
// Keep independent budgets so a stack cannot multiply its work or starve a path.
const REPEAT_LIMIT: usize = 9_999;
const PATH_LIMIT: usize = 150;
const LAYOUT_LIMIT: usize = 64;

/// Match the renderer's local clock before converting to trimmed source time.
/// A ninth distinct sample is only a sentinel for the stream budget.
pub(crate) fn media_times(layer: &Layer, time: f32, fps: f32) -> Vec<f32> {
    let frame = (time - layer.start_sec) * fps;
    let mut result = Vec::new();
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0.)
    {
        let key = fx::key(e);
        let v = |name, fallback| fx::value(e, name, frame, fallback);
        let (delay, count) = match key {
            "echo" => (v("seconds", 0.5), v("count", 1.).min(20.)),
            "repeat" => (
                v("time", 0.) / fps.max(1.),
                v("count", 10.).min(REPEAT_LIMIT as f32),
            ),
            "repeatalongpath" => (
                v("copyDelay", 0.),
                v("count", 25.).min(PATH_LIMIT as f32) - 1.,
            ),
            "gridrepeat" | "scatterrepeat" | "linearrepeat" | "radialrepeat" => {
                (v("copyDelay", 0.), v("count", 10.).min(LAYOUT_LIMIT as f32))
            }
            _ => continue,
        };
        if delay == 0. {
            continue;
        }
        for i in 1..=count.round() as usize {
            let at = time - delay * i as f32;
            if !(layer.start_sec..layer.end_sec).contains(&at) {
                break;
            }
            let held = fx::visual_time(layer, at, fps);
            if held != time && !result.contains(&held) {
                result.push(held);
                if result.len() == 8 {
                    return result;
                }
            }
        }
    }
    result
}

pub(crate) fn media_key(id: &str, index: usize) -> String {
    format!("\0delayed:{index}:{id}")
}

pub(super) fn draw(
    layer: &Layer,
    time: f32,
    fps: f32,
    canvas: Vec2,
    guide: Option<&paths::Guide>,
    target: Option<(&egui::Painter, Rect)>,
    paint: impl Fn(&Layer, f32),
) {
    let frame = (time - layer.start_sec) * fps;
    let mut repeats = REPEAT_LIMIT;
    let mut paths = PATH_LIMIT;
    let mut layouts = LAYOUT_LIMIT;
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && stage(fx::key(e)) == Some(Stage::Instance))
    {
        let key = fx::key(e);
        if key == "echo" {
            continue;
        }
        if key == "scatterfield" {
            if layouts == 0 {
                continue;
            }
            let mode = match fx::value(e, "blending", frame, 0.).round() as i32 {
                1 => BlendMode::LinearDodge,
                2 => BlendMode::Screen,
                3 => BlendMode::Multiply,
                4 => BlendMode::Lighten,
                5 => BlendMode::Darken,
                6 => BlendMode::Overlay,
                7 => BlendMode::Difference,
                _ => BlendMode::Normal,
            };
            // Composite a complete copy (fill, strokes and filters) against
            // earlier copies only. Unrelated siblings stay outside the field.
            let count = if let Some((painter, stage)) = target.filter(|_| mode != BlendMode::Normal)
            {
                let mut scene = crate::pixel_effects::background::Scene::new(
                    painter.ctx(),
                    stage,
                    canvas.x,
                    fps,
                );
                let mut mask = scene.blank();
                let n = scatter(layer, e, frame, time, canvas, layouts, |copy, t| {
                    let mut bounds = Rect::NOTHING;
                    super::mesh_pass(
                        painter,
                        || paint(copy, t),
                        |mesh| {
                            bounds = bounds.union(scene.paint_leaf(
                                painter.ctx(),
                                copy,
                                mesh,
                                Some(&mut mask),
                            ));
                            egui::Mesh::default()
                        },
                    );
                    scene.blend_copy(&mut mask, bounds, |src, dst| {
                        super::blend_rgb(src, dst, mode)
                    });
                });
                scene.finish(painter);
                n
            } else {
                scatter(layer, e, frame, time, canvas, layouts, &paint)
            };
            layouts -= count;
            continue;
        }
        let along = key == "repeatalongpath";
        if along && guide.is_none() {
            continue;
        }
        let val = |id, d| fx::value(e, id, frame, d);
        let point = |id| Vec2::from(fx::pair(e, id, frame, [0.; 2]));
        let simple = key == "repeat";
        let budget = if simple {
            &mut repeats
        } else if along {
            &mut paths
        } else {
            &mut layouts
        };
        let count = (val("count", if along { 25. } else { 10. }).round() as usize).min(*budget);
        if count == 0 {
            continue;
        }
        *budget -= count;
        let mut copy = layer.clone();
        // Repeat stores frames. Spatial layouts store seconds.
        let delay = if simple {
            val("time", 0.) / fps.max(1.)
        } else {
            val("copyDelay", 0.)
        };
        let path_start = val("start", 0.);
        let path_span = val("end", 1.) - path_start;
        let path_phase = val("phase", 0.);
        let tangent = val("tangent", 0.) > 0.5;
        // A complete closed loop already visits its endpoint at the start.
        let looped = path_span.abs() == 1. && guide.is_some_and(paths::Guide::closed);
        let intervals = if looped {
            count
        } else {
            count.saturating_sub(1).max(1)
        };
        let opacity = val(if simple { "alpha" } else { "rangeOpacity" }, 1.);
        let scale = val(if simple { "scale" } else { "rangeScale" }, 1.);
        let angle = val(if simple { "angle" } else { "rangeRotation" }, 0.);
        let shift = point(if simple { "offset" } else { "rangePosition" });
        let size = point("position");
        let radius = val("radius", 300.);
        let sweep = val("sweep", 360.);
        let start_angle = val("angle", 0.);
        let orientation = val("orientation", 0.);
        let base_scale = val("scale", 1.);
        let columns = ((count + 1) as f32).sqrt().ceil() as usize;
        let rows = (count + 1).div_ceil(columns);
        let stagger = val("stagger", 0.);
        let seed = val("seed", 0.).to_bits();
        let scatter_seed = val("scatterSeed", 0.).to_bits();
        let evolution = val("evolution", 0.);
        let random_position = point("randomPosition");
        let random_angle = val("randomRotation", 0.);
        let random_scale = val("randomScale", 0.);
        let random_opacity = val("randomOpacity", 0.);
        let start = val("rangeStart", 0.);
        let end = val("rangeEnd", 1.);
        let phase = val("rangeOffset", 0.);
        let invert = val("invert", 0.) > 0.5;
        let shape = val("shape", 0.) as u8;
        let ease = val("easing", 0.) as u8;
        let ease_in = val("easeIn", 0.);
        let ease_out = val("easeOut", 0.);
        let overlap = 1. + val("overlap", 0.);
        let tint = fx::tint(e, "fillColor", frame, 0xff2d1ef6);
        let fill = val("fillAmount", 0.);
        let alternate = val("colorAltCopies", 0.) > 0.5;
        let mut order: [usize; PATH_LIMIT] = std::array::from_fn(|i| i);
        if !simple && val("randomOrder", 0.) > 0.5 {
            for i in (1..count).rev() {
                let j = (fx::noise(i as i32, 11, seed) * (i + 1) as f32) as usize;
                order.swap(i, j.min(i));
            }
        }
        for i in (1..=count).rev() {
            // The path layout replaces its source with the first copy.
            let index = if along { i - 1 } else { i };
            let at = time - delay * index as f32;
            if at < layer.start_sec || at >= layer.end_sec {
                continue;
            }
            copy.position = layer.position;
            copy.rotation = layer.rotation;
            copy.scale = layer.scale;
            copy.color = layer.color;
            copy.opacity = layer.opacity;
            if at != time {
                copy.sample(at, canvas.x / canvas.y.max(1.), fps);
            } else if delay != 0. {
                // The last iteration on an open or closed path is the
                // undelayed first instance, including its original geometry.
                copy.clone_from(layer);
            }
            let rand = |c| fx::noise(i as i32, c, seed) * 2. - 1.;
            let progress = i as f32 / count as f32;
            let mut position;
            let mut rotation = 0.;
            let mut factor = 1.;
            let mut alpha = 1.;
            if simple {
                position = shift * i as f32;
                rotation = angle * i as f32;
                factor = scale.powi(i as i32);
                alpha = opacity.powi(i as i32);
            } else {
                match key {
                    "repeatalongpath" => {
                        let t =
                            path_start + path_span * index as f32 / intervals as f32 + path_phase;
                        let (pos, dir) = guide.unwrap().sample(t);
                        position = pos - Vec2::from(copy.position) * canvas;
                        if tangent {
                            rotation = dir.angle().to_degrees();
                        }
                    }
                    "linearrepeat" => position = size * progress,
                    "gridrepeat" => {
                        let row = i / columns;
                        let col = i % columns;
                        position = Vec2::new(
                            size.x * col as f32 / (columns - 1) as f32 + stagger * (row % 2) as f32,
                            size.y * row as f32 / rows.saturating_sub(1).max(1) as f32,
                        );
                    }
                    "radialrepeat" => {
                        let intervals = if sweep >= 360. {
                            count
                        } else {
                            count.saturating_sub(1).max(1)
                        };
                        let a = start_angle + sweep * (i - 1) as f32 / intervals as f32;
                        position = Vec2::angled(a.to_radians()) * radius;
                        rotation = a + orientation;
                        factor = base_scale;
                    }
                    "scatterrepeat" => {
                        let tick = evolution.floor() as i32;
                        let point = |j| {
                            let a = fx::noise(i as i32, j, scatter_seed) * std::f32::consts::TAU;
                            let r = fx::noise(i as i32, j, scatter_seed ^ 0x1af3).sqrt();
                            Vec2::angled(a) * r * radius
                        };
                        let t = evolution.fract();
                        let w = t * t * (3. - 2. * t);
                        position = point(tick) * (1. - w) + point(tick.saturating_add(1)) * w;
                    }
                    _ => continue,
                }
                let t = if along && count > 1 {
                    order[i - 1] as f32 / (count - 1) as f32
                } else {
                    (order[i - 1] + 1) as f32 / count as f32
                };
                let mut x = if start == end {
                    u8::from(t >= start) as f32
                } else {
                    ((t - start) / (end - start)).clamp(0., 1.)
                };
                if phase != 0. || overlap != 1. {
                    x = (x * overlap + phase).rem_euclid(1.);
                }
                x = match shape {
                    1 => u8::from(x >= 0.5) as f32,
                    2 => x * x * (3. - 2. * x),
                    3 => 1. - (x * 2. - 1.).abs(),
                    _ => x,
                };
                x = match ease {
                    1 => x * x,
                    2 => x * (2. - x),
                    3 => x * x * (3. - 2. * x),
                    _ => x,
                };
                if ease_in != 0. {
                    x = x.powf(2f32.powf(ease_in));
                }
                if ease_out != 0. {
                    x = 1. - (1. - x).powf(2f32.powf(ease_out));
                }
                if invert {
                    x = 1. - x;
                }
                position += shift * x + random_position * Vec2::new(rand(1), rand(2));
                rotation += angle * x + random_angle * rand(3);
                factor *= (1. + x * (scale - 1.)) * (1. + rand(4) * random_scale);
                alpha *= (1. + x * (opacity - 1.)) * (1. - rand(5).abs() * random_opacity);
                if fill > 0. && (!alternate || i % 2 != 0) {
                    let w = (x * fill).min(1.);
                    for (channel, c) in copy.color.iter_mut().zip(tint) {
                        *channel = (*channel as f32 * (1. - w) + c * 255. * w).round() as u8;
                    }
                }
            }
            copy.position =
                (Vec2::from(copy.position) + position / canvas.max(Vec2::splat(1.))).into();
            copy.rotation += rotation;
            copy.scale = copy.scale.map(|s| s * factor.min(16.));
            copy.opacity = (copy.opacity * alpha * e.strength).clamp(0., 1.);
            if copy.opacity > 0. && factor > 0. {
                paint(&copy, fx::visual_time(&copy, at, fps));
            }
        }
    }
}

pub(super) fn echo(
    layer: &Layer,
    time: f32,
    fps: f32,
    canvas: Vec2,
    below: Option<&Layer>,
    behind: bool,
    paint: impl Fn(&Layer, f32),
) {
    let mut remaining = LAYOUT_LIMIT;
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && fx::key(e) == "echo")
    {
        let f = (time - layer.start_sec) * fps;
        let v = |id, d| fx::value(e, id, f, d);
        if (v("mode", 1.) > 0.5) != behind {
            continue;
        }
        let count = (v("count", 1.).round() as usize).min(20).min(remaining);
        let alpha = v("alpha", 1.).clamp(0., 1.);
        let delay = v("seconds", 0.5);
        if alpha == 0. || count == 0 {
            continue;
        }
        let mut copy = layer.clone();
        let aspect = canvas.x / canvas.y.max(1.);
        let needs_guide = fx::active(layer, "movealongpath").is_some()
            || fx::active(layer, "morphpath").is_some();
        let mut guide = below.filter(|_| needs_guide).cloned();
        for i in (1..=count).rev() {
            let at = time - i as f32 * delay;
            if !(layer.start_sec..layer.end_sec).contains(&at) {
                continue;
            }
            copy.opacity = layer.opacity;
            copy.sample(at, aspect, fps);
            copy.opacity *= alpha.powi(i as i32) * e.strength.clamp(0., 1.);
            if copy.opacity <= 0. {
                continue;
            }
            let at = fx::visual_time(&copy, at, fps);
            if let Some(l) = &mut guide {
                l.sample(at, aspect, fps);
            }
            let (adjusted, _) =
                paths::adjust(&copy, guide.as_ref(), canvas, (at - layer.start_sec) * fps);
            paint(adjusted.as_ref().unwrap_or(&copy), at);
        }
        remaining -= count;
        if remaining == 0 {
            break;
        }
    }
}

// Periodic world coordinates. The population is stable across camera movement
// and edits to density only add or remove points at the end of the sequence.
fn scatter(
    layer: &Layer,
    e: &Effect,
    f: f32,
    time: f32,
    canvas: Vec2,
    budget: usize,
    mut paint: impl FnMut(&Layer, f32),
) -> usize {
    let v = |id, d| fx::value(e, id, f, d);
    let amount = v("amount", 15.).clamp(0., 40.) / 40.;
    let density = v("density", 0.3).clamp(0., 1.);
    let n = ((LAYOUT_LIMIT as f32 * (amount * density).sqrt()).round() as usize).min(budget);
    let size = v("size", 0.5);
    let alpha = layer.opacity * e.strength.clamp(0., 1.) * v("alpha", 1.).clamp(0., 1.);
    if n == 0 || size <= 0. || alpha <= 0. {
        return 0;
    }
    let seed = v("seed", 0.).to_bits();
    let offset = Vec2::from(fx::pair(e, "position", f, [0.; 2])) / canvas;
    let depth = v("z", 0.) / canvas.x.max(1.);
    let variation = v("evolution", 0.);
    let extent = 1. + 0.6 * v("slack", 1.).clamp(0., 1.);
    let fade = v("fade", 1.).clamp(0., 1.);
    let scale = v("scale", 1.).max(0.05);
    let variance = v("sizeVariance", 0.5).clamp(0., 1.);
    let angle = layer.rotation + v("angle", 0.);
    let spread = v("angleVariance", 0.) * 360.;
    let coloring = v("coloring", 0.).round() as i32;
    let palette = [
        fx::tint(e, "color1", f, 0xffff55aa),
        fx::tint(e, "color2", f, 0xff55aaff),
        fx::tint(e, "color3", f, 0xffffaa55),
    ];
    let hue = v("interpolateHue", 0.) > 0.5;
    let lock_sat = v("lockSaturation", 0.) > 0.5;
    let lock_luma = v("lockLuminance", 1.) > 0.5;

    let mut copy = layer.clone();
    let mut depths = [(0f32, 0usize); LAYOUT_LIMIT];
    for (i, d) in depths.iter_mut().take(n).enumerate() {
        *d = ((fx::noise(i as i32, 8, seed) - depth).rem_euclid(1.), i);
    }
    depths[..n].sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    for &(z, i) in &depths[..n] {
        let rand = |c| fx::noise(i as i32, c, seed);
        let move_axis = |axis| (rand(axis) - 0.5) * extent + variation * (rand(axis + 5) - 0.5);
        let xy = (Vec2::new(move_axis(1), move_axis(2)) - offset) / scale;
        let perspective = 1. / (0.35 + z * 1.5);
        let wrap = |x: f32| (x + extent * 0.5).rem_euclid(extent) - extent * 0.5;
        copy.position = (Vec2::splat(0.5) + Vec2::new(wrap(xy.x), wrap(xy.y)) * perspective).into();
        let factor = size * scale * perspective * (1. + variance * (2. * rand(3) - 1.));
        if factor <= 0. {
            continue;
        }
        copy.scale = layer.scale.map(|x| x * factor);
        copy.rotation = angle + spread * (rand(4) - 0.5);
        copy.opacity = alpha * (1. - fade * z * z);
        if coloring != 0 {
            // Keep indices 1 and 2 stable for existing project tracks.
            // Single-stop ramps start at the original RGB. Preserve source
            // alpha once, in scatter_color, even for a translucent source.
            let three = |t: f32| {
                let i = usize::from(t >= 0.5);
                (palette[i], palette[i + 1], t * 2. - i as f32)
            };
            let source = || {
                let [r, g, b, _] = layer.color.map(|v| v as f32 / 255.);
                [r, g, b, 1.]
            };
            let (a, b, t) = match coloring {
                1 => three(rand(5)),
                2 => three(z),
                3 => (palette[0], palette[0], 0.),
                4 => (source(), palette[0], rand(5)),
                5 => (palette[0], palette[1], rand(5)),
                6 => (source(), palette[0], z),
                7 => (palette[0], palette[1], z),
                // Stable per-copy variation is strongest at mid depth.
                // Both ends still meet the near and far palette stops.
                8 => three(z + (2. * rand(5) - 1.) * z * (1. - z)),
                _ => three(z),
            };
            copy.color = scatter_color(layer.color, a, b, t, hue, lock_sat, lock_luma);
        }
        paint(&copy, time);
    }
    n
}

fn scatter_color(
    source: [u8; 4],
    a: [f32; 4],
    b: [f32; 4],
    t: f32,
    hue: bool,
    lock_sat: bool,
    lock_luma: bool,
) -> [u8; 4] {
    use eframe::egui::ecolor::Hsva;
    let rgb = |c: [f32; 4]| [c[0], c[1], c[2]];
    let src = rgb(source.map(|x| x as f32 / 255.));
    let mut col = if hue {
        let (mut u, w) = (Hsva::from_rgb(rgb(a)), Hsva::from_rgb(rgb(b)));
        if u.s == 0. {
            u.h = w.h
        }
        if w.s > 0. {
            u.h = (u.h + ((w.h - u.h + 0.5).rem_euclid(1.) - 0.5) * t).rem_euclid(1.);
        }
        u.s += (w.s - u.s) * t;
        u.v += (w.v - u.v) * t;
        u.to_rgb()
    } else {
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
    };
    if lock_sat {
        let mut hsv = Hsva::from_rgb(col);
        hsv.s = Hsva::from_rgb(src).s;
        col = hsv.to_rgb();
    }
    if lock_luma {
        let luma = |c: [f32; 3]| c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
        let ratio = luma(src) / luma(col).max(0.001);
        col = col.map(|x| x * ratio);
    }
    let [r, g, blue] = col.map(|x| (x * 255.).round() as u8);
    [
        r,
        g,
        blue,
        (source[3] as f32 * (a[3] + (b[3] - a[3]) * t)).round() as u8,
    ]
}
