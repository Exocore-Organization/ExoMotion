//! Native thumbnail scenes for effects whose input is editable geometry,
//! shaped text, an attachment or an animated layer. The packer encodes WebP.
use super::{add_catalog_effect, motion_keys, render_state, EditorState, FrameRate, Project};
use crate::{
    state::{FillMode, Layer, LayerKind, LayerStroke},
    text_tool::Face,
    vector::{Contour, Path},
};
use eframe::egui::Color32;
use exomotion_shared::effect_runtime::{stage, Stage};
use serde_json::{json, Value};

const GOLD: Color32 = Color32::from_rgb(255, 206, 92);
const MINT: Color32 = Color32::from_rgb(67, 228, 194);
const CORAL: Color32 = Color32::from_rgb(255, 124, 124);
const LILAC: Color32 = Color32::from_rgb(186, 163, 255);
const CHALK: Color32 = Color32::from_rgb(242, 244, 255);
const BLUE: Color32 = Color32::from_rgb(81, 125, 231);

fn shape(name: &str, color: Color32, x: f32, y: f32, w: f32, h: f32) -> Layer {
    let mut l = Layer::new(name.into(), LayerKind::Shape, name, color, 0., 2.);
    l.position = [x / 128., y / 128.];
    l.scale = [w / 128., h / 128.];
    l
}

fn outline(mut l: Layer, width: f32) -> Layer {
    l.stroke_enabled = true;
    l.stroke_color = l.color;
    l.stroke_width = width;
    l.fill_mode = FillMode::None;
    l
}

fn wave(width: f32) -> Layer {
    let mut l = Layer::new("Wave".into(), LayerKind::Drawing, "", MINT, 0., 2.);
    l.strokes.push(LayerStroke {
        color: l.color,
        size: width / 128.,
        points: (0..=96)
            .map(|i| {
                let u = i as f32 / 96.;
                [
                    (12. + 104. * u) / 128.,
                    (64. - 29. * (u * std::f32::consts::TAU).sin()) / 128.,
                ]
            })
            .collect(),
    });
    l
}

fn parts() -> Layer {
    let mut l = shape("Vector", MINT, 64., 64., 128., 128.);
    let contours = (0..9)
        .map(|i| {
            let x = 32. + 32. * (i % 3) as f32;
            let y = 32. + 32. * (i / 3) as f32;
            let points = [(x, y - 14.), (x + 12., y), (x, y + 14.), (x - 12., y)]
                .map(|(u, v)| [u / 128., v / 128.])
                .to_vec();
            Contour {
                smooth: true,
                points,
            }
        })
        .collect();
    l.vector = Some(Path {
        keys: vec![],
        contours,
    });
    l
}

fn text(key: &str) -> (Layer, Value) {
    let (sample, px, face, color, settings) = match key {
        "fontweight" => ("Aa", 65., Face::Lora, CHALK, json!({"weight":700})),
        "textpath" => (
            "Orbit",
            34.,
            Face::Bold,
            GOLD,
            json!({
                "start":[-56,36],"control1":[-32,-8],"control2":[32,-8],"end":[56,36]
            }),
        ),
        "texttransform" => (
            "Rise",
            42.,
            Face::ExtraBold,
            MINT,
            json!({
                "position":[0,-25],"rotation":-16,"curve":3,"useFillColor":true,"fillColor":"#ffb063"
            }),
        ),
        "textshake" => (
            "Buzz",
            36.,
            Face::Bold,
            CORAL,
            json!({"style":2,"spread":110,"amount":11}),
        ),
        "textblips" => ("ping...", 29., Face::MonoSemiBold, MINT, json!({"speed":7})),
        "textspacing" => (
            "A B\nC D",
            30.,
            Face::Bold,
            LILAC,
            json!({"letterspacing":0.26,"linespacing":1.35}),
        ),
        "textprogress" => (
            "Type",
            41.,
            Face::Bold,
            MINT,
            json!({"end":0.75,"cursor":3}),
        ),
        "countupdown" => ("10", 59., Face::MonoSemiBold, GOLD, json!({"offset":32})),
        "timecode" => ("00", 16., Face::MonoSemiBold, CHALK, json!({"frames":true})),
        "textrandomizer" => (
            "ABCD\nEFGH",
            33.,
            Face::MonoSemiBold,
            CORAL,
            json!({"amount":0.8,"charset":3,"seed":3}),
        ),
        _ => panic!("missing text demo for {key}"),
    };
    let mut l = Layer::new("Title".into(), LayerKind::Text, "Text", color, 0., 2.);
    l.text = sample.into();
    l.text_style.face = face;
    l.scale = [1., px / (128. * 0.36)];
    if key == "texttransform" {
        l.position[1] += 0.1;
    }
    (l, settings)
}

