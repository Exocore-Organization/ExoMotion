use super::*;
use crate::{
    export::effect_checks::render_state,
    inspector::add_catalog_effect,
    state::{EditorState, LayerStroke},
    viewport::instances,
};
use egui::Color32;
use exomotion_shared::project::{FrameRate, Interpolation, Keyframe, Project};
use serde_json::{json, Value};

const CANVAS: Vec2 = Vec2::splat(128.);

fn shape() -> Layer {
    let mut l = Layer::new(
        "Source".into(),
        LayerKind::Shape,
        "Rectangle",
        Color32::WHITE,
        0.,
        2.,
    );
    l.scale = [14. / 128., 6. / 128.];
    l
}

fn drawing() -> Layer {
    let mut l = Layer::new(
        "Guide".into(),
        LayerKind::Drawing,
        "",
        Color32::WHITE,
        0.,
        2.,
    );
    // An open L with legs of length 72 and 24 pixels.
    l.strokes.push(LayerStroke {
        points: vec![
            [16. / 128., 40. / 128.],
            [88. / 128., 40. / 128.],
            [88. / 128., 64. / 128.],
        ],
        color: [255; 4],
        size: 16. / 128.,
    });
    l
}

fn scene(source: Layer, guide: Option<Layer>, key: &str, args: Value) -> EditorState {
    let mut project = Project::new(
        "path-check",
        "Path",
        128,
        128,
        FrameRate {
            numerator: 24,
            denominator: 1,
        },
    );
    project.duration_frames = 48;
    let mut s = EditorState::new(project, None);
    s.layers = vec![source];
    if let Some(mut l) = guide {
        l.visible = false;
        s.layers.push(l);
    }
    s.select_layer(Some(s.layers[0].id.clone()));
    assert!(add_catalog_effect(&mut s, key), "{key} {:?}", s.status);
    change(&mut s, args);
    s
}

fn change(s: &mut EditorState, args: Value) {
    for (k, v) in args.as_object().unwrap() {
        s.layers[0].effects[0]
            .parameters
            .insert(k.clone(), v.clone());
    }
}

fn animate(s: &mut EditorState, id: &str) {
    let keys = [0u64, 24].map(|frame| Keyframe {
        curve: None,
        frame,
        value: json!(frame / 24),
        interpolation: Interpolation::Linear,
    });
    s.layers[0].effects[0]
        .keyframes
        .insert(id.into(), keys.to_vec());
}

#[test]
fn path_distance_and_tangents() {
    let path = Guide::new(vec![Vec2::ZERO, Vec2::X * 3., egui::vec2(3., 1.)], false).unwrap();
    assert_eq!(path.sample(0.5), (Vec2::X * 2., Vec2::X));
    assert_eq!(path.sample(0.875), (egui::vec2(3., 0.5), Vec2::Y));
    assert!(Guide::new(vec![Vec2::ZERO; 3], false).is_none());
}

#[test]
fn path_movealongpath() {
    let mut s = scene(
        shape(),
        Some(drawing()),
        "movealongpath",
        json!({"inset":4,"offset":[2,2]}),
    );
    animate(&mut s, "progress");
    let half = render_state(&mut s, 12);
    assert_eq!(half[(66, 46)][3], 255);
    assert_eq!(half[(71, 46)][3], 255);
    assert_eq!(half[(66, 51)][3], 0);
    assert_eq!(half[(64, 64)][3], 0);
    let turn = render_state(&mut s, 21);
    assert_eq!(turn[(86, 54)][3], 255);
    assert_eq!(turn[(86, 59)][3], 255);
    assert_eq!(turn[(91, 54)][3], 0);
    change(&mut s, json!({"rotate":false}));
    let fixed = render_state(&mut s, 21);
    assert_eq!(fixed[(91, 54)][3], 255);
    assert_eq!(fixed[(86, 59)][3], 0);
    s.layers.pop();
    assert_eq!(render_state(&mut s, 12)[(64, 64)][3], 255);
}

