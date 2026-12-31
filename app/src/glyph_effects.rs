//! Apply text effects to shaped glyphs. Keep the cache, line breaking,
//! fallback glyphs, kerning, and the original font atlas intact.
use crate::{motion_effects as fx, state::Layer, viewport::paths::Guide};
use eframe::egui::{self, emath::Rot2, vec2, Color32, Galley, Pos2, Rect, Vec2};
use exomotion_shared::project::Effect;
use std::{f32::consts::TAU, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

fn weight(x: f32, start: f32, end: f32, phase: f32, shape: u8, overlap: f32, smooth: f32) -> f32 {
    let width = (end - start).abs();
    if width < 1e-6 {
        return 0.;
    }
    let u = (x - phase - start.min(end)).rem_euclid(1.);
    let margin = overlap * 0.5;
    let u = if u > 1. - margin && u > width {
        u - 1.
    } else {
        u
    };
    let t = (u + margin) / (width + 2. * margin);
    if !(0.0..=1.0).contains(&t) {
        return 0.;
    }
    let t = if start > end { 1. - t } else { t };
    let r = 1. - (2. * t - 1.).abs();
    let w = match shape {
        1 => r * r * (3. - 2. * r),
        2 => r,
        3 => t,
        4 => 1. - t,
        5 => (1. - (t * 2. - 1.).powi(2)).max(0.).sqrt(),
        _ => 1.,
    };
    if smooth > 0. {
        w * (r / smooth).min(1.)
    } else {
        w
    }
}

// A single grapheme can have multiple nonempty quads (combining marks),
// or only a single quad followed by zero-advance continuation characters.
struct Piece {
    row: usize,
    first: usize,
    grapheme: usize,
    groups: [usize; 4],
    baseline: Pos2,
}

fn pieces(galley: &Galley) -> Vec<Piece> {
    let mut graphemes = galley
        .job
        .text
        .graphemes(true)
        .enumerate()
        .flat_map(|(i, g)| std::iter::repeat_n(i, g.chars().count()));
    let mut pieces = Vec::new();
    let mut group = [0; 4];
    // A long word can span multiple layout rows. Only a text boundary
    // starts a new word, while every visual row starts a new line.
    let mut new_word = true;
    for (i, row) in galley.rows.iter().enumerate() {
        let mut new_line = true;
        let mut last = None;
        let mut baseline = Pos2::ZERO;
        for glyph in &row.glyphs {
            let Some(grapheme) = graphemes.next() else {
                break;
            };
            if glyph.chr.is_whitespace() {
                new_word = true;
                continue;
            }
            let first = glyph.first_vertex as usize;
            if glyph.uv_rect.is_nothing() || first + 4 > row.visuals.mesh.vertices.len() {
                continue;
            }
            let new_char = last != Some(grapheme);
            if new_char {
                baseline = row.pos + glyph.pos.to_vec2() + Vec2::X * (glyph.advance_width * 0.5);
            }
            if !pieces.is_empty() {
                for (id, new) in group.iter_mut().zip([new_char, new_word, new_line, true]) {
                    *id += usize::from(new);
                }
            }
            new_word = false;
            new_line = false;
            last = Some(grapheme);
            pieces.push(Piece {
                row: i,
                first,
                grapheme,
                groups: group,
                baseline,
            });
        }
        if row.ends_with_newline {
            new_word = true;
            graphemes.next();
        }
    }
    pieces
}

struct Change {
    pivot: Pos2,
    offset: Vec2,
    angle: f32,
    scale: Vec2,
    tint: [f32; 4],
    alpha: f32,
}
impl Change {
    fn identity(pivot: Pos2) -> Self {
        Self {
            pivot,
            offset: Vec2::ZERO,
            angle: 0.,
            scale: Vec2::splat(1.),
            tint: [0.; 4],
            alpha: 1.,
        }
    }
    fn apply(&self, galley: &mut Galley, piece: &Piece) {
        let row = &mut galley.rows[piece.row];
        let offset = row.pos.to_vec2();
        let visuals = &mut Arc::make_mut(&mut row.row).visuals;
        let rotation = Rot2::from_angle(self.angle);
        for vertex in &mut visuals.mesh.vertices[piece.first..piece.first + 4] {
            vertex.pos = self.pivot
                + rotation * ((vertex.pos + offset - self.pivot) * self.scale)
                + self.offset
                - offset;
            visuals.mesh_bounds.extend_with(vertex.pos);
            galley.mesh_bounds.extend_with(vertex.pos + offset);
            if self.alpha != 1. || self.tint[3] > 0. {
                let a = (vertex.color.a() as f32 * self.alpha).clamp(0., 255.);
                let color = vertex.color.to_srgba_unmultiplied();
                let channel = |k: usize| {
                    (color[k] as f32 + (255. * self.tint[k] - color[k] as f32) * self.tint[3])
                        .round() as u8
                };
                vertex.color = Color32::from_rgba_unmultiplied(
                    channel(0),
                    channel(1),
                    channel(2),
                    a.round() as u8,
                );
            }
        }
    }
}

struct TextPath<'a> {
    arc: Option<Guide>,
    below: Option<&'a Guide>,
    radius: f32,
    center: Vec2,
    inverse: Rot2,
    position: f32,
    align: f32,
    shift: f32,
    reverse: bool,
    rotate: bool,
}

