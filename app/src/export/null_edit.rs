//! Reproducible tutorial edit. Three title cards at different depths, then
//! two linked Nulls taking turns to bring each card onto the focal plane.
use super::*;
use crate::{
    animation::Curve,
    archive,
    state::{unique_id, LayerKind, BACKGROUND_METADATA_KEY},
    text_tool::Face,
};
use egui::Color32;
use exomotion_shared::project::FrameRate;

type Card = (&'static str, f32, f32, [u8; 3], [u8; 3]);
const CARDS: [Card; 3] = [
    ("Dawn", 1.22, 1300., [255, 173, 123], [121, 38, 55]),
    ("Noon", 0.5, 300., [170, 233, 225], [14, 79, 90]),
    ("Dusk", -0.22, -400., [174, 172, 255], [45, 36, 103]),
];

fn edit() -> Project {
    let mut p = Project::new(
        unique_id("daylight"),
        "Daylight / Null study",
        960,
        540,
        FrameRate {
            numerator: 30,
            denominator: 1,
        },
    );
    p.duration_frames = 150;
    p.metadata.insert(
        BACKGROUND_METADATA_KEY.into(),
        serde_json::json!([15, 18, 28, 255]),
    );
    let mut s = EditorState::new(p, None);
    for (index, (title, x, z, bg, ink)) in CARDS.into_iter().enumerate() {
        let mut add = |name: &str,
                       shape: &str,
                       offset: [f32; 2],
                       scale: [f32; 2],
                       rgb: [u8; 3],
                       text: Option<String>| {
            let kind = if text.is_some() {
                LayerKind::Text
            } else {
                LayerKind::Shape
            };
            s.add_layer(kind, name, shape, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            let l = s.selected_mut().unwrap();
            l.name = format!("{title} / {name}");
            l.end_sec = 5.;
            l.position = [x + offset[0], 0.5 + offset[1]];
            l.z = z;
            l.scale = scale;
            if let Some(t) = text {
                l.text = t;
                l.text_style.face = if name == "Title" {
                    Face::Lora
                } else {
                    Face::MonoSemiBold
                };
            }
        };
        add("Paper", "Rectangle", [0., 0.], [0.64, 0.76], bg, None);
        add(
            "Sun",
            "Circle",
            [0.155, -0.09],
            [0.195, 0.195 * 16. / 9.],
            [255, 248, 219],
            None,
        );
        if index == 2 {
            add(
                "Eclipse",
                "Circle",
                [0.12, -0.125],
                [0.17, 0.17 * 16. / 9.],
                bg,
                None,
            );
        }
        add("Horizon", "Rectangle", [0., 0.09], [0.54, 0.006], ink, None);
        add(
            "Title",
            "Text",
            [-0.145, -0.009],
            [0.31, 0.35],
            ink,
            Some(title.into()),
        );
        add(
            "Index",
            "Text",
            [-0.19, -0.26],
            [0.22, 0.078],
            ink,
            Some(format!("0{}  /  03", index + 1)),
        );
        add(
            "Distance",
            "Text",
            [0.18, 0.25],
            [0.24, 0.08],
            ink,
            Some(format!("Z  {z:+.0}")),
        );
    }
    s.select_siblings(s.layers.iter().map(|l| l.id.clone()).collect())
        .unwrap();
    let curve = Curve::Cubic([0.65, 0., 0.24, 1.]);
    for (name, from, to, start, end) in [
        (
            "Null 1 / Dawn to Noon",
            0.5,
            2.25,
            [-0.22, -1300.],
            [0.5, -300.],
        ),
        ("Null 2 / Noon to Dusk", 2.75, 4.5, [0.5, 0.], [1.22, 700.]),
    ] {
        assert!(s.new_null_parent());
        s.layers[0].name = name.into();
        for (t, [x, z]) in [(from, start), (to, end)] {
            s.seek(t);
            s.layers[0].position[0] = x;
            s.layers[0].z = z;
            inspector::keyframe(&mut s);
        }
        s.layers[0].transform_keyframes[0].curve = Some(curve);
    }
    s.seek(0.);
    s.sync_project().unwrap();
    s.project
}

#[test]
fn stacked_nulls_reopen_and_render_front_to_back() {
    let zip = archive::zip(&edit()).unwrap();
    let restored = archive::read(&zip).unwrap();
    let mut renderer = Renderer::new(restored).unwrap();
    for (t, i) in [(0., 0), (2.5, 1), (4.9, 2), (0., 0)] {
        renderer.state.seek(t);
        let frame = rig::Frame::new(&renderer.state);
        let card = |idx: usize| {
            renderer
                .state
                .layers
                .iter()
                .find(|l| l.name == format!("{} / Paper", CARDS[idx].0))
                .unwrap()
        };
        assert_eq!(frame.behind_camera(card(2)), i == 0);
        assert!(!frame.behind_camera(card(i)));
        let image = renderer.render().unwrap();
        // These objects start entirely outside the local canvas on the first
        // and last cards. Clip them only *after* the Null brings them into view.
        let title_ink = image
            .enumerate_pixels()
            .filter(|(x, y, p)| {
                (208..470).contains(x) && (212..303).contains(y) && p.0[..3] == CARDS[i].4
            })
            .count();
        assert!(title_ink > 150, "missing title at {t}");
        let sun = image.get_pixel(695, 220).0;
        assert_eq!(&sun[..3], &[255, 248, 219], "missing sun at {t}");
        assert_eq!(&image.get_pixel(290, 193).0[..3], &CARDS[i].3, "time {t}");
    }
}

#[test]
fn scaled_output_keeps_nested_null_bindings_in_design_space() {
    let project = edit();
    for (width, height) in [(480, 270), (240, 135)] {
        let mut renderer = Renderer::at_size(project.clone(), (width, height)).unwrap();
        for (t, i) in [(0., 0), (2.5, 1), (4.9, 2), (0., 0)] {
            renderer.state.seek(t);
            let image = renderer.render().unwrap();
            assert_eq!(image.dimensions(), (width, height));
            let sample = |x, y| image.get_pixel(x * width / 960, y * height / 540).0;
            assert_eq!(&sample(290, 193)[..3], &CARDS[i].3, "paper at {t}");
            assert_eq!(&sample(695, 220)[..3], &[255, 248, 219], "sun at {t}");
        }
    }
}

#[test]
#[ignore = "writes the editable example and native preview to EXOMOTION_EXAMPLE_DIR"]
fn export_null_example() {
    let dest = std::path::PathBuf::from(std::env::var_os("EXOMOTION_EXAMPLE_DIR").unwrap());
    std::fs::create_dir_all(&dest).unwrap();
    let zip = archive::zip(&edit()).unwrap();
    std::fs::write(dest.join("Daylight-Null.zip"), &zip).unwrap();
    let project = archive::read(&zip).unwrap();
    let xml = archive::xml(&project).unwrap();
    assert_eq!(archive::local_xml(&xml).unwrap().id, project.id);
    std::fs::write(dest.join("Daylight-Null.xml"), xml).unwrap();
    native::write_frames(
        project,
        Format::Mp4,
        &dest.join("Daylight-Null.mp4"),
        |_| Ok(()),
    )
    .unwrap();
}