#[test]
fn path_repeat_count_limits() {
    use std::cell::Cell;
    let guide = Guide::new(vec![Vec2::ZERO, Vec2::X * 128.], false).unwrap();
    let count = |layer: &Layer| {
        let n = Cell::new(0);
        instances::draw(layer, 0., 24., CANVAS, Some(&guide), None, |copy, _| {
            assert!(copy.position.iter().all(|p| p.is_finite()));
            n.set(n.get() + 1);
        });
        n.get()
    };
    for (key, max) in [
        ("repeatalongpath", 150),
        ("repeat", 9999),
        ("gridrepeat", 64),
        ("radialrepeat", 64),
        ("scatterrepeat", 64),
        ("linearrepeat", 64),
    ] {
        let mut s = scene(shape(), Some(drawing()), key, json!({"count":max}));
        let def = s.effect_catalog.as_ref().unwrap().get(key).unwrap();
        assert!(def.validate_parameter("count", &json!(max)).is_ok());
        assert!(def.validate_parameter("count", &json!(max + 1)).is_err());
        assert_eq!(count(&s.layers[0]), max, "{key}");
        // Out-of-range imported data must not overflow a shuffle or allow a
        // stack of duplicate instances to bypass the per-layout budget.
        change(&mut s, json!({"count":1e30,"randomOrder":true}));
        let duplicate = s.layers[0].effects[0].clone();
        s.layers[0].effects.push(duplicate);
        assert_eq!(count(&s.layers[0]), max, "{key}");
    }
    let mut s = scene(
        shape(),
        Some(drawing()),
        "repeatalongpath",
        json!({"count":150}),
    );
    assert!(add_catalog_effect(&mut s, "repeat"));
    s.layers[0].effects[1]
        .parameters
        .insert("count".into(), json!(65));
    assert_eq!(count(&s.layers[0]), 215);
}

#[test]
fn path_repeatalongpath() {
    let mut s = scene(
        shape(),
        Some(drawing()),
        "repeatalongpath",
        json!({"count":5,"tangent":true}),
    );
    let rendered = render_state(&mut s, 0);
    for center in [(16, 40), (40, 40), (64, 40), (88, 40), (88, 64)] {
        assert_eq!(rendered[center][3], 255, "{center:?}");
    }
    for empty in [(64, 64), (28, 40), (88, 52), (93, 40)] {
        assert_eq!(rendered[empty][3], 0, "{empty:?}");
    }
    assert_eq!(rendered[(88, 45)][3], 255);
    change(&mut s, json!({"copyDelay":0.25}));
    let delayed = render_state(&mut s, 6);
    assert_eq!(delayed[(16, 40)][3], 255);
    assert_eq!(delayed[(40, 40)][3], 255);
    assert_eq!(delayed[(64, 40)][3], 0);

    let mut square = shape();
    square.scale = [0.5, 0.5];
    square.visible = false;
    s.layers[1] = square;
    change(&mut s, json!({"count":4,"copyDelay":0.,"phase":0.125}));
    let closed = render_state(&mut s, 0);
    for center in [(64, 32), (96, 64), (64, 96), (32, 64)] {
        assert_eq!(closed[center][3], 255, "{center:?}");
    }
}

// Independently editable, disjoint square contours in a full-stage layer.
fn parts(centers: &[f32]) -> Layer {
    let mut l = shape();
    l.scale = [1., 1.];
    l.vector = Some(Path {
        keys: vec![],
        contours: centers
            .iter()
            .map(|&x| {
                let points = [(-8., -8.), (8., -8.), (8., 8.), (-8., 8.)]
                    .map(|(dx, dy)| [(x + dx) / 128., (64. + dy) / 128.]);
                Contour {
                    points: points.to_vec(),
                    smooth: false,
                }
            })
            .collect(),
    });
    l
}