impl<'a> TextPath<'a> {
    fn new(
        effect: &Effect,
        f: f32,
        layer: &Layer,
        below: Option<&'a Guide>,
        canvas: Vec2,
    ) -> Option<Self> {
        let v = |id, d| fx::value(effect, id, f, d);
        let point = |id, d| Vec2::from(fx::pair(effect, id, f, d));
        let mut path = Self {
            arc: None,
            below: None,
            radius: 0.,
            center: Vec2::ZERO,
            inverse: Rot2::from_angle(0.),
            position: v("position", 0.5),
            align: 0.5 * v("align", 1.),
            shift: v("baseline", 0.),
            reverse: v("reverse", 0.) >= 0.5,
            rotate: v("rotate", 1.) >= 0.5,
        };
        match v("shape", 0.).round() as u8 {
            0 => {
                let points = [
                    point("start", [-300., 80.]),
                    point("control1", [-200., -120.]),
                    point("control2", [200., -120.]),
                    point("end", [300., 80.]),
                ];
                let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                    points.map(Vec2::to_pos2),
                    false,
                    Color32::TRANSPARENT,
                    egui::Stroke::NONE,
                );
                let samples = curve
                    .flatten(Some(0.05))
                    .into_iter()
                    .map(Pos2::to_vec2)
                    .collect();
                path.arc = Some(Guide::new(samples, false)?);
            }
            1 => {
                path.radius = v("radius", 220.).max(1.);
                path.center = point("center", [0.; 2]);
            }
            2 => {
                path.below = Some(below?);
                path.center = Vec2::from(layer.position) * canvas;
                path.inverse = Rot2::from_angle(-layer.rotation.to_radians());
            }
            _ => return None,
        }
        Some(path)
    }
    // The caret travels by advance distance, not by uniformly spaced curve
    // parameters. Extend open ends on the tangent rather than piling up quads.
    fn sample(&self, advance: f32, line_offset: f32) -> (Vec2, f32) {
        let guide = self.arc.as_ref().or(self.below);
        let length = guide.map_or(TAU * self.radius, Guide::length);
        let t = self.position + advance / length;
        let t = if self.reverse { 1. - t } else { t };
        let (mut pos, mut tangent) = if let Some(guide) = guide {
            let (mut p, mut d) = guide.sample(t);
            if !guide.closed() {
                p += d * (t - t.clamp(0., 1.)) * length;
            }
            if self.below.is_some() {
                p = self.inverse * (p - self.center);
                d = self.inverse * d;
            }
            (p, d)
        } else {
            // At 50% the baseline sits on top of the circle, reading left to right.
            let d = Vec2::angled((t - 0.5) * TAU);
            (self.center + vec2(d.y, -d.x) * self.radius, d)
        };
        if self.reverse {
            tangent = -tangent;
        }
        pos += vec2(-tangent.y, tangent.x) * (line_offset - self.shift);
        let angle = if !self.rotate {
            0.
        } else if guide.is_none() {
            // atan2 jumps by a full turn at the leftward tangent. Applying
            // a partial effect strength would turn that into a visible flip.
            (t - 0.5) * TAU + if self.reverse { TAU * 0.5 } else { 0. }
        } else {
            tangent.angle()
        };
        (pos, angle)
    }
}