fn tile_state() -> EditorState {
    let mut p = Project::new(
        "native-tiles",
        "Example",
        128,
        128,
        FrameRate {
            numerator: 24,
            denominator: 1,
        },
    );
    p.duration_frames = 48;
    EditorState::new(p, None)
}

#[test]
fn native_shape_fills_follow_rotation_and_concave_edges() {
    let mut s = tile_state();
    let mut bar = shape("Rounded Rect", GOLD, 64., 64., 88., 28.);
    bar.rotation = 90.;
    s.layers = vec![bar];
    let image = render_state(&mut s, 0);
    assert_eq!(image[(64, 98)][3], 255);
    assert_eq!(image[(98, 64)][3], 0);

    // Sample both the solid body and the gap between neighboring arms.
    for (name, body, gap) in [
        ("Arrow", (64, 64), (55, 42)),
        ("Star", (64, 64), (43, 38)),
        ("Cross", (98, 64), (89, 39)),
    ] {
        s.layers = vec![shape(name, MINT, 64., 64., 100., 100.)];
        let image = render_state(&mut s, 0);
        assert_eq!(image[body][3], 255, "{name} body");
        assert_eq!(image[gap][3], 0, "{name} gap");
    }
}

fn example(key: &str, stage: Stage) -> (EditorState, u64) {
    let mut s = tile_state();
    let mut extra = Vec::new();
    let mut frame = 12;
    let (source, args) = match key {
        _ if stage == Stage::Text => text(key),
        _ if stage == Stage::Opacity => {
            // Staggered layer starts make the opacity envelope legible in a still.
            frame = 36;
            let params = match key {
                "fade" => json!({"fadeIn":1.4,"fadeOut":0}),
                "blink" => json!({"freq":2}),
                "pulseopacity" => json!({"freq":1,"strength":0.95}),
                "flicker" => json!({"freq":7,"mag":1,"seed":5}),
                _ => unreachable!(),
            };
            (shape("Rounded Rect", MINT, 19., 64., 12., 64.), params)
        }
        "movealongpath" => {
            extra.push(wave(3.));
            (
                shape("Arrow", GOLD, 64., 64., 40., 35.),
                json!({"progress":0.5}),
            )
        }
        "repeatalongpath" => {
            extra.push(wave(1.5));
            (
                shape("Rectangle", GOLD, 64., 64., 10., 19.),
                json!({
                    "count":12,"tangent":true,"rangeScale":0.68,"fillAmount":1,"fillColor":"#ff648e"
                }),
            )
        }
        "echo" => {
            let mut l = shape("Diamond", CORAL, 64., 64., 32., 58.);
            motion_keys(&mut l);
            l.transform_keyframes[1].time_sec = 0.5;
            l.transform_keyframes[1].rotation = 50.;
            (l, json!({"seconds":0.1,"count":5,"alpha":0.77}))
        }
        "scatterfield" => (
            shape("Sparkle", CHALK, 64., 64., 17., 17.),
            json!({
                "amount":40,"density":0.8,"size":0.98,"coloring":2,"color1":"#ffcc5c","color2":"#ff7692",
                "color3":"#817eff","lockLuminance":false,"seed":73,"slack":0.2,"angleVariance":0.22
            }),
        ),
        "repeat" => (
            shape("Rounded Rect", MINT, 31., 39., 36., 36.),
            json!({
                "count":6,"angle":14,"alpha":0.82,"offset":[12,9],"scale":0.92
            }),
        ),
        "linearrepeat" => (
            shape("Rounded Rect", GOLD, 20., 64., 11., 84.),
            json!({
                "count":6,"position":[88,0],"rangeScale":0.4,"fillAmount":1,"fillColor":"#fe6c87"
            }),
        ),
        "gridrepeat" => (
            shape("Diamond", MINT, 24., 24., 21., 21.),
            json!({
                "count":15,"position":[76,80],"stagger":4,"fillAmount":1,"fillColor":"#9478ff"
            }),
        ),
        "radialrepeat" => (
            shape("Arrow", GOLD, 64., 64., 22., 18.),
            json!({
                "count":12,"radius":41,"orientation":90,"rangeScale":0.5,"fillAmount":1,"fillColor":"#fc668e"
            }),
        ),
        "scatterrepeat" => (
            shape("Star", LILAC, 64., 64., 19., 19.),
            json!({
                "count":24,"radius":49,"randomRotation":80,"scatterSeed":24,"randomScale":0.35,
                "fillAmount":1,"fillColor":"#52e1cd"
            }),
        ),
        "growparts" => (parts(), json!({"progress":0.58,"depth":0.78})),
        "shakeparts" => (parts(), json!({"magnitude":11,"evolution":0.2})),
        "morphpath" => {
            extra.push(outline(shape("Star", BLUE, 64., 64., 106., 106.), 2.));
            (
                shape("Circle", GOLD, 64., 64., 71., 71.),
                json!({"progress":0.6}),
            )
        }
        "particles" => (
            shape("Circle", BLUE, 64., 64., 70., 70.),
            json!({"kind":6,"emitter":0,"rate":36,"size":0.6,"seed":21,
                   "layer":2,"lifetime":1.1,"direction":-90,"spread":360,"gravity":15,
                   "speed":70,"drag":0.1,"swirl":5,"sizeVariation":0.5,
                   "colorMode":1,"color":"#ff6087","color2":"#ffde59"}),
        ),
        "turbulentdisplace" => (
            shape("Circle", LILAC, 64., 64., 81., 81.),
            json!({"scale":1.9,"strength":0.89}),
        ),
        "stroketaper" => (wave(21.), json!({"start":0.48,"end":0.52,"squeeze":10})),
        "strokecolor" => (wave(13.), json!({"color":"#ff778b"})),
        "drawingprogress" => (
            outline(shape("Star", MINT, 64., 64., 92., 92.), 7.),
            json!({"end":0.78}),
        ),
        "timequant" => {
            frame = 22;
            let mut l = shape("Circle", GOLD, 64., 64., 30., 30.);
            motion_keys(&mut l);
            l.transform_keyframes[1].time_sec = 1.;
            for x in [32., 64., 96.] {
                extra.push(outline(shape("Circle", BLUE, x, 64., 28., 28.), 2.));
            }
            (l, json!({"stepsPerSecond":2}))
        }
        "parenthelper" => {
            extra.push(shape("Rectangle", BLUE, 64., 64., 99., 8.));
            (
                shape("Arrow", GOLD, 93., 64., 37., 32.),
                json!({"rotateMode":1}),
            )
        }
        "scaleassist" => {
            extra.push(outline(shape("Circle", BLUE, 64., 64., 61., 61.), 2.));
            (
                shape("Circle", MINT, 64., 64., 60., 60.),
                json!({"axis":3,"scale":1.72}),
            )
        }
        _ if stage == Stage::Transform => {
            let (name, color, params) = match key {
                "autoshake" => (
                    "Sparkle",
                    MINT,
                    json!({"mag":28,"freq":3,"angle":45,"seed":10}),
                ),
                "randomdisplace" => ("Star", CORAL, json!({"mag":38,"speed":4,"seed":2})),
                "randomjitter" => ("Diamond", GOLD, json!({"mag":26,"angle":-40,"seed":51})),
                "swing" => ("Arrow", MINT, json!({"a1":-52,"a2":52})),
                "spin" => ("Triangle", CORAL, json!({"rpm":19})),
                "pulsesize" => ("Sparkle", LILAC, json!({"maxsize":1.56})),
                "oscillate" => ("Circle", GOLD, json!({"mag":23,"angle":0})),
                "beatrotate" => ("Rounded Rect", GOLD, json!({"strength":35,"cover":false})),
                "beatzoom" => ("Star", MINT, json!({"strength":0.63})),
                "beatshake" => ("Heart", CORAL, json!({"strength":0.12})),
                _ => panic!("missing motion demo for {key}"),
            };
            if !key.starts_with("beat") {
                frame = 15;
            }
            let extent = if matches!(key, "spin" | "swing" | "beatrotate") {
                76.
            } else {
                58.
            };
            extra.push(outline(shape(name, BLUE, 64., 64., extent, extent), 2.));
            (shape(name, color, 64., 64., extent, extent), params)
        }
        _ => panic!("missing thumbnail scene for {key}"),
    };
    s.layers = vec![source];
    s.layers.extend(extra);
    s.select_layer(Some(s.layers[0].id.clone()));
    if key == "parenthelper" {
        let id = s.layers[1].id.clone();
        assert!(s.bind_selected(Some(&id), false));
        s.layers[1].rotation = -43.;
        s.layers.push(shape("Circle", MINT, 64., 64., 18., 18.));
    }
    assert!(add_catalog_effect(&mut s, key), "{key} {:?}", s.status);
    let e = &mut s.layers[0].effects[0];
    for (k, v) in args.as_object().unwrap() {
        assert!(e.parameters.contains_key(k), "{key} has no parameter {k}");
        e.parameters.insert(k.clone(), v.clone());
    }
    if stage == Stage::Opacity {
        let template = s.layers.pop().unwrap();
        for (i, height) in [42., 60., 76., 90., 76., 60., 42.].into_iter().enumerate() {
            let color = [BLUE, MINT, GOLD, CORAL, GOLD, MINT, BLUE][i];
            let x = 19. + 15. * i as f32;
            let mut l = shape("Rounded Rect", color, x, 64., 11., height);
            l.start_sec = 1.5 - i as f32 * 0.25;
            let mut e = template.effects[0].clone();
            e.id = crate::state::unique_id("effect");
            l.effects.push(e);
            s.layers.push(l);
        }
        s.select_layer(Some(s.layers[0].id.clone()));
    }
    (s, frame)
}