#[test]
fn path_morphpath() {
    let mut target = parts(&[72., 104.]);
    target.position[0] += 0.0625;
    let mut s = scene(parts(&[16., 48.]), Some(target), "morphpath", json!({}));
    animate(&mut s, "progress");
    let source = s.layers[0].vector.as_ref().unwrap().contours.clone();
    for (frame, x) in [(0, 16), (12, 48), (24, 80)] {
        let rendered = render_state(&mut s, frame);
        for center in [x, x + 32] {
            assert_eq!(rendered[(center, 64)][3], 255);
            assert_eq!(rendered[(center - 7, 57)][3], 255);
            assert_eq!(rendered[(center + 10, 64)][3], 0);
        }
        assert_eq!(rendered.pixels().filter(|p| p[3] > 0).count(), 512);
    }
    let (adjusted, _) = adjust(&s.layers[0], s.layers.get(1), CANVAS, 12.);
    assert_eq!(
        adjusted.unwrap().vector.unwrap().contours,
        parts(&[48., 80.]).vector.unwrap().contours
    );
    assert_eq!(s.layers[0].vector.as_ref().unwrap().contours, source);

    // Different topology: a rotated, skewed target still reaches the exact
    // endpoint, even though the source layer has its own rotation and skew.
    let mut triangle = shape();
    triangle.shape = "Triangle".into();
    triangle.scale = [0.5, 0.25];
    triangle.rotation = 33.;
    triangle.skew_x = 10.;
    let mut rect = shape();
    rect.rotation = -14.;
    rect.skew_y = 20.;
    let mut s = scene(rect, Some(triangle), "morphpath", json!({"progress":1}));
    let (adjusted, _) = adjust(&s.layers[0], s.layers.get(1), CANVAS, 0.);
    let actual = Guide::for_layer(&adjusted.unwrap(), CANVAS).unwrap();
    let expected = Guide::for_layer(&s.layers[1], CANVAS).unwrap();
    assert_eq!(actual.points.len(), expected.points.len());
    for (p, q) in actual.points.iter().zip(expected.points) {
        assert!((*p - q).length() < 0.001);
    }
    change(&mut s, json!({"progress":0.5}));
    assert!(render_state(&mut s, 0).pixels().any(|p| p[3] > 0));
}

#[test]
fn path_growparts() {
    let centers = [24., 64., 104.];
    let mut s = scene(parts(&centers), None, "growparts", json!({"depth":2}));
    animate(&mut s, "progress");
    for (frame, widths) in [
        (0, [0, 0, 0]),
        (4, [8, 0, 0]),
        (12, [16, 8, 0]),
        (20, [16, 16, 8]),
        (24, [16, 16, 16]),
    ] {
        let rendered = render_state(&mut s, frame);
        for (x, expected) in [24, 64, 104].into_iter().zip(widths) {
            let width = (x - 10..x + 10)
                .filter(|&j| rendered[(j, 64)][3] > 0)
                .count();
            assert_eq!(width, expected, "frame {frame}, x={x}");
        }
    }
    change(&mut s, json!({"depth":0}));
    let simultaneous = render_state(&mut s, 12);
    assert_eq!(
        simultaneous.pixels().filter(|p| p[3] > 0).count(),
        3 * 8 * 8
    );
}

#[test]
fn path_shakeparts() {
    let mut s = scene(
        parts(&[24., 64., 104.]),
        None,
        "shakeparts",
        json!({"magnitude":10}),
    );
    animate(&mut s, "evolution");
    // Read actual centers from the three separated alpha islands.
    let centers = |im: &image::RgbaImage| {
        [24, 64, 104].map(|x| {
            let mut sum = Vec2::ZERO;
            let mut n = 0;
            for i in x - 19..x + 19 {
                for j in 45..83 {
                    if im[(i, j)][3] > 128 {
                        sum += Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
                        n += 1;
                    }
                }
            }
            assert_eq!(n, 16 * 16);
            sum / n as f32 - Vec2::new(x as f32, 64.)
        })
    };
    let first = render_state(&mut s, 0);
    let later = render_state(&mut s, 24);
    let a = centers(&first);
    let b = centers(&later);
    assert!(a[0] != a[1] && a[1] != a[2] && a[0] != a[2]);
    assert_ne!(a, b);
    for d in a.into_iter().chain(b) {
        assert!(d.abs().max_elem() <= 10.);
    }
    assert_eq!(render_state(&mut s, 0), first);
    change(&mut s, json!({"magnitude":0}));
    assert_eq!(centers(&render_state(&mut s, 24)), [Vec2::ZERO; 3]);
}

#[test]
fn path_stroketaper() {
    let mut s = scene(
        drawing(),
        None,
        "stroketaper",
        json!({"start":0.5,"end":0.75}),
    );
    let rendered = render_state(&mut s, 0);
    let column = |im: &image::RgbaImage, x| (20..60).filter(|&y| im[(x, y)][3] > 128).count();
    // At distances 12, 36, 54 and 84 into a 96 pixel path with a corner at 72.
    for (x, width) in [(28, 4), (52, 12), (70, 16)] {
        assert!(column(&rendered, x).abs_diff(width) <= 1, "x={x}");
    }
    let tail = (78..98).filter(|&x| rendered[(x, 52)][3] > 128).count();
    assert!(tail.abs_diff(8) <= 1);
    change(&mut s, json!({"squeeze":20}));
    let squeezed = render_state(&mut s, 0);
    assert!(column(&squeezed, 28) < column(&rendered, 28));
    assert_eq!(column(&squeezed, 70), column(&rendered, 70));

    let mut rect = shape();
    rect.scale = [0.5, 0.5];
    rect.stroke_enabled = true;
    rect.stroke_width = 12.;
    rect.stroke_join = crate::state::StrokeJoin::Miter;
    rect.fill_mode = crate::state::FillMode::None;
    let mut s = scene(rect, None, "stroketaper", json!({"start":0.25,"end":0.75}));
    let outline = render_state(&mut s, 0);
    assert!(column(&outline, 44) < column(&outline, 78));
    assert_eq!(outline[(96, 64)][3], 255);
}