fn transform(
    g: &mut Galley,
    pieces: &[Piece],
    e: &Effect,
    f: f32,
    time: f32,
    unit: f32,
    center: Pos2,
) {
    let shake = fx::key(e) == "textshake";
    let v = |id, d| fx::value(e, id, f, d);
    let group = (v("unit", 0.).round() as usize).min(3);
    let len = pieces.last().unwrap().groups[group] + 1;
    let mut anchors = vec![Rect::NOTHING; len];
    for piece in pieces {
        let row = &g.rows[piece.row];
        for vertex in &row.visuals.mesh.vertices[piece.first..piece.first + 4] {
            anchors[piece.groups[group]].extend_with(vertex.pos + row.pos.to_vec2());
        }
    }
    let seed = v("seed", 1.).to_bits();
    let mut order: Vec<_> = (0..len).collect();
    if v("randomOrder", 0.) >= 0.5 {
        for i in (1..len).rev() {
            let j = (fx::noise(i as i32, 2, seed) * (i + 1) as f32) as usize;
            order.swap(i, j.min(i));
        }
    }
    let shift = Vec2::from(fx::pair(e, "position", f, [0.; 2])) * unit;
    let tint = if v("useFillColor", 0.) >= 0.5 {
        fx::tint(e, "fillColor", f, 0xff00ff00)
    } else {
        fx::tint(e, "tint", f, 0x00ffffff)
    };
    let mut changes = Vec::with_capacity(len);
    for (idx, bounds) in anchors.iter().enumerate() {
        let x = (order[idx] as f32 + 0.5) / len as f32;
        let mut w = weight(
            x,
            v("start", 0.),
            v("end", 1.),
            v("offset", 0.),
            v("curve", 0.) as u8,
            v("overlap", 0.) / len as f32,
            v("smoothness", 0.),
        );
        w = w.powf(2f32.powf(v("easeIn", 0.)));
        w = (1. - (1. - w).powf(2f32.powf(v("easeOut", 0.)))) * e.strength.min(1.);
        if w <= 0. {
            changes.push(None);
            continue;
        }
        let pivot = if v("anchorTo", 1.) >= 0.5 {
            bounds.center()
        } else {
            center
        };
        let mut change = Change::identity(pivot);
        if shake {
            let pick = (time / v("every", 0.6).max(0.05)).floor() as i32;
            if fx::noise(idx as i32, pick, !seed) >= v("letters", 1.) {
                changes.push(None);
                continue;
            }
            let mode = v("style", 1.).round() as u8;
            let t = time * v("speed", 24.);
            let phase = time * TAU * v("cycles", 1.) + idx as f32 * v("spread", 30.).to_radians();
            let rnd = |ch| {
                let n = |tick| 2. * fx::noise(idx as i32, tick, seed ^ ch) - 1.;
                let tick = t.floor() as i32;
                let u = t.fract();
                if mode == 0 {
                    n(tick) + (n(tick.saturating_add(1)) - n(tick)) * u * u * (3. - 2. * u)
                } else {
                    n(tick)
                }
            };
            change.angle = match mode {
                4 => phase.sin() * v("tilt", 15.),
                0 | 1 => v("rotation", 0.) * rnd(3),
                _ => 0.,
            }
            .to_radians()
                * w;
            change.offset = match mode {
                2 => vec2(0., phase.sin()),
                3 => Vec2::angled(phase),
                4 => Vec2::ZERO,
                _ => vec2(rnd(1), rnd(2)),
            } * v("amount", 4.)
                * unit
                * w;
        } else {
            change.angle = v("rotation", 0.).to_radians() * w;
            change.offset = shift * w;
            change.scale = vec2(1. + v("stretch", 0.) * w, 1.) * (1. + v("scaleBy", 0.) * w);
            change.alpha = 1. + v("alpha", 0.) * w;
            change.tint = tint;
            change.tint[3] *= w;
        }
        changes.push(Some(change));
    }
    for piece in pieces {
        if let Some(change) = &changes[piece.groups[group]] {
            change.apply(g, piece);
        }
    }
}