#[test]
#[ignore = "Rebuild native text, geometry, animation, stroke and rig examples in EXO_FX_OUTPUT"]
fn render_more_tiles() {
    let out = std::path::PathBuf::from(std::env::var_os("EXO_FX_OUTPUT").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let subset = std::env::var("EXO_FX_TILES").ok();
    let mut unchanged = Vec::new();
    for def in &crate::state::bundled_catalog().unwrap().definitions {
        let k = def.key.as_str();
        let Some(op) = stage(k) else { continue };
        if matches!(op, Stage::Backdrop | Stage::Raster)
            || matches!(k, "stabilizer" | "facetrack")
            || subset
                .as_ref()
                .is_some_and(|s| !s.split(',').any(|id| id == k))
        {
            continue;
        }
        let (mut s, frame) = example(k, op);
        if std::env::var_os("EXO_FX_MOTION").is_some() {
            let mut renderer = super::reopen(&mut s);
            renderer.state.seek_frame(frame as i64);
            super::motion_sheet(&out, k, renderer);
            continue;
        }
        let preview = render_state(&mut s, frame);
        for layer in &mut s.layers {
            layer.effects.clear();
        }
        let base = render_state(&mut s, frame);
        if preview == base || !preview.pixels().any(|p| p[3] > 0) {
            unchanged.push(k);
            continue;
        }
        preview.save(out.join(format!("{k}.png"))).unwrap();
    }
    assert!(
        unchanged.is_empty(),
        "unchanged or empty native previews {unchanged:?}"
    );
}