#[test]
fn path_echo() {
    use crate::state::{ColorKeyframe, TransformKeyframe};
    let mut l = shape();
    l.start_sec = 0.25;
    l.transform_keyframes = [(0.25, 16.), (1.25, 112.)]
        .map(|(time_sec, x)| TransformKeyframe {
            channel: Default::default(),
            curve: None,
            time_sec,
            shape: l.shape.clone(),
            position: [x / 128., 0.5],
            z: 0.,
            scale: l.scale,
            rotation: 0.,
            orbit: [0.; 3],
            skew_x: 0.,
            skew_y: 0.,
            aspect_lock: true,
        })
        .to_vec();
    let mut s = scene(
        l,
        None,
        "echo",
        json!({"count":4,"seconds":0.25,"alpha":0.5}),
    );
    let trail = render_state(&mut s, 24);
    for (x, alpha) in [(88, 255), (64, 128), (40, 64), (16, 32)] {
        assert_eq!(trail[(x, 64)][3], alpha, "x={x}");
    }
    let trimmed = render_state(&mut s, 6);
    assert_eq!(trimmed[(16, 64)][3], 255);
    assert_eq!(trimmed[(40, 64)][3], 0);
    change(&mut s, json!({"seconds":-0.25}));
    assert_eq!(render_state(&mut s, 6)[(40, 64)][3], 128);

    // With a stationary silhouette, ordering is visible via sampled color.
    let l = &mut s.layers[0];
    l.transform_keyframes.clear();
    l.position = [0.5; 2];
    l.color_keyframes = [(0.25, [255, 0, 0, 255]), (0.5, [0, 0, 255, 255])]
        .map(|(time_sec, color)| ColorKeyframe {
            time_sec,
            color,
            curve: None,
        })
        .to_vec();
    change(&mut s, json!({"mode":1,"count":1,"alpha":1,"seconds":0.25}));
    assert_eq!(render_state(&mut s, 12)[(64, 64)].0, [0, 0, 255, 255]);
    change(&mut s, json!({"mode":0}));
    assert_eq!(render_state(&mut s, 12)[(64, 64)].0, [255, 0, 0, 255]);

    let mut s = scene(shape(), Some(drawing()), "movealongpath", json!({}));
    animate(&mut s, "progress");
    assert!(add_catalog_effect(&mut s, "echo"));
    let both = render_state(&mut s, 12);
    assert_eq!(both[(16, 40)][3], 255);
    assert_eq!(both[(64, 40)][3], 255);
}