pub(crate) fn apply(
    galley: &mut Arc<Galley>,
    layer: &Layer,
    f: f32,
    metrics: (f32, f32),
    center: Pos2,
    guide: Option<&Guide>,
    canvas: Vec2,
) {
    let (fps, unit) = metrics;
    let time = f / fps.max(1.);
    let mut effects = layer
        .effects
        .iter()
        .filter(|e| {
            e.enabled
                && e.strength > 0.
                && matches!(
                    fx::key(e),
                    "texttransform" | "textshake" | "textpath" | "textblips"
                )
        })
        .peekable();
    if effects.peek().is_none() || unit <= 0. {
        return;
    }
    let pieces = pieces(galley);
    if pieces.is_empty() {
        return;
    }
    let g = Arc::make_mut(galley);
    for e in effects {
        match fx::key(e) {
            "textblips" => {
                let visible = crate::audio::blips::visible(&layer.text, e, f, fps);
                let mut hide = Change::identity(center);
                hide.alpha = 1. - e.strength.min(1.);
                for piece in pieces.iter().filter(|p| p.grapheme >= visible) {
                    hide.apply(g, piece);
                }
            }
            "textpath" => {
                let Some(path) = TextPath::new(e, f, layer, guide, canvas) else {
                    continue;
                };
                for piece in &pieces {
                    let row = &g.rows[piece.row];
                    let advance = (piece.baseline.x - row.pos.x - row.size.x * path.align) / unit;
                    let (pos, angle) = path.sample(advance, row.pos.y / unit);
                    let mut change = Change::identity(piece.baseline);
                    let gain = e.strength.min(1.);
                    change.offset = (center + pos * unit - piece.baseline) * gain;
                    change.angle = angle * gain;
                    change.apply(g, piece);
                }
            }
            "texttransform" | "textshake" => transform(g, &pieces, e, f, time, unit, center),
            _ => {}
        }
    }
}