#[test]
fn path_scatterfield_blending() {
    use std::cell::RefCell;
    // Two different depth colors cover the center. Compute each expected
    // overlap independently of the compositor and check the reopened export.
    let mut source = shape();
    source.scale = [1.; 2];
    let mut s = scene(
        source,
        None,
        "scatterfield",
        json!({
            "amount":40, "density":0.001, "seed":6, "slack":0, "fade":0,
            "size":4, "sizeVariance":0, "coloring":2, "lockLuminance":false,
            "color1":"#f43a16", "color2":"#86d23a", "color3":"#2864ff"
        }),
    );
    let colors = RefCell::new(Vec::new());
    instances::draw(&s.layers[0], 0., 24., CANVAS, None, None, |copy, _| {
        colors.borrow_mut().push(copy.color);
    });
    let colors = colors.into_inner();
    assert_eq!(colors.len(), 2);
    assert_ne!(colors[0], colors[1]);
    for mode in 0..8 {
        change(&mut s, json!({"blending":mode}));
        let pixel = render_state(&mut s, 0)[(64, 64)];
        assert_eq!(pixel[3], 255);
        for k in 0..3 {
            let d = colors[0][k] as f32 / 255.;
            let s = colors[1][k] as f32 / 255.;
            let expected = match mode {
                0 => s,
                1 => (d + s).min(1.),
                2 => 1. - (1. - d) * (1. - s),
                3 => d * s,
                4 => d.max(s),
                5 => d.min(s),
                6 if d < 0.5 => 2. * d * s,
                6 => 1. - 2. * (1. - d) * (1. - s),
                _ => (d - s).abs(),
            };
            assert!(
                pixel[k].abs_diff((expected * 255.).round() as u8) <= 1,
                "mode {mode}: {pixel:?} {colors:?}"
            );
        }
    }
    change(&mut s, json!({"blending":3, "alpha":0.5}));
    let pixel = render_state(&mut s, 0)[(64, 64)];
    assert_eq!(pixel[3], 192);
    for k in 0..3 {
        let d = colors[0][k] as f32;
        let s = colors[1][k] as f32;
        // Equal half-alpha layers contribute approximately a third each
        // from source-only, destination-only and their overlap.
        let expected = (d + s + d * s / 255.) / 3.;
        assert!(pixel[k].abs_diff(expected.round() as u8) <= 2);
    }
    // A single copy has no backdrop to multiply against.
    change(&mut s, json!({"density":0.00025, "alpha":1}));
    let single = render_state(&mut s, 0);
    change(&mut s, json!({"blending":0}));
    assert_eq!(single[(64, 64)], render_state(&mut s, 0)[(64, 64)]);
}

#[test]
fn scatterfield_palette_stops_and_seeded_depth() {
    use std::cell::RefCell;
    let mut source = shape();
    source.color = [0, 0, 255, 128];
    let mut s = scene(
        source,
        None,
        "scatterfield",
        json!({
            "density":1, "amount":40, "seed":7, "fade":0, "sizeVariance":0,
            "lockLuminance":false,"lockSaturation":false,"interpolateHue":false,
            "color1":"#ff0000","color2":"#00ff00","color3":"#ffffff"
        }),
    );
    let mut sample = |mode: i32, seed: f32| {
        change(&mut s, json!({"coloring":mode, "seed":seed}));
        let colors = RefCell::new(Vec::new());
        instances::draw(&s.layers[0], 0., 24., CANVAS, None, None, |c, _| {
            colors.borrow_mut().push(c.color)
        });
        colors.into_inner()
    };
    let all: Vec<_> = (0..=8).map(|mode| sample(mode, 7.)).collect();
    for (i, colors) in all.iter().enumerate() {
        assert_eq!(colors.len(), 64);
        assert!(colors.iter().all(|c| c[3] == 128));
        assert!(!all[..i].contains(colors), "duplicate mode {i}");
        assert_eq!(*colors, sample(i as i32, 7.));
    }
    assert!(all[0].iter().all(|c| *c == [0, 0, 255, 128]));
    assert!(all[3].iter().all(|c| *c == [255, 0, 0, 128]));
    // With a blue source, one stop spans blue-red, and two span red-green.
    for i in [4, 6] {
        assert!(all[i]
            .iter()
            .all(|c| c[1] == 0 && c[0] as u16 + c[2] as u16 == 255));
    }
    for i in [5, 7] {
        assert!(all[i]
            .iter()
            .all(|c| c[2] == 0 && c[0] as u16 + c[1] as u16 == 255));
    }
    for i in [1, 2, 8] {
        assert!(all[i].iter().any(|c| c[1] == 255 && c[2] > 0));
        assert!(all[i].iter().any(|c| c[2] == 0 && c[1] < 255));
    }
    assert!(all[6].windows(2).all(|p| p[0][0] >= p[1][0]));
    assert!(all[7].windows(2).all(|p| p[0][0] <= p[1][0]));
    for i in [1, 4, 5, 8] {
        assert!(all[i].windows(2).any(|p| p[0][0] > p[1][0]));
        assert!(all[i].windows(2).any(|p| p[0][0] < p[1][0]));
        assert_ne!(all[i], sample(i as i32, 8.));
    }
}