#[test]
fn texttransform_range_and_curves() {
    assert!((weight(0.45, 0., 0.5, 0.2, 2, 0., 0.) - 1.).abs() < 1e-6);
    assert_eq!(weight(0.1, 0., 0.5, 0.2, 0, 0., 0.), 0.);
    assert!((weight(0.1, 0., 0.5, 0.9, 3, 0., 0.) - 0.4).abs() < 1e-5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inspector::add_catalog_effect,
        state::{EditorState, LayerKind},
        text_tool::{self, Face},
    };
    use exomotion_shared::project::{FrameRate, Interpolation, Keyframe, Project};
    use serde_json::json;

    fn scene(key: &str, text: &str) -> EditorState {
        let mut project = Project::new(
            "text-test",
            "Letters",
            384,
            256,
            FrameRate {
                numerator: 60,
                denominator: 1,
            },
        );
        project.duration_frames = 180;
        let mut s = EditorState::new(project, None);
        s.add_layer(LayerKind::Text, "Type", "Text", Color32::WHITE);
        s.layers[0].text = text.into();
        s.layers[0].scale = [0.95, 0.7];
        if key == "fontweight" {
            s.layers[0].text_style.face = Face::Lora;
        }
        assert!(add_catalog_effect(&mut s, key), "{:?}", s.status);
        s
    }
    fn set(s: &mut EditorState, params: serde_json::Value) {
        s.layers[0].effects[0]
            .parameters
            .extend(params.as_object().unwrap().clone());
    }
    fn render(s: &mut EditorState) -> image::RgbaImage {
        s.sync_project().unwrap();
        let project = serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap();
        let png = crate::export::preview_png(project, (s.project.width, s.project.height)).unwrap();
        image::load_from_memory(&png).unwrap().into_rgba8()
    }
    fn layout(layer: &Layer, f: f32) -> Arc<Galley> {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        let painter = ctx.layer_painter(egui::LayerId::background());
        let g = text_tool::layout(&painter, layer, vec2(400., 120.), Color32::WHITE, f, 60.);
        ctx.end_pass().textures_delta.clear();
        g
    }
    fn changed(layer: &Layer, f: f32) -> Arc<Galley> {
        let mut g = layout(layer, f);
        let center = Pos2::new(0., g.size().y * 0.5);
        apply(&mut g, layer, f, (60., 1.), center, None, vec2(384., 256.));
        g
    }
    fn vertex(g: &Galley, index: usize) -> egui::epaint::Vertex {
        let row = &g.rows[0];
        row.visuals.mesh.vertices[row.glyphs[index].first_vertex as usize]
    }
    #[test]
    fn word_spacing_only_moves_following_word() {
        let mut s = scene("textspacing", "AB CD");
        let base = layout(&s.layers[0], 0.);
        set(&mut s, json!({"wordspacing":0.25}));
        let spaced = layout(&s.layers[0], 0.);
        let delta = |i| vertex(&spaced, i).pos.x - vertex(&base, i).pos.x;
        assert!(delta(1).abs() < 0.1);
        assert!(delta(3) > 1.);
        assert!((delta(4) - delta(3)).abs() < 1.1);
    }
    #[test]
    fn line_spacing_scales_font_metrics() {
        let mut s = scene("textspacing", "A\nB");
        for face in [Face::Regular, Face::Lora, Face::Mono] {
            s.layers[0].text_style.face = face;
            let mut height = |factor: f32| {
                set(&mut s, json!({"linespacing":factor}));
                layout(&s.layers[0], 0.).rows[0].glyphs[0].line_height
            };
            let base = height(1.);
            assert!(height(1.01) >= base);
            assert!((height(2.) - 2. * base).abs() < 1.1);
        }
    }
    #[test]
    fn local_fontweight() {
        let mut s = scene("fontweight", "III");
        let stem = |im: &image::RgbaImage| {
            let ymin = (0..im.height())
                .find(|&y| im.rows().nth(y as usize).unwrap().any(|p| p[3] > 128))
                .unwrap();
            let ymax = (0..im.height())
                .rev()
                .find(|&y| im.rows().nth(y as usize).unwrap().any(|p| p[3] > 128))
                .unwrap();
            im.rows()
                .nth(((ymin + ymax) / 2) as usize)
                .unwrap()
                .filter(|p| p[3] > 128)
                .count()
        };
        let thin = stem(&render(&mut s));
        set(&mut s, json!({"weight":700}));
        let thick = stem(&render(&mut s));
        assert!(
            thin > 0 && thick > thin + 3,
            "stem pixels {thin} -> {thick}"
        );
        assert_eq!(s.layers[0].text, "III");
        s.layers[0].text_style.face = Face::Regular;
        let fixed = render(&mut s);
        set(&mut s, json!({"weight":400}));
        assert_eq!(fixed, render(&mut s));
    }
    #[test]
    fn glyph_fontweight() {
        let mut s = scene("fontweight", "Weight");
        let l = &mut s.layers[0];
        l.effects[0].keyframes.insert(
            "weight".into(),
            [400, 700]
                .into_iter()
                .enumerate()
                .map(|(i, value)| Keyframe {
                    curve: None,
                    frame: (i * 60) as u64,
                    value: value.into(),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        let w = |l: &Layer, f| layout(l, f).job.sections[0].format.coords.as_ref()[0].1;
        assert_eq!(w(l, 30.), 550.);
        l.effects[0].strength = 0.5;
        assert_eq!(w(l, 30.), 475.);
        l.effects[0].enabled = false;
        assert!(layout(l, 30.).job.sections[0]
            .format
            .coords
            .as_ref()
            .is_empty());
    }

    #[test]
    fn imported_fontweight_matches_rendered_support() {
        let mut s = scene("fontweight", "III");
        let id = s.layers[0].id.clone();
        let supports = |s: &EditorState| text_tool::supports_font_weight(s, &s.layers[0]);
        assert!(supports(&s));
        let fixed = include_bytes!("../assets/fonts/Inter-Regular.ttf");
        crate::fonts::add(&mut s, "Sample", fixed.to_vec(), &id).unwrap();
        assert!(!supports(&s));
        let regular = render(&mut s);
        set(&mut s, json!({"weight":700}));
        assert_eq!(render(&mut s), regular);

        let variable = include_bytes!("../assets/fonts/Lora-Variable.ttf");
        crate::fonts::add(&mut s, "Sample", variable.to_vec(), &id).unwrap();
        s.layers[0].text_style.face = Face::Regular;
        assert!(supports(&s));
        let heavy = render(&mut s);
        set(&mut s, json!({"weight":400}));
        let light = render(&mut s);
        let ink = |im: &image::RgbaImage| im.pixels().filter(|p| p[3] > 128).count();
        assert!(ink(&heavy) > ink(&light) && ink(&light) > 0);
    }

    #[test]
    fn local_textpath() {
        let mut s = scene("textpath", "ABC");
        set(
            &mut s,
            json!({"shape":1,"radius":60,"center":[12,4],"baseline":5}),
        );
        let layer = &s.layers[0];
        let path = TextPath::new(&layer.effects[0], 0., layer, None, Vec2::ZERO).unwrap();
        for quarter in [-1., 0., 1.] {
            let theta = quarter * TAU * 0.25;
            let (pos, angle) = path.sample(theta * 60., 0.);
            let expected = vec2(12., 4.) + vec2(theta.sin(), -theta.cos()) * 65.;
            assert!((pos - expected).length() < 1e-4 && (angle - theta).abs() < 1e-5);
        }
        set(
            &mut s,
            json!({"shape":2,"rotate":false,"reverse":true,"position":0.25,"baseline":0}),
        );
        let layer = &s.layers[0];
        let guide = Guide::new(vec![vec2(25., 50.), vec2(125., 50.)], false).unwrap();
        let path = TextPath::new(
            &layer.effects[0],
            0.,
            layer,
            Some(&guide),
            Vec2::splat(100.),
        )
        .unwrap();
        assert_eq!(path.sample(5., 0.), (vec2(45., 0.), 0.));
        assert!(TextPath::new(&layer.effects[0], 0., layer, None, Vec2::ZERO).is_none());
    }
    #[test]
    fn circle_partial_mix_crosses_tangent_seam_without_flipping() {
        let mut s = scene("textpath", "M");
        s.layers[0].effects[0].strength = 0.5;
        for (reverse, seam) in [(false, 1.), (true, 0.5)] {
            let mut edge = |position: f32| {
                set(
                    &mut s,
                    json!({"shape":1,"radius":80,"position":position,"reverse":reverse}),
                );
                let g = changed(&s.layers[0], 0.);
                let row = &g.rows[0];
                let i = row.glyphs[0].first_vertex as usize;
                let quad = &row.visuals.mesh.vertices;
                (quad[i + 1].pos - quad[i].pos).normalized()
            };
            let before = edge(seam - 0.01);
            let after = edge(seam + 0.01);
            // A 2% turn blended halfway is a 1% turn in either direction.
            assert!((before.dot(after) - (0.01 * TAU).cos()).abs() < 1e-4);
            assert!(before.y > 0.99 && after.y > 0.99);
            assert_eq!(edge(seam - 0.01), before);
        }
    }
    #[test]
    fn word_transform_survives_soft_wrap_and_resets_on_newline() {
        let mut s = scene("texttransform", "MMMMMMMMMMMMMMMMMMMMMMMM\nB");
        set(&mut s, json!({"unit":1,"end":0.5,"position":[12,0]}));
        let initial = layout(&s.layers[0], 0.);
        let moved = changed(&s.layers[0], 0.);
        assert!(initial.rows.len() >= 3);
        for (i, row) in initial.rows.iter().enumerate() {
            let expected = if i + 1 == initial.rows.len() { 0. } else { 12. };
            let before = &row.visuals.mesh.vertices;
            let after = &moved.rows[i].visuals.mesh.vertices;
            assert!(!before.is_empty());
            for (a, b) in before.iter().zip(after) {
                assert!((b.pos - a.pos - vec2(expected, 0.)).length() < 1e-4);
            }
        }
    }
    #[test]
    fn glyph_textpath() {
        let mut s = scene("textpath", "Ag");
        set(
            &mut s,
            json!({"start":[-150,10],"control1":[-50,10],"control2":[50,10],"end":[150,10],"align":0}),
        );
        let normal = layout(&s.layers[0], 0.);
        let left = changed(&s.layers[0], 0.);
        set(&mut s, json!({"align":2}));
        let right = changed(&s.layers[0], 0.);
        for i in 0..2 {
            let row = &normal.rows[0];
            let base = row.glyphs[i].pos;
            let to_ink = vertex(&normal, i).pos - base;
            // Quads are row-local. The path is placed in galley coordinates,
            // which include the row's horizontal alignment offset.
            let dest = vertex(&left, i).pos + left.rows[0].pos.to_vec2() - to_ink;
            assert!(
                (dest.x - base.x).abs() < 0.01
                    && (dest.y - normal.size().y * 0.5 - 10.).abs() < 0.01
            );
            let shift = vertex(&left, i).pos - vertex(&right, i).pos;
            assert!((shift.x - row.size.x).abs() < 0.01 && shift.y.abs() < 0.01);
        }
        set(&mut s, json!({"shape":1,"radius":80,"align":1}));
        let circle = changed(&s.layers[0], 0.);
        let dy = |i: usize| {
            let row = &circle.rows[0];
            let a = row.glyphs[i].first_vertex as usize;
            row.visuals.mesh.vertices[a + 1].pos.y - row.visuals.mesh.vertices[a].pos.y
        };
        assert!(dy(0) < 0. && dy(1) > 0.);
        let curved = render(&mut s);
        let ink = |im: &image::RgbaImage| im.pixels().filter(|p| p[3] > 128).count();
        assert!(ink(&curved) > 0);
        s.layers[0].effects[0].enabled = false;
        let flat = render(&mut s);
        assert!(ink(&flat) > 0 && flat != curved);
    }
    #[test]
    fn local_textshake() {
        let mut s = scene("textshake", "ABC");
        set(&mut s, json!({"style":1,"seed":15,"amount":20,"speed":5}));
        let a = render(&mut s);
        s.seek(0.4);
        assert_ne!(a, render(&mut s));
        s.seek(0.);
        assert_eq!(a, render(&mut s));
        let original = layout(&s.layers[0], 0.);
        let shaken = changed(&s.layers[0], 0.);
        let delta = |i| vertex(&shaken, i).pos - vertex(&original, i).pos;
        assert!((delta(0) - delta(1)).length() > 0.01);
    }
    #[test]
    fn glyph_textshake() {
        let mut s = scene("textshake", "Hi A");
        set(
            &mut s,
            json!({"unit":1,"style":2,"amount":8,"spread":90,"cycles":1,"rotation":90}),
        );
        let original = layout(&s.layers[0], 0.);
        let wave = changed(&s.layers[0], 15.);
        for (i, height) in [(0, 8.), (1, 8.), (3, 0.)] {
            let delta = vertex(&wave, i).pos - vertex(&original, i).pos;
            assert!(delta.x.abs() < 1e-5 && (delta.y - height).abs() < 1e-4);
        }
        set(&mut s, json!({"letters":0}));
        assert_eq!(
            original.rows[0].visuals.mesh,
            changed(&s.layers[0], 15.).rows[0].visuals.mesh
        );
    }
    #[test]
    fn local_texttransform() {
        let mut s = scene("texttransform", "AB CD");
        let original = layout(&s.layers[0], 0.);
        set(
            &mut s,
            json!({"unit":1,"end":0.5,"position":[14,-8],"useFillColor":true,"fillColor":"#00ff00","alpha":-0.5}),
        );
        let g = changed(&s.layers[0], 0.);
        for i in [0, 1] {
            let v = vertex(&g, i);
            assert_eq!(v.pos - vertex(&original, i).pos, vec2(14., -8.));
            assert_eq!(v.color.to_srgba_unmultiplied(), [0, 255, 0, 128]);
        }
        for i in [3, 4] {
            assert_eq!(vertex(&g, i), vertex(&original, i));
        }
        let frame = render(&mut s);
        assert!(frame.pixels().any(|p| p.0 == [0, 255, 0, 128]));
        assert!(frame.pixels().any(|p| p.0 == [255; 4]));
        set(
            &mut s,
            json!({"position":[0,0],"anchorTo":1,"rotation":180}),
        );
        let turned = changed(&s.layers[0], 0.);
        let before = vertex(&original, 1).pos - vertex(&original, 0).pos;
        let after = vertex(&turned, 1).pos - vertex(&turned, 0).pos;
        assert!((before + after).length() < 1e-4);
    }
    #[test]
    fn glyph_texttransform() {
        let mut s = scene("texttransform", "a\u{301}b\nCD");
        let original = layout(&s.layers[0], 0.);
        let p = pieces(&original);
        assert_eq!(p.last().unwrap().groups[..3], [3, 1, 1]);
        set(
            &mut s,
            json!({"unit":2,"start":0.5,"end":1.0,"scaleBy":1,"stretch":0.5,"anchorTo":0}),
        );
        let g = changed(&s.layers[0], 0.);
        assert_eq!(g.rows[0].visuals.mesh, original.rows[0].visuals.mesh);
        let x = g.rows[1].visuals.mesh.vertices[0].pos.x + g.rows[1].pos.x;
        let initial = original.rows[1].visuals.mesh.vertices[0].pos.x + original.rows[1].pos.x;
        assert!((x - 3. * initial).abs() < 1e-4);
    }
    #[test]
    fn glyph_textblips() {
        let mut s = scene("textblips", "a\u{301},B");
        set(&mut s, json!({"delay":0.1,"pause":0.2,"speed":10}));
        let alpha = |s: &EditorState, f| {
            let g = changed(&s.layers[0], f);
            pieces(&g)
                .iter()
                .filter(|p| g.rows[0].visuals.mesh.vertices[p.first].color.a() > 0)
                .map(|p| p.grapheme)
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert!(alpha(&s, 5.).is_empty());
        assert_eq!(alpha(&s, 6.), [0].into());
        assert_eq!(alpha(&s, 29.), [0, 1].into());
        assert_eq!(alpha(&s, 30.), [0, 1, 2].into());
        let ink = [5, 6, 29, 30].map(|frame| {
            s.seek_frame(frame);
            render(&mut s).pixels().filter(|p| p[3] > 128).count()
        });
        assert_eq!(ink[0], 0);
        assert!(ink.windows(2).all(|pair| pair[0] < pair[1]), "{ink:?}");
        set(&mut s, json!({"reveal":false}));
        assert_eq!(alpha(&s, 0.), [0, 1, 2].into());
    }
}