#[test]
fn path_scatterfield() {
    use std::cell::RefCell;
    let mut s = scene(
        shape(),
        None,
        "scatterfield",
        json!({
            "sizeVariance":0,"seed":73,"size":1,"slack":0,"amount":40,"density":0.25,
            "coloring":2,"lockLuminance":false,"color1":"#ff0000","color2":"#00ff00","color3":"#0000ff"
        }),
    );
    let poses = |l: &Layer| {
        let result = RefCell::new(vec![]);
        instances::draw(l, 0., 24., CANVAS, None, None, |c, _| {
            result
                .borrow_mut()
                .push((c.position[0] * 128., c.scale[0], c.opacity, c.color));
        });
        result.into_inner()
    };
    let a = poses(&s.layers[0]);
    assert!(a.len() > 3 && a.len() <= 64);
    assert!(a.windows(2).all(|p| p[0].1 <= p[1].1 && p[0].2 <= p[1].2));
    let far = a.first().unwrap();
    let near = a.last().unwrap();
    assert!(near.1 > 2. * far.1 && near.3[0] > far.3[0] && near.3[2] < far.3[2]);
    let before = render_state(&mut s, 0);
    assert!(before.pixels().any(|p| p[3] > 0 && p[0] != p[2]));
    change(&mut s, json!({"position":[1,0]}));
    let b = poses(&s.layers[0]);
    assert_eq!(a.len(), b.len());
    for (from, to) in a.iter().zip(&b) {
        assert_eq!((from.1, from.2, from.3), (to.1, to.2, to.3));
        let shift = from.0 - to.0;
        if shift > 0. {
            // One pixel of lateral camera travel scales with perspective.
            assert!((shift - from.1 / s.layers[0].scale[0]).abs() < 0.0001);
        }
    }
    assert_ne!(render_state(&mut s, 0), before);
    change(&mut s, json!({"position":[0,0],"z":12}));
    assert_ne!(render_state(&mut s, 0), before);
    change(&mut s, json!({"z":0}));
    assert_eq!(render_state(&mut s, 0), before);
    change(&mut s, json!({"seed":112}));
    assert_ne!(render_state(&mut s, 0), before);
    change(&mut s, json!({"density":0}));
    assert!(render_state(&mut s, 0).pixels().all(|p| p[3] == 0));
    s.layers[0].effects[0].enabled = false;
    assert_eq!(render_state(&mut s, 0)[(64, 64)][3], 255);
}

#[test]
fn delayed_repeat_decodes_source_frames_independently() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut data = Vec::new();
    {
        let mut enc = image::codecs::gif::GifEncoder::new(&mut data);
        for rgb in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            let im = image::RgbaImage::from_pixel(16, 16, image::Rgba(rgb));
            enc.encode_frame(image::Frame::from_parts(
                im,
                0,
                0,
                image::Delay::from_numer_denom_ms(250, 1),
            ))
            .unwrap();
        }
    }
    let p = Project::new(
        "repeat-check",
        "Repeat",
        128,
        128,
        FrameRate {
            numerator: 24,
            denominator: 1,
        },
    );
    let mut s = EditorState::new(p, None);
    let asset = crate::media::Asset::from_url(
        "chart.gif",
        &format!("data:image/gif;base64,{}", STANDARD.encode(data)),
    )
    .unwrap();
    let id = asset.insert(&egui::Context::default(), &mut s).unwrap();
    s.select_layer(Some(id));
    s.layers[0].scale = [0.25, 0.25];
    s.layers[0].position = [0.25, 0.5];
    assert!(add_catalog_effect(&mut s, "repeat"));
    change(
        &mut s,
        json!({"count":1,"time":6,"offset":[64,0],"alpha":1,"scale":1}),
    );
    let im = render_state(&mut s, 7);
    assert!(im[(32, 64)][1] > 220, "current frame {:?}", im[(32, 64)]);
    assert!(
        im[(96, 64)][0] > 220 && im[(96, 64)][1] < 30,
        "delayed frame {:?}",
        im[(96, 64)]
    );
    change(&mut s, json!({"time":0}));
    assert!(render_state(&mut s, 7)[(96, 64)][1] > 220);
}

#[test]
fn delayed_repeat_times_are_local_and_bounded() {
    let mut source = shape();
    source.start_sec = 1.;
    let mut s = scene(source, None, "repeat", json!({"count":9999,"time":6}));
    assert_eq!(instances::media_times(&s.layers[0], 1.5, 24.), [1.25, 1.]);
    change(&mut s, json!({"time":1}));
    assert_eq!(instances::media_times(&s.layers[0], 1.5, 24.).len(), 8);
    change(&mut s, json!({"time":0}));
    assert!(instances::media_times(&s.layers[0], 1.5, 24.).is_empty());
}
