//! Original asymmetric fixtures. These tests cross the actual asset importer,
//! project serializer and compositor, including the MP4 decoder when available.
use super::*;
use crate::inspector::add_catalog_effect;
use base64::{engine::general_purpose::STANDARD, Engine};
use exomotion_shared::project::{FrameRate, Interpolation, Keyframe};
use image::{Rgba, RgbaImage};

fn chart(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let u = x as f32 / w as f32;
        let v = y as f32 / h as f32;
        let dist = |a: f32, b: f32| (u - a).hypot(v - b);
        let c = if u < 0.125 && v < 0.125 {
            [0, 0, 0, 0]
        } else if u < 0.25 && v > 0.75 {
            [200, 40, 80, 128]
        } else if dist(0.74, 0.28) < 0.147 {
            [255, 207, 75, 255]
        } else if v > 0.84 && u > 0.48 {
            if ((x / 5) ^ (y / 5)) & 1 == 1 {
                [245, 239, 220, 255]
            } else {
                [14, 20, 42, 255]
            }
        } else if dist(0.50, 0.5) < 0.16 {
            [64, 100, 144, 255]
        } else if v > 0.84 - 0.42 * (1. - (u - 0.33).abs() * 2.5) {
            [31, 205, 180, 255]
        } else if v > 0.92 - 0.34 * (1. - (u - 0.76).abs() * 4.) {
            [55, 86, 188, 255]
        } else if u > 0.17 && u < 0.23 && v > 0.13 && v < 0.32 {
            [0, 255, 0, 255]
        } else {
            [(32. + 160. * u) as u8, (16. + 50. * v) as u8, 110, 255]
        };
        Rgba(c)
    })
}
fn png(im: &RgbaImage) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(vec![]);
    im.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}
pub(crate) fn fixture(w: u32, h: u32, mp4: Option<Vec<u8>>) -> EditorState {
    let source = if let Some(bytes) = mp4 {
        ("video/mp4", "chart.mp4", bytes)
    } else {
        ("image/png", "chart.png", png(&chart(w, h)))
    };
    media_fixture(w, h, source)
}

fn media_fixture(w: u32, h: u32, (mime, name, data): (&str, &str, Vec<u8>)) -> EditorState {
    let mut p = Project::new(
        "fx-check",
        "FX",
        w,
        h,
        FrameRate {
            numerator: 24,
            denominator: 1,
        },
    );
    p.duration_frames = 48;
    let mut s = EditorState::new(p, None);
    let asset = crate::media::Asset::from_url(
        name,
        &format!("data:{mime};base64,{}", STANDARD.encode(data)),
    )
    .unwrap();
    let id = asset.insert(&egui::Context::default(), &mut s).unwrap();
    s.select_layer(Some(id));
    s
}
pub(crate) fn render_state(s: &mut EditorState, frame: u64) -> image::RgbaImage {
    let mut r = reopen(s);
    r.state.seek_frame(frame as i64);
    r.render().unwrap()
}
fn reopen(s: &mut EditorState) -> Renderer {
    s.sync_project().unwrap();
    Renderer::new(serde_json::from_slice(&serde_json::to_vec(&s.project).unwrap()).unwrap())
        .unwrap()
}
fn exposure_check(mut s: EditorState) {
    let mut base = reopen(&mut s);
    let im = base.render().unwrap();
    let input = im[(48, 48)];
    assert!(input[0].abs_diff(64) <= 6 && input[3] == 255, "{input:?}");
    assert!(add_catalog_effect(&mut s, "exposure"));
    let mut r = reopen(&mut s);
    assert_eq!(r.render().unwrap()[(48, 48)], input);
    for (key, value) in [("exposure", 1.), ("gamma", 2.), ("offset", 0.125)] {
        let e = &mut r.state.layers[0].effects[0];
        e.parameters.clear();
        e.parameters.insert(key.into(), value.into());
        let out = r.render().unwrap()[(48, 48)];
        for i in 0..3 {
            let c = input[i] as f64;
            let expected = match key {
                "exposure" => c * 2.,
                "gamma" => (c * 255.).sqrt(),
                _ => c + 255. / 8.,
            };
            assert!(
                out[i].abs_diff(expected.round() as u8) <= 1,
                "{key} {input:?} -> {out:?}"
            );
        }
        assert_eq!(out[3], 255);
    }
    r.state.layers[0].effects[0].enabled = false;
    assert_eq!(r.render().unwrap()[(48, 48)], input);
}
#[test]
fn exposure_png_pixels() {
    exposure_check(fixture(96, 96, None))
}
#[test]
fn exposure_decoded_mp4_pixels() {
    exposure_check(chart_clip());
}
pub(crate) fn chart_clip() -> EditorState {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("chart.mp4");
    chart(96, 96).save(dir.path().join("chart.png")).unwrap();
    let status = std::process::Command::new("ffmpeg")
        .current_dir(dir.path())
        .args([
            "-v",
            "error",
            "-loop",
            "1",
            "-i",
            "chart.png",
            "-frames:v",
            "12",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
            "chart.mp4",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    fixture(96, 96, Some(std::fs::read(file).unwrap()))
}
#[test]
fn rectangular_average_and_layer_time() {
    // At 100x60 and strength 0.5 the window spans 11x7 sample centres.
    let mut s = fixture(100, 60, None);
    let before = reopen(&mut s).render().unwrap();
    assert!(add_catalog_effect(&mut s, "boxblur"));
    s.undo();
    assert!(s.layers[0].effects.is_empty());
    s.redo();
    let e = &mut s.layers[0].effects[0];
    e.effect_type = "com.alightcreative.effects.boxblur3".into();
    e.keyframes.insert(
        "strength".into(),
        [0., 1.]
            .into_iter()
            .enumerate()
            .map(|(i, v)| Keyframe {
                curve: None,
                frame: i as u64 * 24,
                value: v.into(),
                interpolation: Interpolation::Linear,
            })
            .collect(),
    );
    let mut r = reopen(&mut s);
    for (frame, rx, ry) in [(0, 0, 0), (12, 5, 3), (24, 10, 6), (12, 5, 3)] {
        r.state.seek_frame(frame);
        let after = r.render().unwrap();
        for (x, y) in [(62, 18), (38, 33), (72, 30)] {
            let mut sum = [0u32; 4];
            for j in y - ry..=y + ry {
                for i in x - rx..=x + rx {
                    for (s, c) in sum.iter_mut().zip(before[(i, j)].0) {
                        *s += c as u32;
                    }
                }
            }
            for (s, c) in sum.into_iter().zip(after[(x, y)].0) {
                let target = (s as f32 / ((rx * 2 + 1) * (ry * 2 + 1)) as f32).round() as u8;
                assert!(
                    target.abs_diff(c) <= 2,
                    "{frame} at {x} {y} expected {target}, got {c}"
                );
            }
        }
    }
}
#[test]
fn order_and_mattes() {
    let mut s = fixture(96, 96, None);
    assert!(add_catalog_effect(&mut s, "exposure"));
    s.layers[0].effects[0]
        .parameters
        .insert("exposure".into(), 1.into());
    assert!(add_catalog_effect(&mut s, "invert"));
    let mut r = reopen(&mut s);
    assert_eq!(r.render().unwrap()[(48, 48)].0, [127, 55, 0, 255]);
    r.state.layers[0].effects.reverse();
    assert_eq!(r.render().unwrap()[(48, 48)].0, [255, 255, 222, 255]);
    s.layers[0].effects.clear();
    assert!(add_catalog_effect(&mut s, "chromakey"));
    let img = reopen(&mut s).render().unwrap();
    assert_eq!(img[(19, 20)][3], 0);
    assert_eq!(img[(48, 48)][3], 255);
    assert_eq!(img[(6, 6)][3], 0);
    assert_eq!(img[(13, 84)][3], 128);
}
// Distinct subjects for the featured tiles and wide category banners.
// Generated offline only. The compositor applies the effect to each source.
type BrowserPixel = fn(f32, f32) -> [u8; 4];
fn browser_source(key: &str) -> Option<BrowserPixel> {
    Some(match key {
        "brightnesscontrast" => |x, y| {
            if y > 0.78 - 0.15 * (4. * x + 0.9).sin() {
                [27, 32, 77, 255]
            } else if y > 0.61 + 0.09 * (8. * x).sin() {
                [111, 52, 111, 255]
            } else if y > 0.48 + 0.1 * (6. * x - 2.).sin() {
                [191, 90, 105, 255]
            } else if (x - 0.62).hypot(y - 0.39) < 0.19 {
                [255, 234, 173, 255]
            } else {
                [(130. + 220. * y) as u8, (67. + 155. * y) as u8, 125, 255]
            }
        },
        "chromakey" => |x, y| {
            let dx = (x - 0.5).abs();
            if (dx - 0.13).hypot((y - 0.55) * 1.3) < 0.062 {
                [255, 205, 68, 255]
            } else if dx.hypot((y - 0.55) * 1.14) < 0.33
                || (0.14..0.52).contains(&y) && (dx - 0.28).abs() < (y - 0.14) * 0.46
            {
                [22, 28, 48, 255]
            } else {
                [0, 255, 0, 255]
            }
        },
        "directionalblur" => |x, y| {
            let r = (x - 0.62).hypot(y - 0.5);
            if r < 0.25 {
                [255, (225. - 165. * y) as u8, 42, 255]
            } else if (x - 0.29).abs() < 0.23 && (y - 0.5).abs() < 0.16 && (60. * y).sin() > 0.52 {
                [87, 210, 251, 255]
            } else {
                [15, 51, (99. + 100. * x) as u8, 255]
            }
        },
        "electricedges" => |x, y| {
            if (x - 0.5).abs() + (y - 0.5).abs() < 0.36 {
                [70, 34, 170, 255]
            } else {
                [0; 4]
            }
        },
        "wavewarp" => |x, y| {
            if (25. * x + 5. * y).cos() > 0. {
                [255, 208, 142, 255]
            } else {
                [199, 49, 83, 255]
            }
        },
        "starfield" => |x, y| [9, 16, (36. + 85. * (1. - x) * y) as u8, 255],
        "cube" => |x, y| {
            if (x - 0.5).hypot(y - 0.5) < 0.28 {
                [238, 252, 255, 255]
            } else {
                [15, (96. + 95. * y) as u8, 196, 255]
            }
        },
        "dissolve" => |x, y| [(235. - 120. * x) as u8, 59, (116. + 110. * y) as u8, 255],
        _ => return None,
    })
}

/// Render a complete effect-strength sweep with the real compositor. The
/// publication pack must contain only ExoMotion's own fixture artwork.
fn motion_sheet(out: &std::path::Path, key: &str, mut renderer: Renderer) {
    let dest = out.join("motion");
    std::fs::create_dir_all(&dest).unwrap();
    let mut sheet = RgbaImage::new(4 * 64, 2 * 64);
    let mut first = None;
    for (step, gain) in [0., 0.15, 0.5, 0.85, 1.].into_iter().enumerate() {
        for layer in &mut renderer.state.layers {
            for effect in &mut layer.effects {
                effect.enabled = gain > 0.;
                effect.strength = gain;
            }
        }
        // Time Quantization changes key sampling, before rasterization.
        renderer.state.seek(renderer.state.playhead_sec);
        let mut frame = renderer.render().unwrap();
        // Show keyed pixels and edge alpha against a neutral backing.
        if matches!(key, "chromakey" | "electricedges" | "dissolve" | "cube") {
            let mut backing = RgbaImage::from_fn(frame.width(), frame.height(), |x, y| {
                Rgba(if key != "chromakey" {
                    [21, 26, 47, 255]
                } else if (x / 12 + y / 12) % 2 == 0 {
                    [239, 243, 247, 255]
                } else {
                    [194, 203, 215, 255]
                })
            });
            image::imageops::overlay(&mut backing, &frame, 0, 0);
            frame = backing;
        }
        // The low-memory and loading fallback must show the same subject.
        if step == 4 && browser_source(key).is_some() {
            frame.save(out.join(format!("{key}.png"))).unwrap();
        }
        let tile = image::imageops::thumbnail(&frame, 64, 64);
        if step == 0 {
            first = Some(tile.clone());
        }
        if step == 4 && first.as_ref() == Some(&tile) {
            eprintln!("No visible sweep for {key}");
            return;
        }
        for cell in [step, 8 - step] {
            if cell < 8 {
                image::imageops::replace(
                    &mut sheet,
                    &tile,
                    (cell % 4 * 64) as i64,
                    (cell / 4 * 64) as i64,
                );
            }
        }
    }
    sheet.save(dest.join(format!("{key}.png"))).unwrap();
}

#[test]
#[ignore = "Rebuild offline thumbnails and write the native demo into EXO_FX_OUTPUT"]
fn render_examples() {
    let out = std::path::PathBuf::from(std::env::var_os("EXO_FX_OUTPUT").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let mut s = fixture(128, 128, None);
    let mut renderer = reopen(&mut s);
    let source = renderer.render().unwrap();
    source.save(out.join("source.png")).unwrap();
    let keys: Vec<_> = s
        .effect_catalog
        .as_ref()
        .unwrap()
        .definitions
        .iter()
        .filter(|d| {
            exomotion_shared::effect_runtime::stage(&d.key)
                == Some(exomotion_shared::effect_runtime::Stage::Raster)
        })
        .map(|d| d.key.clone())
        .collect();
    let subset = std::env::var("EXO_FX_TILES").ok();
    for k in keys {
        if subset
            .as_ref()
            .is_some_and(|s| !s.split(',').any(|id| id == k))
        {
            continue;
        }
        let motion = std::env::var_os("EXO_FX_MOTION").is_some();
        if motion {
            s = match browser_source(&k) {
                Some(pixel) => {
                    let image = RgbaImage::from_fn(128, 128, |x, y| {
                        Rgba(pixel(x as f32 / 128., y as f32 / 128.))
                    });
                    media_fixture(128, 128, ("image/png", "subject.png", png(&image)))
                }
                None => fixture(128, 128, None),
            };
        }
        s.layers[0].effects.clear();
        s.undo_stack.clear();
        assert!(add_catalog_effect(&mut s, &k));
        let changes: &[(&str, f32)] = match k.as_str() {
            "brightnesscontrast" if motion => &[("brightness", 0.14), ("contrast", 0.42)],
            "wavewarp" if motion => &[("a1d", 90.), ("m1", 56.), ("m2", 10.)],
            "directionalblur" if motion => &[("strength", 0.33)],
            "rastertransform" => &[("scale", 0.65), ("angle", 25.), ("fill", 0.22)],
            "smoothedges" => &[("strength", 0.3)],
            "voronoicells" => &[("lineWidth", 0.12)],
            "hexgrid" => &[("size", 21.), ("colorMode", 4.), ("alpha", 0.85)],
            "hexagontilerotate" => &[("size", 30.), ("rotate", 80.)],
            "hexagontileshift" => &[("size", 22.), ("strength", 0.17)],
            "polar" => &[("feather", 8.), ("repeat", 2.)],
            "fractalridges" => &[("scale", 2.4), ("evolution", 4.5), ("octaves", 7.)],
            "tiles" => &[("zoom", 2.6), ("angle", 25.)],
            "stretchaxis" => &[("scale", 1.6), ("angle", 35.)],
            "pixelate" => &[("size", 12.)],
            "rays" => &[("intensity", 3.), ("strength", 1.), ("threshold", 0.35)],
            "longshadow" | "radialshadow" => &[("alpha", 0.95), ("fill", 0.45)],
            "colorbalance" => &[("crMid", 85.)],
            "channelremaphsv" => &[("sat", 5.)],
            "fillbehind" => &[("fgScale", 0.68), ("bgScale", 1.4)],
            "lightglow" => &[("threshold", 0.25), ("intensity", 2.)],
            "spillclean" => &[("strength", 0.12)],
            "mattechoker" => &[("choke", 12.), ("feather", 0.6)],
            "grid" => &[("width", 0.025)],
            "replacecolor" => &[("threshold", 0.95)],
            "channelmixer" => &[("gamma", 1.8)],
            "stretch" => &[("stretch", 32.)],
            "rgbgamma" => &[("blueGamma", 2.5), ("redGamma", 0.4)],
            "exposure" => &[("exposure", 1.)],
            "channelremap" => &[("red", 2.), ("blue", 0.)],
            "saturationvibrance" => &[("saturation", -1.)],
            "hueshift" => &[("hue", 120.)],
            "temperature" => &[("temperature", 3.)],
            "highlightshadow" => &[("shadows", 2.)],
            "lumakey" => &[("lowThreshold", 0.4)],
            "wipe" => &[("angle", 30.), ("start", 0.43)],
            "hsl" => &[("redHue", 65.), ("blueHue", 55.)],
            "coloradjust" => &[("saturation", 0.15)],
            "contourlines" => &[("fill", 0.18), ("count", 5.)],
            "crop" => &[("left", 0.3)],
            "fracture3d" => &[("progress", 0.10), ("force", 70.)],
            "lightsweep" => &[("width", 16.), ("softness", 14.), ("intensity", 0.7)],
            "flip" => &[("angle", 47.), ("axis", 15.)],
            "bend" => &[("amount", 90.)],
            "squeeze" => &[("strength", 0.7)],
            "unsharpmask" => &[("threshold", 0.), ("strength", 0.6), ("amount", 2.)],
            "gaussianblur" | "boxblur" => &[("strength", 0.45)],
            _ => &[],
        };
        for &(id, x) in changes {
            s.layers[0].effects[0]
                .parameters
                .insert(id.into(), x.into());
        }
        if matches!(
            k.as_str(),
            "box" | "hollowbox" | "cube" | "ring" | "cross" | "pyramid"
        ) {
            let params = &mut s.layers[0].effects[0].parameters;
            params.insert("rotate".into(), serde_json::json!([22., 30., 6.]));
            params.insert("position".into(), serde_json::json!([0., 0.]));
            params.insert("scale".into(), 2.1.into());
        }
        if matches!(k.as_str(), "viewer360" | "reorient360" | "vrcombined") {
            let params = &mut s.layers[0].effects[0].parameters;
            params.insert("rotate".into(), serde_json::json!([24., 55., -15.]));
            if k == "vrcombined" {
                params.insert("flatten".into(), true.into());
                params.insert("dist".into(), 0.5.into());
                params.insert("w".into(), 9.into());
            }
        }
        if k == "offset" {
            s.layers[0].effects[0]
                .parameters
                .insert("offset".into(), serde_json::json!([37., -26.]));
        }
        if k == "colorize" || k == "colorwheels" {
            s.layers[0].effects[0].parameters.insert(
                (if k == "colorize" { "tint" } else { "gain" }).into(),
                serde_json::json!([35, 0.9, 0.1]),
            );
        }
        let mut example = reopen(&mut s);
        if k == "datamosh" {
            example.state.seek_frame(9);
        }
        if k == "motionblur" || k == "shutterblur" {
            motion_keys(&mut example.state.layers[0]);
            example.state.seek_frame(3);
        }
        if std::env::var_os("EXO_FX_MOTION").is_some() {
            motion_sheet(&out, &k, example);
            continue;
        }
        let preview = example.render().unwrap();
        if preview == source {
            eprintln!("unchanged {k}");
        }
        preview.save(out.join(format!("{k}.png"))).unwrap();
        let def = s.effect_catalog.as_ref().unwrap().get(&k).unwrap();
        let duration = s.layers[0].end_sec - s.layers[0].start_sec;
        for preset in crate::inspector::effect_browser::presets(def, duration) {
            s.layers[0].effects.clear();
            crate::inspector::effect_browser::apply(&mut s, &k, &preset);
            let mut r = reopen(&mut s);
            let t = if preset.code == "TO" {
                duration - 0.25
            } else {
                0.25
            };
            r.state.seek(t);
            let frame = r.render().unwrap();
            if !preset.code.is_empty() {
                assert_ne!(frame, source, "{k} {}", preset.code);
            }
            frame
                .save(out.join(format!("{k}@{}.png", preset.code)))
                .unwrap();
        }
    }
    for key in [
        "maskblur",
        "glass",
        "ominoglass",
        "displacementmap",
        "polardisplacement",
        "liquidglass",
        "difference",
        "differencematte",
        "backdrop",
        "fringeclean",
        "magnifybackground",
        "bumpmap2",
    ] {
        if subset
            .as_ref()
            .is_some_and(|s| !s.split(',').any(|id| id == key))
        {
            continue;
        }
        let mut example = backdrop_fixture(128, key);
        let standard = reopen(&mut example).render().unwrap();
        standard.save(out.join(format!("{key}@.png"))).unwrap();
        if key == "displacementmap" {
            example.layers[0].effects[0]
                .parameters
                .insert("offset".into(), serde_json::json!([28, 10]));
        }
        if key == "polardisplacement" {
            example.layers[0].effects[0]
                .parameters
                .insert("angle".into(), 55.into());
        }
        if key == "magnifybackground" {
            example.layers[0].effects[0]
                .parameters
                .insert("scale".into(), 2.into());
        }
        if key == "backdrop" {
            assert!(add_catalog_effect(&mut example, "invert"));
        }
        if std::env::var_os("EXO_FX_MOTION").is_some() {
            // The fixture mask is red. Use a threshold that actually reveals
            // part of the background instead of keeping the entire mask.
            if key == "differencematte" {
                example.layers[0].effects[0]
                    .parameters
                    .insert("threshold".into(), 0.5.into());
            }
            motion_sheet(&out, key, reopen(&mut example));
            continue;
        }
        reopen(&mut example)
            .render()
            .unwrap()
            .save(out.join(format!("{key}.png")))
            .unwrap();
    }
    if subset.is_some() || std::env::var_os("EXO_FX_MOTION").is_some() {
        return;
    }
    let mut s = fixture(320, 180, None);
    for (name, param, vals) in [
        ("exposure", "gamma", [1., 2., 1., 1.]),
        ("boxblur", "strength", [0., 0., 0.8, 0.]),
        ("hueshift", "hue", [0., 0., 0., 150.]),
    ] {
        assert!(add_catalog_effect(&mut s, name));
        s.layers[0].effects.last_mut().unwrap().keyframes.insert(
            param.into(),
            [0, 16, 32, 47]
                .into_iter()
                .zip(vals)
                .map(|(frame, v)| Keyframe {
                    curve: None,
                    frame,
                    value: v.into(),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
    }
    let mut r = reopen(&mut s);
    for f in [0, 16, 32, 47] {
        r.state.seek_frame(f);
        r.render()
            .unwrap()
            .save(out.join(format!("preview-{f}.png")))
            .unwrap();
    }
    let start = std::time::Instant::now();
    let tmp = tempfile::tempdir_in(&out).unwrap();
    let video = tmp.path().join("effects.mp4");
    native::write_frames(s.project, Format::Mp4, &video, |_| Ok(())).unwrap();
    std::fs::rename(video, out.join("effects.mp4")).unwrap();
    eprintln!("48 frame export {:.3}s", start.elapsed().as_secs_f64());
}

#[test]
fn timed_geometry_text_and_stroke_cases() {
    use crate::{
        motion_effects::animated,
        state::{LayerKind, LayerStroke},
    };
    let mut s = fixture(96, 96, None);
    let canvas = egui::vec2(96., 96.);
    s.add_layer(LayerKind::Text, "Title", "Text", egui::Color32::WHITE);
    s.layers[0].text = "ABC 12".into();
    s.layers[0].start_sec = 0.5;
    s.layers[0].end_sec = 2.;
    for (name, params, want) in [
        (
            "textprogress",
            serde_json::json!({"end":0.5,"cursor":1}),
            "ABC_",
        ),
        (
            "countupdown",
            serde_json::json!({"offset":-2,"scale":2}),
            "ABC 22",
        ),
        ("timecode", serde_json::json!({"rel":true}), "00:00:00:12"),
        (
            "textrandomizer",
            serde_json::json!({"amount":1,"charset":6}),
            "*** **",
        ),
    ] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, name));
        s.layers[0].effects[0]
            .parameters
            .extend(params.as_object().unwrap().clone());
        let l = animated(&s.layers[0], 1., 24., canvas).unwrap();
        assert_eq!(l.text, want, "{name}");
        assert_eq!(s.layers[0].text, "ABC 12");
    }
    s.layers[0].effects.clear();
    assert!(add_catalog_effect(&mut s, "spin"));
    assert!(add_catalog_effect(&mut s, "blink"));
    let l = animated(&s.layers[0], 0.75, 24., canvas).unwrap();
    assert_eq!(l.rotation, 90.);
    assert_eq!(l.opacity, 0.);
    let l = animated(&s.layers[0], 1., 24., canvas).unwrap();
    assert_eq!(l.rotation, 180.);
    assert_eq!(l.opacity, 1.);
    s.add_layer(LayerKind::Drawing, "Pen", "Drawing", egui::Color32::WHITE);
    s.layers[0].strokes.push(LayerStroke {
        points: vec![[0., 0.], [0.25, 0.], [1., 0.]],
        color: [255; 4],
        size: 0.01,
    });
    assert!(add_catalog_effect(&mut s, "drawingprogress"));
    s.layers[0].effects[0]
        .parameters
        .insert("end".into(), 0.5.into());
    assert!(add_catalog_effect(&mut s, "strokecolor"));
    let l = animated(&s.layers[0], 0., 24., canvas).unwrap();
    assert_eq!(l.strokes[0].points.last(), Some(&[0.5, 0.]));
    assert_eq!(l.strokes[0].color, [45, 30, 246, 255]);
}
#[test]
fn repeat_offsets_and_cumulative_opacity() {
    let mut s = fixture(96, 96, None);
    s.layers.clear();
    s.add_layer(
        crate::state::LayerKind::Shape,
        "Dot",
        "Rectangle",
        egui::Color32::WHITE,
    );
    s.layers[0].scale = [0.1, 0.1];
    s.layers[0].position = [0.25, 0.5];
    assert!(add_catalog_effect(&mut s, "repeat"));
    let e = &mut s.layers[0].effects[0];
    e.parameters.insert("count".into(), 2.into());
    e.parameters
        .insert("offset".into(), serde_json::json!([24, 0]));
    e.parameters.insert("alpha".into(), 0.5.into());
    let im = reopen(&mut s).render().unwrap();
    for (x, alpha) in [(24, 255), (48, 128), (72, 64), (84, 0)] {
        assert_eq!(im[(x, 48)][3], alpha, "x={x}");
    }
}
#[test]
fn channels_threshold_gradient_and_rgb_gamma() {
    let mut s = fixture(96, 96, None);
    for (key, id, v, want) in [
        (
            "channelremap",
            "blue",
            serde_json::json!(0),
            [64, 100, 64, 255],
        ),
        (
            "threshold",
            "threshold",
            serde_json::json!(0.5),
            [0, 0, 0, 255],
        ),
        ("threshold", "threshold", serde_json::json!(0.2), [255; 4]),
        (
            "solid",
            "color",
            serde_json::json!("#ffaabbcc"),
            [170, 187, 204, 255],
        ),
        (
            "rgbgamma",
            "redGamma",
            serde_json::json!(2),
            [128, 100, 144, 255],
        ),
        (
            "saturationvibrance",
            "saturation",
            serde_json::json!(-1),
            [94, 94, 94, 255],
        ),
        (
            "gradientmap",
            "color2",
            serde_json::json!("#ffee5533"),
            [238, 85, 51, 255],
        ),
        ("lumakey", "highThreshold", serde_json::json!(0.25), [0; 4]),
        ("wipe", "end", serde_json::json!(0.25), [0; 4]),
        (
            "posterize",
            "levels",
            serde_json::json!(4),
            [64, 64, 128, 255],
        ),
    ] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, key));
        s.layers[0].effects[0].parameters.insert(id.into(), v);
        let img = reopen(&mut s).render().unwrap();
        assert_eq!(img[(48, 48)].0, want, "{key}");
    }
}
#[test]
fn directional_kernel_gaussian_mass_and_inner_alpha() {
    use crate::pixel_effects::{process, Grid};
    let mut s = fixture(100, 100, None);
    let mut dot = RgbaImage::new(100, 100);
    dot[(50, 50)] = Rgba([255; 4]);
    let grid = Grid {
        canvas: Vec2::splat(100.),
        fps: 24.,
        origin: Vec2::ZERO,
        unit: 1.,
        content: Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.)),
    };
    for k in [
        "directionalblur",
        "gaussianblur",
        "innerblur",
        "feather",
        "spinstreaks",
        "linearstreaks",
        "zoomstreaks",
    ] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, k));
        let mut out = dot.clone();
        process(&mut out, &s.layers[0], 0., grid);
        match k {
            "directionalblur" => {
                assert!(out[(54, 50)][3] > 0);
                assert_eq!(out[(50, 54)][3], 0);
            }
            "gaussianblur" => {
                assert!(out[(50, 50)][3] > out[(51, 50)][3]);
                assert_eq!(out[(51, 50)], out[(50, 51)]);
                let sum: u32 = out.pixels().map(|p| p[3] as u32).sum();
                assert!(sum.abs_diff(255) < 10);
            }
            "innerblur" => assert!(out.pixels().zip(dot.pixels()).all(|(o, i)| o[3] == i[3])),
            "feather" => assert!((1..255).contains(&out[(50, 50)][3]) && out[(51, 50)][3] > 0),
            "linearstreaks" => assert!(out[(54, 50)][3] >= 120 && out[(50, 54)][3] == 0),
            _ => assert!(out[(50, 50)][3] > 200),
        }
    }
}

fn motion_keys(l: &mut crate::state::Layer) {
    l.transform_keyframes = [(0., 0.25), (0.25, 0.75)]
        .map(|(t, x)| crate::state::TransformKeyframe {
            channel: Default::default(),
            curve: None,
            time_sec: l.start_sec + t,
            shape: l.shape.clone(),
            position: [x, 0.5],
            z: 0.,
            scale: l.scale,
            rotation: 0.,
            orbit: [0.; 3],
            skew_x: 0.,
            skew_y: 0.,
            aspect_lock: true,
        })
        .to_vec();
}

#[test]
fn motion_shutter_respects_layer_start_fps_and_enabled_tracks() {
    use crate::pixel_effects::{process, Grid};
    let mut s = fixture(96, 96, None);
    assert!(add_catalog_effect(&mut s, "motionblur"));
    let l = &mut s.layers[0];
    l.start_sec = 0.75;
    motion_keys(l);
    let mut dot = RgbaImage::new(96, 96);
    dot[(60, 48)] = Rgba([255; 4]);
    let run = |l: &crate::state::Layer, fps| {
        let mut im = dot.clone();
        process(
            &mut im,
            l,
            fps * 0.125,
            Grid {
                fps,
                unit: 1.,
                origin: Vec2::ZERO,
                canvas: Vec2::splat(96.),
                content: Rect::from_min_size(Pos2::ZERO, Vec2::splat(96.)),
            },
        );
        im
    };
    let at24 = run(l, 24.);
    // At 192 samples per second an exposure of 1/24 spans exactly 8 pixels.
    assert_eq!(at24[(60, 48)][3], 32);
    assert_eq!(at24[(56, 48)][3], 16);
    assert_eq!(at24[(60, 49)][3], 0);
    assert_eq!(run(l, 48.)[(60, 48)][3], 64);
    l.effects[0]
        .parameters
        .insert("usePos".into(), false.into());
    assert_eq!(run(l, 24.), dot);
    l.transform_keyframes[1].rotation = 180.;
    let arc = run(l, 24.);
    assert!(arc[(60, 46)][3] > 0 && arc[(60, 50)][3] > 0);
    l.effects[0]
        .parameters
        .insert("useAngle".into(), false.into());
    assert_eq!(run(l, 24.), dot);
    l.transform_keyframes[1].scale[0] *= 2.;
    assert!(run(l, 24.)[(61, 48)][3] > 0);
    l.effects[0]
        .parameters
        .insert("useScale".into(), false.into());
    assert_eq!(run(l, 24.), dot);
}

#[test]
fn chromatic_shutters_separate_channels_and_warp_obeys_axis() {
    use crate::pixel_effects::{process, Grid};
    let mut s = fixture(101, 101, None);
    let grid = Grid {
        fps: 24.,
        unit: 1.,
        origin: Vec2::ZERO,
        canvas: Vec2::splat(101.),
        content: Rect::from_min_size(Pos2::ZERO, Vec2::splat(101.)),
    };
    let mut src = RgbaImage::new(101, 101);
    src[(66, 50)] = Rgba([255; 4]);
    src[(50, 50)] = Rgba([255; 4]);
    for (name, params) in [
        ("chromaticzoomblur", serde_json::json!({"strength":0.4})),
        (
            "chromaticvortexblur",
            serde_json::json!({"strength":0.2,"radius":0.7,"colorAberration":0.5}),
        ),
        (
            "warpblur",
            serde_json::json!({"intensity":2.4,"direction":0,"seed":0.3,"singleAxis":true}),
        ),
    ] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, name));
        let l = &mut s.layers[0];
        l.effects[0]
            .parameters
            .extend(params.as_object().unwrap().clone());
        let run = |l: &crate::state::Layer| {
            let mut out = src.clone();
            process(&mut out, l, 0., grid);
            out
        };
        let out = run(l);
        assert!(out
            .pixels()
            .all(|c| c[0] <= c[3] && c[1] <= c[3] && c[2] <= c[3]));
        match name {
            "chromaticzoomblur" => {
                assert!(out[(69, 50)][0] > out[(69, 50)][2]);
                assert!(out[(63, 50)][0] < out[(63, 50)][2]);
                assert_eq!(out[(50, 50)], src[(50, 50)]);
            }
            "chromaticvortexblur" => {
                assert!(out[(66, 54)][0] > out[(66, 54)][2] && out[(66, 46)][0] < out[(66, 46)][2]);
                assert_eq!(out[(50, 50)], src[(50, 50)]);
                l.effects[0]
                    .parameters
                    .insert("colorAberration".into(), 0.into());
                assert!(run(l).pixels().all(|c| c[0] == c[1] && c[1] == c[2]));
            }
            _ => {
                assert!(out.enumerate_pixels().all(|(_, y, c)| y == 50 || c[3] == 0));
                assert!(out.pixels().filter(|p| p[3] > 0).count() > 2);
                assert_eq!(out, run(l));
                l.effects[0].parameters.insert("direction".into(), 1.into());
                let vert = run(l);
                assert!(vert
                    .enumerate_pixels()
                    .all(|(x, _, c)| x == 50 || x == 66 || c[3] == 0));
                assert!(vert.enumerate_pixels().any(|(_, y, c)| y != 50 && c[3] > 0));
            }
        }
    }
}

fn backdrop_fixture(size: u32, key: &str) -> EditorState {
    let mut s = fixture(size, size, None);
    s.add_layer(
        crate::state::LayerKind::Shape,
        "Mask",
        "Rectangle",
        egui::Color32::RED,
    );
    s.layers[0].scale = [0.48, 0.98];
    s.layers[0].position = [0.72, 0.5];
    assert!(add_catalog_effect(&mut s, key));
    s
}
#[test]
fn mask_channel_and_copy_background_sample_lower_layer_only() {
    let source = reopen(&mut fixture(100, 100, None)).render().unwrap();
    let mut s = backdrop_fixture(100, "maskblur");
    s.layers[0].effects[0]
        .parameters
        .insert("channel".into(), 1.into());
    let red = reopen(&mut s).render().unwrap();
    let edge = (74, 89);
    let clear = (20, 20);
    assert_eq!(red[clear], source[clear]);
    assert!(
        red[edge][0].abs_diff(source[edge][0]) > 45,
        "{:?} {:?}",
        red[edge],
        source[edge]
    );
    s.layers[0].effects[0]
        .parameters
        .insert("channel".into(), 2.into());
    let green = reopen(&mut s).render().unwrap();
    assert_eq!(green[edge], source[edge]);
    let mut s = backdrop_fixture(100, "backdrop");
    assert!(add_catalog_effect(&mut s, "invert"));
    let negative = reopen(&mut s).render().unwrap();
    assert_eq!(negative[clear], source[clear]);
    for i in 0..3 {
        assert_eq!(negative[edge][i], 255 - source[edge][i]);
    }
    s.layers[0].effects.swap(0, 1);
    assert_eq!(reopen(&mut s).render().unwrap()[edge], source[edge]);
}

pub(crate) fn filter_chart(
    key: &str,
    args: serde_json::Value,
    src: &RgbaImage,
    frame: f32,
) -> RgbaImage {
    let mut s = fixture(src.width(), src.height(), None);
    assert!(add_catalog_effect(&mut s, key));
    let effect = &mut s.layers[0].effects[0];
    for (k, v) in args.as_object().unwrap() {
        s.effect_catalog
            .as_ref()
            .unwrap()
            .get(key)
            .unwrap()
            .validate_parameter(k, v)
            .unwrap();
        effect.parameters.insert(k.clone(), v.clone());
    }
    let mut out = src.clone();
    let canvas = Vec2::new(src.width() as f32, src.height() as f32);
    crate::pixel_effects::process(
        &mut out,
        &s.layers[0],
        frame,
        crate::pixel_effects::Grid {
            canvas,
            origin: Vec2::ZERO,
            unit: 1.,
            fps: 24.,
            content: Rect::from_min_size(Pos2::ZERO, canvas),
        },
    );
    out
}

#[test]
fn selective_color_channels_and_luminance() {
    use serde_json::json;
    let mut chart = RgbaImage::new(21, 21);
    chart[(10, 10)] = Rgba([255, 0, 0, 255]);
    chart[(10, 12)] = Rgba([0, 255, 0, 255]);
    chart[(10, 8)] = Rgba([120, 150, 85, 255]);
    let swapped = filter_chart(
        "channelmixer",
        json!({"rmix":"#00ff00","gmix":"#ff0000"}),
        &chart,
        0.,
    );
    assert_eq!(swapped[(10, 8)].0, [150, 120, 85, 255]);
    let spot = filter_chart("spotcolor", json!({}), &chart, 0.);
    assert_eq!(spot[(10, 10)], chart[(10, 10)]);
    assert_eq!(spot[(10, 12)].0, [150, 150, 150, 255]);
    let replace = filter_chart(
        "replacecolor",
        json!({"newcolor":"#00ff00","lockLuminance":true}),
        &chart,
        0.,
    );
    assert_eq!(replace[(10, 10)].0, [0, 130, 0, 255]);
    assert_eq!(replace[(10, 12)], chart[(10, 12)]);
    let split = filter_chart("rgbsplit", json!({"strength":1.0}), &chart, 0.);
    assert_eq!(split[(10, 8)][1], 150);
    assert!(split[(8, 8)][0] > 100 && split[(12, 8)][2] > 70);
    assert_eq!(split[(10, 8)][0], 0);
}
#[test]
fn pattern_pitch_punchout_and_noise_freeze() {
    use serde_json::json;
    let white = RgbaImage::from_pixel(81, 81, Rgba([255; 4]));
    let grid = filter_chart(
        "grid",
        json!({"spacing":0.2,"width":0.025,"smoothing":0,"punchout":true}),
        &white,
        0.,
    );
    assert_eq!(grid[(40, 44)][3], 0);
    assert_eq!(grid[(44, 56)][3], 0);
    assert_eq!(grid[(44, 44)][3], 255);
    let stripes = filter_chart(
        "stripes",
        json!({"amount":8,"width":0.5,"angle":0,"smoothing":0,"punchout":true}),
        &white,
        0.,
    );
    assert_eq!(stripes[(40, 24)][3], 0);
    assert_eq!(stripes[(45, 24)][3], 255);
    assert_eq!(stripes[(50, 73)][3], 0);
    for name in ["noise", "blocknoise"] {
        let a = filter_chart(name, json!({"mono":true}), &white, 0.);
        let b = filter_chart(name, json!({"mono":true,"freeze":true}), &white, 10.);
        let c = filter_chart(name, json!({"mono":true}), &white, 10.);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a
            .pixels()
            .all(|c| c[0] == c[1] && c[1] == c[2] && c[3] == 255));
        let n = (0..19)
            .map(|x| a[(x, 1)][0])
            .collect::<std::collections::HashSet<_>>()
            .len();
        if name == "blocknoise" {
            assert_eq!(n, 1);
        } else {
            assert!(n > 4);
        }
    }
}

#[test]
fn fractal_ridges_are_seeded_animated_and_alpha_safe() {
    use serde_json::json;
    let src = RgbaImage::from_fn(97, 73, |x, y| {
        if x < 8 && y < 8 {
            Rgba([0; 4])
        } else if x < 16 {
            Rgba([170, 90, 210, 128])
        } else {
            Rgba([235, 235, 235, 255])
        }
    });
    let apply = |params, frame| filter_chart("fractalridges", params, &src, frame);
    let default = apply(json!({}), 0.);
    assert_ne!(
        default, src,
        "default ridged field should render into opaque media"
    );
    assert_eq!(
        default[(2, 2)],
        src[(2, 2)],
        "transparent input must stay transparent"
    );
    assert_eq!(
        default[(11, 30)][3],
        128,
        "source coverage must be preserved"
    );
    assert!(
        (16..96).any(|x| default[(x, 35)] != default[(x + 1, 35)]),
        "the result must contain spatially varying ridges"
    );

    // Independent one-octave reference at a fixed pixel. Recompute the
    // lattice hash, smooth interpolation and ridge transfer here instead of
    // asking the renderer's own helper for its expected output.
    let one_octave = apply(json!({"octaves":1.0}), 0.);
    let hash = |x: i32, y: i32| {
        let mut h = (x as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32).wrapping_mul(0x85eb_ca6b);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
        ((h ^ (h >> 16)) >> 8) as f32 / 16_777_216.0
    };
    let fade = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let tx = fade(((60.5_f32 - 48.5) / 73.0 * 3.0).fract());
    let n = hash(0, 0) + (hash(1, 0) - hash(0, 0)) * tx;
    let ridge = (0.9 - (n * 2.0 - 1.0).abs()).max(0.0).powi(2);
    assert_eq!(one_octave[(60, 36)][0], (ridge * 255.0).round() as u8);
    assert_eq!(one_octave[(60, 36)][1], one_octave[(60, 36)][0]);
    assert_eq!(one_octave[(60, 36)][2], one_octave[(60, 36)][0]);

    assert_eq!(apply(json!({"alpha":0.0}), 0.), src);
    assert_ne!(
        apply(json!({"evolution":12.0}), 0.),
        default,
        "Evolution must move the coherent 3D noise field"
    );
    assert_ne!(
        apply(json!({"seed":2.3}), 0.),
        default,
        "Seed must choose a distinct deterministic field"
    );
    assert_ne!(
        apply(json!({"octaves":2.0}), 0.),
        default,
        "Octaves must change the multifractal accumulation"
    );
    for (name, params) in [
        ("Scale", json!({"scale":2.4})),
        ("Stretch", json!({"stretch":[1.8,0.7]})),
        ("Intensity", json!({"intensity":0.35})),
        ("Style", json!({"style":1})),
        ("Alpha", json!({"alpha":0.45})),
    ] {
        assert_ne!(
            apply(params, 0.),
            default,
            "{name} must affect rendered ridges"
        );
    }
    assert_ne!(
        apply(json!({"color1":"#ff0000","color2":"#0000ff"}), 0.),
        default,
        "the two color stops must control the generated ridge palette"
    );
    assert_ne!(
        apply(json!({"offset":[240.0,-120.0]}), 0.),
        default,
        "Offset must move the pattern"
    );
    assert_ne!(
        apply(json!({"parallax":[240.0,-120.0]}), 0.),
        default,
        "Parallax must alter octave placement"
    );
    assert_eq!(
        apply(json!({"seed":2.3,"evolution":12.0}), 0.),
        apply(json!({"seed":2.3,"evolution":12.0}), 0.),
        "a fixed seed and evolution must be repeatable"
    );
}

#[test]
fn displaced_landmarks_and_tile_anchors() {
    use serde_json::json;
    let src = RgbaImage::from_fn(81, 81, |x, y| Rgba([(x * 3) as u8, (y * 3) as u8, 60, 255]));
    let apply = |name: &str, args| filter_chart(name, args, &src, 0.);
    let mirror = apply("mirror", json!({"type":1}));
    assert_eq!(mirror[(28, 57)], src[(28, 23)]);
    let pixel = apply("pixelate", json!({"size":12}));
    assert_eq!(pixel[(44, 45)], src[(40, 40)]);
    assert_eq!(pixel[(49, 45)], src[(52, 40)]);
    let stretched = apply("stretch", json!({"stretch":16}));
    assert_eq!(stretched[(47, 12)], src[(40, 12)]);
    assert_eq!(stretched[(65, 20)], src[(57, 20)]);
    let warped = apply("wavewarp", json!({"m1":20,"m2":8}));
    assert_eq!(warped[(45, 18)], src[(45, 26)]);
    assert_eq!(warped[(55, 18)], src[(55, 10)]);
    let bulge = apply("innerbulge", json!({"radius":0.4}));
    assert!(bulge[(48, 40)][0] < src[(48, 40)][0]);
    assert_eq!(bulge[(1, 40)], src[(1, 40)]);
    let ripple = apply(
        "circularripple",
        json!({"frequency":2.025,"radius":0.5,"strength":0.1}),
    );
    assert_eq!(ripple[(50, 40)], src[(58, 40)]);
    assert_eq!(ripple[(70, 40)], src[(62, 40)]);
    let rot = apply("tilerotate", json!({"amount":3,"rotation":90}));
    assert_eq!(rot[(44, 40)], src[(40, 36)]);
    assert_eq!(rot[(71, 40)], src[(67, 36)]);
    let shift = apply("tileshift", json!({"amount":3,"strength":0.1,"seed":0.5}));
    let delta = |x, y| {
        (
            shift[(x, y)][0] as i32 - src[(x, y)][0] as i32,
            shift[(x, y)][1] as i32 - src[(x, y)][1] as i32,
        )
    };
    assert_eq!(delta(40, 41), delta(45, 44));
    assert_ne!(delta(40, 41), delta(67, 41));
}

#[test]
fn polar_coordinates_map_angle_radius_and_compatibility() {
    use serde_json::json;
    let src = RgbaImage::from_fn(101, 101, |x, y| {
        let alpha = if x < 8 && y < 8 {
            0
        } else if x == 50 && y == 0 {
            128
        } else {
            255
        };
        Rgba([
            (x as u8).min(alpha),
            (y as u8).min(alpha),
            (((x * 17 + y * 31) % 256) as u8).min(alpha),
            alpha,
        ])
    });
    let apply = |args| filter_chart("polar", args, &src, 0.);
    let default = apply(json!({}));

    // In the reference mapping the center samples the top edge at the
    // horizontal midpoint. The right edge samples the bottom at that same
    // horizontal midpoint, making the radial axis independently observable.
    assert_eq!(default[(50, 50)], src[(50, 0)]);
    assert_eq!(default[(100, 50)], src[(50, 99)]);
    assert_eq!(default[(50, 50)][3], 128);
    assert_eq!(apply(json!({"amount":0})), src);

    let rotated = apply(json!({"angle":90}));
    assert_eq!(rotated[(100, 50)][0], 75);
    assert_eq!(default[(50, 0)][0], 25);
    assert_eq!(default[(50, 0)][1], default[(100, 50)][1]);
    assert_eq!(apply(json!({"crop":0}))[(0, 50)][0], 0);
    assert_eq!(apply(json!({"crop":36}))[(0, 50)][0], 18);
    assert_eq!(apply(json!({"feather":10}))[(0, 50)][0], 50);
    assert_eq!(apply(json!({"repeat":2}))[(100, 50)], default[(0, 50)]);
    assert_eq!(apply(json!({"width":0}))[(50, 50)][3], 0);
    assert_eq!(apply(json!({"angle":360})), default);
    for args in [
        json!({"radius":0.32}),
        json!({"width":1.8}),
        json!({"scale":1.6}),
        json!({"crop":36}),
        json!({"feather":10}),
        json!({"position":[160,-90]}),
        json!({"repeat":3}),
    ] {
        assert_ne!(
            apply(args),
            default,
            "a polar control did not change pixels"
        );
    }

    let mirrored = apply(json!({"mirror":true}));
    assert_eq!(mirrored[(50, 0)], mirrored[(50, 100)]);
    let bottom_middle = apply(json!({"middle":1}));
    assert_ne!(bottom_middle, default);
    let inverse = apply(json!({"direction":1}));
    assert_ne!(inverse, default);

    let wide = RgbaImage::from_fn(121, 71, |x, y| {
        Rgba([x as u8, (y * 3) as u8, ((x * 11 + y * 19) % 256) as u8, 255])
    });
    let keep_ratio = filter_chart("polar", json!({}), &wide, 0.);
    let stretch = filter_chart("polar", json!({"stretch":true}), &wide, 0.);
    assert_ne!(
        keep_ratio, stretch,
        "Match Ratio must affect non-square layers"
    );
}

#[test]
fn shutter_direction_maxima_focus_and_strip_centers() {
    use serde_json::json;
    let mut dot = RgbaImage::new(101, 101);
    dot[(80, 50)] = Rgba([255; 4]);
    dot[(57, 50)] = Rgba([255; 4]);
    for (key, args) in [
        ("spinblur", json!({"angle":20})),
        ("spinstreaks", json!({"angle":20})),
        ("radialblur", json!({"strength":0.3})),
        ("zoomstreaks", json!({"strength":0.3})),
        ("lensblur", json!({"radius":0.2,"strength":0.25})),
        ("vortexblur", json!({"radius":0.25,"strength":0.4})),
    ] {
        let out = filter_chart(key, args, &dot, 0.);
        let hot = out[(80, 50)][3];
        match key {
            "lensblur" => {
                assert_eq!(out[(57, 50)][3], 255);
                assert!(hot < 60 && out[(80, 53)][3] > 0);
            }
            "vortexblur" => {
                assert_eq!(hot, 255);
                assert!(out[(57, 50)][3] < 80 && out[(57, 52)][3] > 0);
            }
            "radialblur" | "zoomstreaks" => {
                assert_eq!(out[(80, 52)][3], 0);
                assert!(out[(82, 50)][3] > 0);
                if key == "zoomstreaks" {
                    assert!(hot >= 127);
                } else {
                    assert!(hot < 60);
                }
            }
            _ => {
                assert_eq!(out[(82, 50)][3], 0);
                assert!(out[(80, 52)][3] > 0);
                if key == "spinstreaks" {
                    assert!(hot >= 127);
                } else {
                    assert!(hot < 60);
                }
            }
        }
    }
    let strips = filter_chart("streakstrips", json!({"amount":10.1,"angle":0}), &dot, 0.);
    assert_eq!(strips[(84, 50)][3], 255);
    assert_eq!(strips[(86, 50)][3], 0);
    assert_eq!(strips[(80, 51)][3], 0);
}

#[test]
fn edge_polarity_sharpness_threshold_and_mosaic_means() {
    use serde_json::json;
    let edge = RgbaImage::from_fn(96, 96, |x, _| {
        let y = if x < 48 { 64 } else { 192 };
        Rgba([y, y, y, 255])
    });
    let apply = |k, args| filter_chart(k, args, &edge, 0.);
    let detect = apply("edgedetect", json!({}));
    assert_eq!(detect[(20, 20)][0], 0);
    assert_eq!(detect[(47, 20)][0], 128);
    let positive = apply("emboss", json!({"angle":0}));
    let negative = apply("emboss", json!({"angle":180}));
    assert_eq!(positive[(20, 20)][0], 128);
    assert_eq!(positive[(47, 20)][0], 255);
    assert_eq!(negative[(47, 20)][0], 0);
    let lit = apply("bumpmap", json!({"angle":180}));
    let shade = apply("bumpmap", json!({"angle":0}));
    assert!(lit[(48, 30)][0] > shade[(48, 30)][0]);
    assert_eq!(lit[(59, 30)], shade[(59, 30)]);
    let displaced = apply("gradientdisplace", json!({"strength":0.1}));
    assert_eq!(displaced[(47, 15)][0], 192);
    assert_eq!(displaced[(46, 15)][0], 64);
    let mosaic = apply("mosaic", json!({"size":32}));
    assert_eq!(mosaic[(35, 35)][0], 128);
    assert_eq!(mosaic[(60, 35)][0], 128);
    assert_eq!(mosaic[(65, 35)][0], 192);
    let sharp = apply("sharpen", json!({"radius":1,"strength":1}));
    assert_eq!(sharp[(47, 22)][0], 21);
    assert_eq!(sharp[(48, 22)][0], 235);
    let unsharp = apply(
        "unsharpmask",
        json!({"strength":1,"threshold":0,"amount":1}),
    );
    assert!(unsharp[(47, 22)][0] < 64 && unsharp[(48, 22)][0] > 192);
    let protected = apply(
        "unsharpmask",
        json!({"strength":1,"threshold":1,"amount":1}),
    );
    assert!(protected[(47, 22)][0] > unsharp[(47, 22)][0]);
}

#[test]
fn color_curves_and_alpha_inversion() {
    use serde_json::json;
    let chart = RgbaImage::from_pixel(5, 5, Rgba([64, 100, 144, 255]));
    let check = |k, args| filter_chart(k, args, &chart, 0.)[(2, 2)].0;
    assert_eq!(
        check("brightnesscontrast", json!({"brightness":0.2,"contrast":0})),
        [115, 151, 195, 255]
    );
    let lift = check("highlightshadow", json!({"shadows":2}));
    assert!(lift[0] > 64 && lift[1] > 100 && lift[2] > 144);
    let warm = check("temperature", json!({"temperature":3.0}));
    assert_eq!(warm[0], 64);
    assert!(warm[2] < 100);
    let hue = check("hueshift", json!({"hue":180}));
    assert!(hue[0] == 125 && hue[2] == 45);
    let transparent = RgbaImage::new(5, 5);
    let inverse = filter_chart("invert", json!({"invert_alpha":true}), &transparent, 0.);
    assert_eq!(inverse[(2, 2)].0, [255; 4]);
    let opaque = filter_chart("channelremap", json!({"alpha":6}), &transparent, 0.);
    assert_eq!(opaque[(2, 2)].0, [0, 0, 0, 255]);
}

#[test]
fn symmetry_and_projected_corners() {
    use serde_json::json;
    let src = RgbaImage::from_fn(101, 101, |x, y| {
        Rgba([(2 * x) as u8, (2 * y) as u8, 64, 255])
    });
    let apply = |k, args| filter_chart(k, args, &src, 0.);
    let flip = apply("flip", json!({"rotY":180,"back":1,"shading":0}));
    assert_eq!(flip[(15, 30)], src[(85, 30)]);
    let squeezed = apply("squeeze", json!({"strength":1}));
    assert_eq!(squeezed[(70, 60)], src[(90, 55)]);
    let kaleido = apply("kaleidoscope", json!({"rcount":4,"mirror":true}));
    assert_eq!(kaleido[(68, 58)], kaleido[(42, 68)]);
    assert_eq!(kaleido[(68, 58)], kaleido[(68, 42)]);
    let pinched = apply("bulge", json!({"strength":-1,"radius":0.4}));
    assert!(pinched[(60, 50)][0] > 120);
    assert_eq!(pinched[(98, 50)], src[(98, 50)]);
    let twist = apply("twirl", json!({"strength":0.25,"radius":0.4}));
    assert!(twist[(60, 50)][0] < 120 && twist[(60, 50)][1] > 110);
    assert_eq!(twist[(98, 50)], src[(98, 50)]);
}

#[test]
fn quadrant_checker_and_seeded_mask_thresholds() {
    use serde_json::json;
    let src = RgbaImage::from_pixel(100, 100, Rgba([255; 4]));
    let apply = |k, args| filter_chart(k, args, &src, 0.);
    let first = apply("radialwipe", json!({"progress":90}));
    assert_eq!(first.pixels().filter(|p| p[3] == 255).count(), 2500);
    assert_eq!(first[(60, 30)][3], 255);
    let check = apply("checker", json!({"amount":10,"punchout":true}));
    // The local vertical axis points up. Count ten-pixel cells from the
    // lower left corner while the decoded image has row zero at the top.
    for (x, y, p) in check.enumerate_pixels() {
        let same_parity = (x / 10) % 2 == ((99 - y) / 10) % 2;
        assert_eq!(
            p[3],
            if same_parity { 255 } else { 0 },
            "checker at {x},{y}"
        );
    }
    for key in ["blockdissolve", "dissolve"] {
        let low = apply(key, json!({"amount":0.25}));
        let high = apply(key, json!({"amount":0.75}));
        assert!(low.pixels().zip(high.pixels()).all(|(a, b)| a[3] >= b[3]));
        assert_eq!(apply(key, json!({"amount":0})), src);
        assert_eq!(apply(key, json!({"amount":1})), RgbaImage::new(100, 100));
        let n = low.pixels().filter(|p| p[3] > 0).count();
        assert!((6000..9000).contains(&n), "{key} coverage {n}");
        if key == "blockdissolve" {
            for x in 20..30 {
                for y in 70..80 {
                    assert_eq!(low[(x, y)], low[(20, 70)]);
                }
            }
        } else {
            assert!(low
                .rows()
                .any(|mut row| row.any(|p| p[3] > 0) && row.any(|p| p[3] == 0)));
        }
    }
}
#[test]
fn sampled_oscillators_and_random_hold() {
    use crate::motion_effects::animated;
    let mut s = fixture(100, 100, None);
    for key in ["swing", "pulsesize", "oscillate", "pulseopacity", "flicker"] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, key));
        let l = &s.layers[0];
        let at = |t| animated(l, t, 24., Vec2::splat(100.)).unwrap();
        let (a, b) = (at(0.125), at(0.375));
        match key {
            "swing" => assert_eq!((a.rotation, b.rotation), (30., -30.)),
            "pulsesize" => {
                assert!((a.scale[0] / l.scale[0] - 1.1).abs() < 0.0001);
                assert!((b.scale[1] / l.scale[1] - 0.9).abs() < 0.0001);
            }
            "oscillate" => {
                assert!(
                    ((Vec2::from(a.position) - Vec2::from(b.position)).length() - 0.5).abs()
                        < 0.0001
                );
            }
            "pulseopacity" => assert_eq!((a.opacity, b.opacity), (0., 1.)),
            _ => {
                assert_eq!(a.opacity, at(0.).opacity);
                assert_ne!(a.opacity, b.opacity);
                assert!((0.25..=1.).contains(&b.opacity));
            }
        }
    }
}

#[test]
fn spacing_changes_glyph_ink_bounds() {
    let mut s = fixture(256, 128, None);
    s.layers[0].visible = false;
    s.add_layer(
        crate::state::LayerKind::Text,
        "Type",
        "Text",
        egui::Color32::WHITE,
    );
    s.layers[0].text = "ABC\nXYZ".into();
    s.layers[0].scale = [0.9, 0.6];
    assert!(add_catalog_effect(&mut s, "textspacing"));
    let mut r = reopen(&mut s);
    let mut bounds = |x: f32, y: f32| {
        let e = &mut r.state.layers[0].effects[0];
        e.parameters.insert("letterspacing".into(), x.into());
        e.parameters.insert("linespacing".into(), y.into());
        let mut ink = Rect::NOTHING;
        for (x, y, p) in r.render().unwrap().enumerate_pixels() {
            if p[3] > 10 {
                ink.extend_with(Pos2::new(x as f32, y as f32));
            }
        }
        assert!(ink.is_positive());
        ink.size()
    };
    let normal = bounds(0., 1.);
    let wide = bounds(0.25, 1.);
    let tall = bounds(0., 1.8);
    assert!(
        wide.x > normal.x + 6. && wide.y == normal.y,
        "{wide:?} {normal:?}"
    );
    assert!(
        tall.y > normal.y + 6. && tall.x == normal.x,
        "{tall:?} {normal:?}"
    );
}

#[test]
fn matte_keys_protection_and_luma_transfer() {
    use serde_json::json;
    let mut src = RgbaImage::new(41, 41);
    src[(2, 2)] = Rgba([0, 255, 0, 255]);
    src[(3, 2)] = Rgba([0, 0, 255, 255]);
    src[(4, 2)] = Rgba([255, 0, 0, 255]);
    src[(5, 2)] = Rgba([64, 64, 64, 128]);
    src[(6, 2)] = Rgba([255; 4]);
    src[(7, 2)] = Rgba([0, 0, 0, 255]);
    let mut options = json!({"c2color":"#0000ff","c3active":true,"c3mode":1,"c3color":"#00ff00","c4active":true,"c4color":"#ff0000"});
    let key = filter_chart("advancedchromakey", options.clone(), &src, 0.);
    assert_eq!(key[(2, 2)], src[(2, 2)]);
    assert_eq!(key[(3, 2)].0, [0; 4]);
    assert_eq!(key[(4, 2)].0, [0; 4]);
    assert_eq!(key[(5, 2)], src[(5, 2)]);
    options["showMask"] = true.into();
    let mask = filter_chart("advancedchromakey", options, &src, 0.);
    assert_eq!(mask[(2, 2)].0, [255, 0, 0, 255]);
    assert_eq!(mask[(4, 2)].0, [0, 0, 0, 255]);

    let ink = filter_chart(
        "lumastamp",
        json!({"color":"#00ff00","clipLow":0.25,"clipHigh":0.25}),
        &src,
        0.,
    );
    assert_eq!(ink[(5, 2)].0, [0, 64, 0, 64]);
    assert_eq!(ink[(6, 2)].0, [0, 255, 0, 255]);
    assert_eq!(ink[(7, 2)].0, [0; 4]);
    let inv = filter_chart(
        "lumastamp",
        json!({"color":"#ff0000","gamma":2.0,"invert":true}),
        &src,
        0.,
    );
    assert_eq!(inv[(5, 2)].0, [37, 0, 0, 37]);
    assert_eq!(inv[(6, 2)].0, [0; 4]);
    assert_eq!(inv[(7, 2)].0, [255, 0, 0, 255]);
    assert_eq!(inv[(0, 0)].0, [0; 4]);
}

#[test]
fn matte_coverage_punch_and_erosion() {
    use serde_json::json;
    let white = RgbaImage::from_pixel(41, 41, Rgba([255; 4]));
    let mut src = RgbaImage::new(41, 41);
    for y in 5..36 {
        for x in 5..36 {
            src[(x, y)] = Rgba([255; 4]);
        }
    }
    let choke = filter_chart("mattechoker", json!({"choke":3.0}), &src, 0.);
    for (x, y, p) in choke.enumerate_pixels() {
        let expected = if (8..33).contains(&x) && (8..33).contains(&y) {
            255
        } else {
            0
        };
        assert_eq!(p.0, [expected; 4], "{x},{y}");
    }
    let soft = filter_chart(
        "mattechoker",
        json!({"choke":3.0,"feather":1.0,"invert":true}),
        &src,
        0.,
    );
    assert_eq!(soft[(1, 1)][3], 255);
    assert!(soft[(7, 20)][3] > 128 && soft[(8, 20)][3] < 128 && soft[(8, 20)][3] > 0);
    assert_eq!(soft[(20, 20)][3], 0);

    src[(4, 4)] = Rgba([128, 0, 0, 128]);
    let matte = filter_chart("solidmatte", json!({"color":"#0000ff"}), &src, 0.);
    assert_eq!(matte[(4, 4)].0, [128, 0, 127, 255]);
    assert_eq!(matte[(1, 1)].0, [0, 0, 255, 255]);
    let punched = filter_chart(
        "solidmatte",
        json!({"punchout":true,"alpha":0.5,"color":"#0000ff"}),
        &src,
        0.,
    );
    assert_eq!(punched[(4, 4)].0, [0, 0, 64, 64]);
    assert_eq!(punched[(10, 10)].0, [0; 4]);
    let v = filter_chart(
        "vignette",
        json!({"tint":1.0,"overlaycolor":"#00ff00","strength":1.0}),
        &white,
        0.,
    );
    assert_eq!(v[(20, 20)].0, [255; 4]);
    assert_eq!(v[(0, 0)].0, [0, 255, 0, 255]);
    let hole = filter_chart(
        "vignette",
        json!({"strength":1.0,"punchout":true}),
        &white,
        0.,
    );
    assert_eq!(hole[(0, 0)].0, [0; 4]);
    assert_eq!(hole[(20, 20)].0, [255; 4]);
    assert_eq!(hole[(20, 3)], hole[(3, 20)]);
    assert!(hole[(20, 3)][3] > 0 && hole[(20, 3)][3] < 255);
    // Exercise the full render surface, not just an isolated pixel function.
    let mut s = fixture(100, 100, None);
    s.layers[0].scale = [0.5, 0.5];
    assert!(add_catalog_effect(&mut s, "solidmatte"));
    let local = reopen(&mut s).render().unwrap();
    s.layers[0].effects[0]
        .parameters
        .insert("screenSpace".into(), true.into());
    let screen = reopen(&mut s).render().unwrap();
    assert_eq!(screen[(5, 5)].0, [45, 30, 246, 255]);
    assert_ne!(local[(5, 5)], screen[(5, 5)]);
    assert_eq!(local[(50, 50)], screen[(50, 50)]);
}

#[test]
fn matte_spill_uses_interior_and_fringe_uses_background() {
    use serde_json::json;
    let mut src = RgbaImage::new(51, 51);
    for y in 5..46 {
        for x in 5..46 {
            src[(x, y)] = Rgba([255, 0, 0, 255]);
        }
        src[(5, y)] = Rgba([0, 255, 0, 255]);
    }
    let result = filter_chart("spillclean", json!({"strength":0.1}), &src, 0.);
    let p = result[(5, 25)].0;
    assert!(p[0] > 245 && p[1] < 120 && p[2] > 85, "{p:?}");
    let luma =
        |p: [u8; 4]| (299 * i32::from(p[0]) + 587 * i32::from(p[1]) + 114 * i32::from(p[2])) / 1000;
    assert!(luma(p).abs_diff(luma(src[(5, 25)].0)) <= 1);
    assert_eq!(result[(25, 25)], src[(25, 25)]);
    assert_eq!(result[(4, 25)].0, [0; 4]);
    let mut s = backdrop_fixture(100, "fringeclean");
    let params = &mut s.layers[0].effects[0].parameters;
    params.insert("feather".into(), 0.into());
    params.insert("thickness".into(), 8.into());
    let result = reopen(&mut s).render().unwrap();
    let params = &mut s.layers[0].effects[0].parameters;
    params.insert("threshold3".into(), 0.1.into());
    params.insert("excludeColor3".into(), "#ff0000".into());
    let protected = reopen(&mut s).render().unwrap();
    let red = [255, 0, 0, 255];
    assert_eq!(protected[(52, 50)].0, red);
    assert_eq!(result[(72, 50)].0, red);
    let edge = result[(52, 50)].0;
    assert!(edge[2] > edge[0] && edge[2] > edge[1], "{edge:?}");
    assert!(luma(edge).abs_diff(luma(red)) <= 1);
}

#[test]
fn gradient_stops_spatial_anchors_and_spectrum() {
    use serde_json::json;
    let im = RgbaImage::from_pixel(41, 41, Rgba([255; 4]));
    let mut stops = json!({"color1":"#ff0000","color2":"#0000ff","alpha":1.0,"scale":0.5});
    let linear = filter_chart("gradientoverlay", stops.clone(), &im, 0.);
    assert_eq!(linear[(20, 20)].0, [128, 0, 128, 255]);
    assert_eq!(linear[(0, 20)].0, [255, 0, 0, 255]);
    assert_eq!(linear[(40, 20)].0, [0, 0, 255, 255]);
    stops["gradType"] = 1.into();
    let radial = filter_chart("gradientoverlay", stops, &im, 0.);
    assert_eq!(radial[(20, 20)].0, [255, 0, 0, 255]);
    assert_eq!(radial[(20, 0)], linear[(40, 20)]);
    assert_eq!(radial[(18, 20)], radial[(20, 22)]);
    let four = filter_chart(
        "fourcolor",
        json!({"offset1":[-10,-10],"offset2":[10,-10],"offset3":[10,10],"offset4":[-10,10],"alpha":1.0}),
        &im,
        0.,
    );
    assert_eq!(four[(10, 10)].0, [255, 0, 0, 255]);
    assert_eq!(four[(30, 10)].0, [0, 255, 0, 255]);
    assert_eq!(four[(30, 30)].0, [0, 0, 255, 255]);
    assert_eq!(four[(10, 30)].0, [255, 0, 255, 255]);
    assert_eq!(four[(20, 20)].0, [128, 64, 128, 255]);

    let gray = RgbaImage::from_fn(41, 41, |x, _| {
        let y = ((x % 4) * 85) as u8;
        Rgba([y, y, y, 255])
    });
    let spectrum = filter_chart("spectralmap", json!({}), &gray, 0.);
    assert_eq!(spectrum[(0, 0)].0, [255, 0, 0, 255]);
    assert_eq!(spectrum[(1, 0)].0, [0, 255, 0, 255]);
    assert_eq!(spectrum[(2, 0)].0, [0, 0, 255, 255]);
    assert_eq!(spectrum[(3, 0)], spectrum[(0, 0)]);
    let reverse = filter_chart("spectralmap", json!({"reverse":true}), &gray, 0.);
    assert_eq!(reverse[(1, 0)], spectrum[(2, 0)]);
}
#[test]
fn hue_wheels_gamma_and_tonal_bands() {
    use serde_json::json;
    let gray = RgbaImage::from_fn(41, 41, |x, _| {
        let y = [0, 64, 128, 255][x as usize % 4];
        Rgba([y, y, y, 255])
    });
    let wheels = filter_chart("colorwheels", json!({"gamma":[0,0,1]}), &gray, 0.);
    assert_eq!(wheels[(1, 1)].0, [128, 128, 128, 255]);
    assert_eq!(wheels[(0, 1)], gray[(0, 1)]);
    assert_eq!(wheels[(3, 1)], gray[(3, 1)]);
    let balance = filter_chart(
        "colorbalance",
        json!({"crMid":50,"fixLum":false}),
        &gray,
        0.,
    );
    assert_eq!(balance[(0, 1)], gray[(0, 1)]);
    assert_eq!(balance[(2, 1)].0, [255, 128, 128, 255]);
    let hue = filter_chart("colorize", json!({"tint":[120,1,0]}), &gray, 0.);
    assert_eq!(hue[(2, 1)].0, [0, 218, 0, 255]);
    let hot = filter_chart(
        "splittone",
        json!({"color":[0,1,0],"tint":[240,1,0]}),
        &gray,
        0.,
    );
    assert!(hot[(1, 1)][0] > hot[(1, 1)][2]);
    assert!(hot[(2, 1)][2] > hot[(2, 1)][0]);
    assert_eq!(hot[(3, 1)], gray[(3, 1)]);
    let mut s = fixture(64, 64, None);
    assert!(add_catalog_effect(&mut s, "colorize"));
    let d = s.effect_catalog.as_ref().unwrap().get("colorize").unwrap();
    assert!(d.validate_parameter("tint", &json!([120, 2, 0])).is_err());
    let e = &mut s.layers[0].effects[0];
    e.keyframes.insert(
        "tint".into(),
        [0, 24]
            .map(|frame| Keyframe {
                curve: None,
                frame,
                value: json!([frame * 10, 1, 0]),
                interpolation: Interpolation::Linear,
            })
            .to_vec(),
    );
    let mut r = reopen(&mut s);
    for (frame, channel) in [(0, 0), (12, 1), (24, 2), (12, 1)] {
        r.state.seek_frame(frame);
        let p = r.render().unwrap()[(32, 32)].0;
        for other in 0..3 {
            if other != channel {
                assert!(p[channel] > p[other] + 40, "{frame} {p:?}");
            }
        }
    }
}

#[test]
fn palette_choices_and_hsv_components() {
    use serde_json::json;
    let mut src = RgbaImage::from_pixel(41, 41, Rgba([22, 30, 219, 255]));
    src[(0, 0)] = Rgba([0, 128, 0, 128]);
    assert_eq!(filter_chart("channelremaphsv", json!({}), &src, 0.), src);
    let hsv = filter_chart("channelremaphsv", json!({"sat":5}), &src, 0.);
    assert_eq!(hsv[(0, 0)].0, [128; 4]);
    assert_eq!(hsv[(2, 2)].0, [219, 219, 219, 255]);
    let p = filter_chart("palettemap", json!({"palette":10}), &src, 0.);
    assert_eq!(p[(2, 2)].0, [0, 0, 170, 255]);
    let custom = filter_chart(
        "palettemap",
        json!({"palette":6,"color1":"#ff0000","color2":"#00ff00","color3":"#0000ff"}),
        &src,
        0.,
    );
    assert_eq!(custom[(0, 0)].0, [0, 128, 0, 128]);
    assert_eq!(custom[(2, 2)].0, [0, 0, 255, 255]);
}
#[test]
fn bloom_polarity_outer_light_and_cartoon_contour() {
    use serde_json::json;
    let light = RgbaImage::from_fn(101, 101, |x, _| {
        if x <= 50 {
            Rgba([255; 4])
        } else {
            Rgba([0, 0, 0, 255])
        }
    });
    let a = filter_chart("lightglow", json!({"strength":0.5,"blend":0.0}), &light, 0.);
    let b = filter_chart("darkglow", json!({"strength":0.5,"blend":0.0}), &light, 0.);
    assert!(a[(51, 50)][0] > 50 && a[(75, 50)][0] == 0);
    assert_eq!(a[(49, 50)].0, [255; 4]);
    assert!(b[(50, 50)][0] < 205 && b[(25, 50)][0] == 255);
    assert_eq!(b[(51, 50)].0, [0, 0, 0, 255]);
    let mut silhouette = light.clone();
    for p in silhouette.pixels_mut() {
        if p[0] == 0 {
            p[3] = 0;
        }
    }
    let c = filter_chart(
        "softglow",
        json!({"strength":0.5,"outsideAlpha":1.0,"blend":0.0}),
        &silhouette,
        0.,
    );
    assert!(c[(51, 50)][3] > 50 && c[(75, 50)][3] == 0);
    assert_eq!(c[(51, 50)][3], c[(51, 50)][0]);
    let ink = filter_chart("cartoon", json!({"outline_color":"#ff00ff"}), &light, 0.);
    for x in 1..100 {
        assert_eq!(
            ink[(x, 50)].0,
            if x == 50 || x == 51 {
                [255, 0, 255, 255]
            } else {
                light[(x, 50)].0
            }
        );
    }
}
#[test]
fn magnifier_samples_and_fill_background_extent() {
    use serde_json::json;
    let mut s = backdrop_fixture(100, "magnifybackground");
    let params = &mut s.layers[0].effects[0].parameters;
    params.insert("scale".into(), 2.into());
    params.insert("sample".into(), 0.into());
    let source = reopen(&mut fixture(100, 100, None)).render().unwrap();
    let magnified = reopen(&mut s).render().unwrap();
    assert_eq!(magnified[(52, 50)], source[(62, 50)]);
    assert_eq!(magnified[(15, 50)], source[(15, 50)]);
    s.layers[0].effects[0]
        .parameters
        .insert("scaleMask".into(), true.into());
    let expanded = reopen(&mut s).render().unwrap();
    assert_eq!(expanded[(40, 50)], source[(56, 50)]);
    let mut s = fixture(100, 100, None);
    s.layers[0].scale = [0.5, 0.5];
    assert!(add_catalog_effect(&mut s, "fillbehind"));
    let e = &mut s.layers[0].effects[0];
    for (k, v) in json!({"strength":0,"tintColor":"#ff00ff","tintStrength":1.0,"feather":0})
        .as_object()
        .unwrap()
    {
        e.parameters.insert(k.clone(), v.clone());
    }
    let fill = reopen(&mut s).render().unwrap();
    assert_eq!(fill[(15, 50)].0, [255, 0, 255, 255]);
    assert_eq!(fill[(50, 50)].0, [64, 100, 144, 255]);
}

#[test]
fn projected_shadow_and_light_transport() {
    use serde_json::json;
    let mut src = RgbaImage::new(101, 101);
    for y in 48..53 {
        for x in 63..68 {
            src[(x, y)] = Rgba([255; 4]);
        }
    }
    let shadow = filter_chart(
        "longshadow",
        json!({"angle":90.0,"size":0.2,"alpha":0.5}),
        &src,
        0.,
    );
    assert_eq!(shadow[(65, 60)].0, [0, 0, 0, 128]);
    assert_eq!(shadow[(65, 40)].0, [0; 4]);
    assert_eq!(shadow[(65, 80)].0, [0; 4]);
    assert_eq!(shadow[(65, 50)].0, [255; 4]);
    let radial = filter_chart(
        "radialshadow",
        json!({"light":[0,0],"size":0.2,"alpha":1.0,"color":"#0000ff"}),
        &src,
        0.,
    );
    assert_eq!(radial[(78, 50)].0, [0, 0, 255, 255]);
    assert_eq!(radial[(58, 50)].0, [0; 4]);
    assert_eq!(radial[(65, 60)].0, [0; 4]);
    let rays = filter_chart(
        "rays",
        json!({"strength":1.0,"blend":1.0,"fillColor":"#00ff00"}),
        &src,
        0.,
    );
    let p = rays[(75, 50)].0;
    assert!(p[1] > 40 && p[0] == 0 && p[2] == 0 && p[3] == p[1], "{p:?}");
    assert_eq!(rays[(58, 50)].0, [0; 4]);
    for p in src.pixels_mut() {
        if p[3] > 0 {
            *p = Rgba([80, 80, 80, 255]);
        }
    }
    let dim = filter_chart("rays", json!({"strength":1.0}), &src, 0.);
    assert_eq!(dim, src);
}

#[test]
fn surface_diffuse_and_background_height() {
    let mut s = backdrop_fixture(100, "bumpmap2");
    let set = |s: &mut EditorState, args: serde_json::Value| {
        for (k, v) in args.as_object().unwrap() {
            s.effect_catalog
                .as_ref()
                .unwrap()
                .get("bumpmap2")
                .unwrap()
                .validate_parameter(k, v)
                .unwrap();
            s.layers[0].effects[0]
                .parameters
                .insert(k.clone(), v.clone());
        }
    };
    set(
        &mut s,
        serde_json::json!({"shadingType":2,"height":0.0,"lightDepth":100,"lightDir":[0,0],"texNo":2,"texColor":"#8090a0","lightIntensity":0.5,"shine":0.0,"ambient":0.0}),
    );
    let flat = reopen(&mut s).render().unwrap();
    assert_eq!(flat[(70, 60)].0, [64, 72, 80, 255]);
    set(
        &mut s,
        serde_json::json!({"texNo":0,"ambient":1.0,"lightIntensity":0.0}),
    );
    let source = reopen(&mut fixture(100, 100, None)).render().unwrap();
    assert_eq!(reopen(&mut s).render().unwrap()[(70, 60)], source[(70, 60)]);
    set(
        &mut s,
        serde_json::json!({"imgNo":1,"texNo":2,"ambient":0.0,"lightIntensity":1.0,"height":1.0,"lightDir":[100,0]}),
    );
    let lit = reopen(&mut s).render().unwrap();
    set(&mut s, serde_json::json!({"lightDir":[-100,0]}));
    let reversed = reopen(&mut s).render().unwrap();
    // The two vertical edges of the chart's yellow disc have opposite slopes.
    assert!(lit[(59, 28)][0] < reversed[(59, 28)][0]);
    assert!(lit[(88, 28)][0] > reversed[(88, 28)][0]);
}

// This matrix verifies the real insertion, history and archive paths. Pixel
// meaning is tested separately per operation. A neutral default is allowed.
#[test]
fn runtime_history_archive_and_disable_matrix() {
    use crate::state::{LayerKind, LayerStroke};
    use exomotion_shared::effect_runtime::{stage, Stage};
    let mut s = fixture(48, 48, None);
    let registry = s.effect_catalog.unwrap();
    let mut exercised = 0;
    for d in &registry.definitions {
        let key = &d.key;
        let Some(op) = stage(key) else {
            continue;
        };
        let mut clip;
        let s = if matches!(key.as_str(), "stabilizer" | "facetrack") {
            clip = chart_clip();
            &mut clip
        } else {
            &mut s
        };
        s.layers.retain(|l| l.kind == LayerKind::Media);
        s.layers[0].effects.clear();
        s.select_layer(Some(s.layers[0].id.clone()));
        match op {
            Stage::Transform if key == "movealongpath" => {
                s.add_layer(
                    LayerKind::Shape,
                    "Follower",
                    "Rectangle",
                    egui::Color32::RED,
                );
            }
            Stage::Stroke => {
                s.add_layer(LayerKind::Drawing, "Path", "Drawing", egui::Color32::WHITE);
                s.layers[0].strokes.push(LayerStroke {
                    points: vec![[0., 0.], [0.25, 0.2], [0.9, 0.5]],
                    color: [255; 4],
                    size: 0.04,
                });
            }
            Stage::Text => {
                s.add_layer(LayerKind::Text, "Text 12", "Text", egui::Color32::WHITE);
                s.layers[0].text = "Test 12".into();
                if key == "fontweight" {
                    s.layers[0].text_style.face = crate::text_tool::Face::Lora;
                }
            }
            Stage::Geometry | Stage::Instance | Stage::Backdrop | Stage::Rig => {
                if key == "morphpath" {
                    s.add_layer(LayerKind::Shape, "Guide", "Triangle", egui::Color32::GREEN);
                }
                s.add_layer(LayerKind::Shape, "Mask", "Rectangle", egui::Color32::RED);
                s.layers[0].scale = [0.45, 0.6];
            }
            _ => {}
        }
        s.undo_stack.clear();
        s.redo_stack.clear();
        let original = reopen(s).render().unwrap();
        assert!(add_catalog_effect(s, key), "{key} {:?}", s.status);
        assert_eq!(s.undo_stack.len(), 1, "{key}");
        let initial = serde_json::to_value(&s.layers[0].effects).unwrap();
        s.undo();
        assert!(s.layers[0].effects.is_empty(), "{key}");
        s.redo();
        assert_eq!(
            initial,
            serde_json::to_value(&s.layers[0].effects).unwrap(),
            "{key}"
        );
        let applied = reopen(s).render().unwrap();
        let archive = crate::archive::zip(&s.project).unwrap();
        let project = crate::archive::read(&archive).unwrap();
        let mut r = Renderer::new(project).unwrap();
        assert_eq!(
            initial,
            serde_json::to_value(&r.state.layers[0].effects).unwrap(),
            "{key}"
        );
        let imported = r.render().unwrap();
        assert!(applied == imported, "{key} changed pixels after ZIP import");
        r.state.layers[0].effects[0].enabled = false;
        assert!(
            r.render().unwrap() == original,
            "{key} changed disabled output"
        );
        exercised += 1;
    }
    assert_eq!(
        exercised,
        registry.definitions.len(),
        "Missing native operations"
    );
    eprintln!("History and ZIP checks completed for {exercised} operations");
}

#[test]
fn local_wrapping_seams_masks_and_axis_projection() {
    let mut src = RgbaImage::from_fn(9, 9, |x, y| Rgba([(x * 20) as u8, (y * 20) as u8, 45, 255]));
    let at = |args| filter_chart("offset", args, &src, 0.);
    let moved = at(serde_json::json!({"offset":[2,-1]}));
    for x in 0..9 {
        for y in 0..9 {
            assert_eq!(moved[(x, y)], src[((x + 7) % 9, (y + 1) % 9)]);
        }
    }
    let seam = at(serde_json::json!({"offset":[2.5,0]}));
    assert_eq!(seam[(2, 4)][0], 80);
    let soft = at(serde_json::json!({"offset":[2,0],"feather":1.}));
    assert!(soft[(2, 4)][0] > 50 && soft[(1, 4)][0] < 110);
    for (angle, pos, expected) in [
        (0., (8, 2), (6, 2)),
        (90., (2, 8), (2, 6)),
        (45., (6, 6), (5, 5)),
        (45., (6, 2), (6, 2)),
    ] {
        let im = filter_chart(
            "stretchaxis",
            serde_json::json!({"scale":2.,"angle":angle}),
            &src,
            0.,
        );
        assert_eq!(im[pos], src[expected]);
    }
    src[(8, 4)] = Rgba([0; 4]);
    for (key, args) in [
        (
            "stretchaxis",
            serde_json::json!({"scale":2.,"contentOnly":true}),
        ),
        ("offset", serde_json::json!({"offset":[2,0],"mask":true})),
    ] {
        let masked = filter_chart(key, args, &src, 0.);
        assert_eq!(masked[(8, 4)].0, [0; 4]);
        assert_eq!(masked[(4, 4)][3], 255);
    }
}

#[test]
fn stepped_clock_holds_local_pose_through_reopen() {
    let mut s = fixture(96, 96, None);
    s.layers[0].start_sec = 0.5;
    motion_keys(&mut s.layers[0]);
    assert!(add_catalog_effect(&mut s, "timequant"));
    s.layers[0].effects[0]
        .parameters
        .insert("stepsPerSecond".into(), 8.into());
    let mut r = reopen(&mut s);
    let mut at = |n| {
        r.state.seek_frame(n);
        assert!((r.state.playhead_sec - n as f32 / 24.).abs() < 1e-6);
        r.render().unwrap()
    };
    let a = at(12);
    assert!(a == at(13) && a == at(14));
    let b = at(15);
    assert!(b != a && b == at(17) && a == at(14));
    r.state.select_layer(Some(r.state.layers[0].id.clone()));
    r.state.layers[0].effects[0].enabled = false;
    r.state.refresh_visual_clock();
    r.state.seek_frame(14);
    let moving = r.render().unwrap();
    assert!(moving != b && moving != a);
}

#[test]
fn seeded_motion_has_independent_axes_hold_and_continuity() {
    let mut s = fixture(200, 100, None);
    for k in ["randomjitter", "autoshake", "randomdisplace"] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, k));
        let e = &mut s.layers[0].effects[0];
        e.parameters.insert("mag".into(), 40.into());
        if k != "randomdisplace" {
            for (id, value) in [("freq", 4), ("slack", 0), ("angle", 90)] {
                e.parameters.insert(id.into(), value.into());
            }
        }
        let delta = |e: &exomotion_shared::project::Effect, t| {
            let mut d = crate::motion_effects::PoseDelta::default();
            d.add(e, t, 24., Vec2::new(200., 100.));
            Vec2::from(d.position) * Vec2::new(200., 100.)
        };
        let a = delta(e, 0.);
        let b = delta(e, 0.25);
        assert!(a != b && a == delta(e, 0.));
        if k == "randomjitter" {
            assert_eq!(delta(e, 0.249), a);
        } else {
            assert!((delta(e, 0.24999) - b).length() < 0.01);
            assert_ne!(delta(e, 0.125), a);
        }
        if k != "randomdisplace" {
            assert!(a.x.abs() < 1e-4 && b.x.abs() < 1e-4);
        }
        e.parameters.insert("seed".into(), 2.into());
        assert_ne!(delta(e, 0.25), b);
        for i in 0..90 {
            assert!(delta(e, i as f32 / 24.).length() <= 40.001);
        }
        e.strength = 0.;
        assert_eq!(delta(e, 0.25), Vec2::ZERO);
    }
}

#[test]
fn spatial_repeat_landmarks_and_seeded_radius() {
    use serde_json::json;
    let mut s = fixture(128, 128, None);
    s.layers.clear();
    s.add_layer(
        crate::state::LayerKind::Shape,
        "Dot",
        "Rectangle",
        egui::Color32::WHITE,
    );
    s.layers[0].scale = [0.06, 0.06];
    s.layers[0].position = [0.5, 0.5];
    for (key, settings, centers, clear) in [
        (
            "linearrepeat",
            json!({"count":2,"position":[40,0],"rangeOpacity":0.5}),
            vec![(84, 64), (104, 64)],
            (64, 84),
        ),
        (
            "gridrepeat",
            json!({"count":3,"position":[28,24],"stagger":10}),
            vec![(92, 64), (74, 88), (102, 88)],
            (64, 88),
        ),
        (
            "radialrepeat",
            json!({"count":4,"radius":36}),
            vec![(100, 64), (64, 100), (28, 64), (64, 28)],
            (81, 81),
        ),
        (
            "scatterrepeat",
            json!({"count":16,"radius":35,"scatterSeed":2}),
            vec![],
            (12, 12),
        ),
    ] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, key));
        let e = &mut s.layers[0].effects[0];
        for (k, v) in settings.as_object().unwrap() {
            e.parameters.insert(k.clone(), v.clone());
        }
        let im = reopen(&mut s).render().unwrap();
        assert_eq!(im[(64, 64)][3], 255);
        assert_eq!(im[clear][3], 0, "{key}");
        for at in centers {
            assert!(im[at][3] >= 126, "{key} {at:?}");
        }
        if key == "linearrepeat" {
            assert!(im[(84, 64)][3] > im[(104, 64)][3]);
            assert_eq!(im[(104, 64)][3], 128);
        }
        if key == "scatterrepeat" {
            let extent = im
                .enumerate_pixels()
                .filter(|(_, _, p)| p[3] != 0)
                .map(|(x, y, _)| (x as f32 - 63.5).hypot(y as f32 - 63.5))
                .fold(0., f32::max);
            assert!((20.0..42.0).contains(&extent), "{extent}");
            assert!(reopen(&mut s).render().unwrap() == im);
            s.layers[0].effects[0]
                .parameters
                .insert("evolution".into(), 1.into());
            assert!(reopen(&mut s).render().unwrap() != im);
        }
    }
}

#[test]
fn mp4_preserves_partial_coverage_on_black_and_png_keeps_alpha() {
    use std::process::Command;
    let mut s = fixture(96, 96, None);
    s.project.duration_frames = 2;
    s.duration_sec = 2. / 24.;
    s.layers[0].end_sec = 2. / 24.;
    // This patch has 50% coverage. The encoder must see
    // approximately (100,20,40), not the original straight RGB of (200,40,80).
    let png = reopen(&mut s).render().unwrap();
    let original = png[(10, 84)];
    assert_eq!(original[3], 128);
    let tmp = tempfile::tempdir().unwrap();
    let movie = tmp.path().join("alpha.mp4");
    native::write_frames(s.project, Format::Mp4, &movie, |_| Ok(())).unwrap();
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(movie)
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    assert_eq!(decoded.stdout.len(), 96 * 96 * 3 * 2);
    for frame in decoded.stdout.as_chunks::<{ 96 * 96 * 3 }>().0 {
        let i = (84 * 96 + 10) * 3;
        for c in 0..3 {
            assert!(
                frame[i + c].abs_diff(original[c] / 2) < 8,
                "{original:?} {:?}",
                &frame[i..i + 3]
            );
        }
    }
}

#[test]
fn spatial_transform_inverse_mask_and_fill() {
    use serde_json::json;
    let src = RgbaImage::from_fn(9, 9, |x, y| Rgba([(20 * x) as u8, (20 * y) as u8, 45, 255]));
    let filter = |p| filter_chart("rastertransform", p, &src, 0.);
    assert_eq!(filter(json!({})), src);
    let moved = filter(json!({"offset":[2,0],"scale":2,"angle":90}));
    assert_eq!(moved[(6, 6)], src[(5, 4)]);
    let a = filter(json!({"offset":[0.25,0],"sampling":1}));
    assert_eq!(a[(5, 4)][0], 95);
    assert_eq!(
        filter(json!({"offset":[0.25,0],"sampling":0}))[(5, 4)],
        src[(5, 4)]
    );
    let over = filter(json!({"offset":[2,0],"fill":0.5,"alpha":0.5}));
    assert_eq!(over[(0, 2)], Rgba([0, 20, 23, 128]));
    assert_eq!(over[(4, 2)], Rgba([40, 30, 34, 191]));
    let mut mark = RgbaImage::new(9, 9);
    mark[(1, 4)] = Rgba([255, 0, 0, 255]);
    let clip = filter_chart(
        "rastertransform",
        json!({"offset":[2,0],"mask":true}),
        &mark,
        0.,
    );
    assert!(clip.pixels().all(|c| c[3] == 0));
}

#[test]
fn spatial_tile_wrap_alternation_and_stagger() {
    use serde_json::json;
    let src = RgbaImage::from_fn(9, 9, |x, y| Rgba([(20 * x) as u8, (20 * y) as u8, 45, 255]));
    let filter = |p| filter_chart("tiles", p, &src, 0.);
    let tile = filter(json!({"zoom":3}));
    let mirror = filter(json!({"zoom":3,"mirror":true}));
    let stagger = filter(json!({"zoom":3,"offset":1./3.}));
    let vertical = filter(json!({"zoom":3,"offset":1./3.,"vertical":true}));
    for y in 0..9 {
        for x in 0..9 {
            assert_eq!(tile[(x, y)], src[(1 + 3 * (x % 3), 1 + 3 * (y % 3))]);
            let flip = |k: u32| {
                if k / 3 == 1 {
                    k
                } else {
                    (k / 3) * 3 + 2 - k % 3
                }
            };
            assert_eq!(mirror[(x, y)], tile[(flip(x), flip(y))]);
        }
    }
    assert_eq!(stagger[(4, 7)], tile[(3, 7)]);
    assert_eq!(vertical[(7, 4)], tile[(7, 3)]);
    assert_eq!(filter(json!({"angle":90}))[(6, 4)], src[(4, 2)]);
    assert_eq!(filter(json!({"zoom":2,"sizing":2}))[(8, 4)], src[(6, 4)]);
}

#[test]
fn spatial_voronoi_nearest_site_and_bisectors() {
    use serde_json::json;
    let mut src = RgbaImage::from_pixel(64, 64, Rgba([70, 50, 40, 255]));
    src[(24, 24)] = Rgba([0; 4]);
    let cells = filter_chart("voronoicells", json!({}), &src, 0.);
    let lines = filter_chart("voronoicells", json!({"lineWidth":0.18}), &src, 0.);
    assert_eq!(cells[(24, 24)][3], 0);
    let mut count = 0;
    for y in 0..64 {
        for x in 0..64 {
            if x == 24 && y == 24 {
                continue;
            }
            // Independently enumerate a much larger neighborhood and compare
            // Euclidean distances against the optimized running minimum.
            let mut first = (f64::MAX, 0.);
            let mut second = f64::MAX;
            for j in -6..=6 {
                for i in -6..=6 {
                    let n = |seed| crate::motion_effects::noise(i, j, seed) as f64;
                    let angle = n(0xd89409) * std::f64::consts::TAU;
                    let r = 0.08 + 0.16 * n(0x5523);
                    let d = ((x as f64 - 31.5) / 8. - i as f64 - r * angle.cos())
                        .hypot((y as f64 - 31.5) / 8. - j as f64 - r * angle.sin());
                    if d < first.0 {
                        second = first.0;
                        first = (d, n(0));
                    } else {
                        second = second.min(d);
                    }
                }
            }
            let c = cells[(x, y)];
            assert_eq!(c[0], c[1]);
            assert_eq!(c[1], c[2]);
            assert!(((1. - first.1) * 255. - c[0] as f64).abs() < 0.51);
            if second - first.0 < 0.1 {
                assert_eq!(lines[(x, y)], Rgba([0, 0, 255, 255]));
                count += 1;
            }
            if second - first.0 > 0.26 {
                assert_eq!(lines[(x, y)], c);
            }
        }
    }
    assert!(count > 100);
}

#[test]
fn spatial_smooth_edges_coverage_preserves_ink() {
    use serde_json::json;
    let src = RgbaImage::from_fn(64, 64, |x, y| match (x, y) {
        (0..32, 0..32) => Rgba([255, 0, 0, 255]),
        (32..64, 0..32) => Rgba([0, 255, 0, 255]),
        _ => Rgba([0; 4]),
    });
    let filter = |p| filter_chart("smoothedges", p, &src, 0.);
    assert_eq!(filter(json!({"strength":0})), src);
    let softened = filter(json!({"strength":0.4}));
    let masked = filter(json!({"strength":0.4,"mask":true}));
    assert_eq!(softened[(31, 12)], src[(31, 12)]);
    assert_eq!(softened[(32, 12)], src[(32, 12)]);
    assert!(softened[(14, 32)][3] > 0 && softened[(14, 31)][3] < 255);
    assert_eq!(masked[(14, 32)], Rgba([0; 4]));
    for y in 28..36 {
        let a = softened[(14, y)];
        assert_eq!(a[0], a[3]);
        assert_eq!([a[1], a[2]], [0, 0]);
        assert!(a[3] >= softened[(14, y + 1)][3]);
    }
    let mut state = fixture(64, 64, None);
    assert!(add_catalog_effect(&mut state, "smoothedges"));
    let e = &mut state.layers[0].effects[0];
    e.parameters.remove("strength");
    e.parameters.insert("blur".into(), json!(12));
    state.sync_project().unwrap();
    state
        .project
        .metadata
        .insert("exoalight.effectVersion".into(), 2.into());
    let reopened = EditorState::new(state.project, None);
    assert_eq!(
        reopened.layers[0].effects[0].parameters["strength"],
        json!(0.02)
    );
}

// The visual tests exercise the filters. This separately checks the typed
// sampler used by those filters against known curves and seeks in both directions.
#[test]
fn catalog_local_frame_interpolation_matrix() {
    use crate::motion_effects as fx;
    use exomotion_shared::effect_runtime::{accepts, stage};
    use serde_json::json;
    let state = fixture(32, 32, None);
    let mut count = 0;
    for d in &state.effect_catalog.unwrap().definitions {
        if stage(&d.key).is_none() {
            continue;
        }
        for p in &d.params {
            if !accepts(&d.key, &p.id) {
                continue;
            }
            let mut effect = exomotion_shared::project::Effect {
                id: "curve".into(),
                effect_type: format!("absent.{}", d.key),
                enabled: true,
                strength: 1.,
                parameters: Default::default(),
                keyframes: Default::default(),
            };
            let id = p.id.as_str();
            let lo = p.min;
            let hi = p.max;
            // A missing point range is represented by +/-f32::MAX in the
            // descriptor. Those values are finite, but interpolating them
            // overflows and tells us nothing about local-frame sampling.
            let bounded = p.max > p.min && p.min > -1.0e20 && p.max < 1.0e20;
            let (start, end, a, b) = match p.kind.as_str() {
                "float" | "angle" => (json!(lo), json!(hi), vec![lo], vec![hi]),
                "point" => {
                    let (l, h) = if bounded { (lo, hi) } else { (-1., 1.) };
                    (json!([l, h]), json!([h, l]), vec![l, h], vec![h, l])
                }
                "color" => (
                    json!("#ffff0000"),
                    json!("#0000ffff"),
                    vec![1., 0., 0., 1.],
                    vec![0., 1., 1., 0.],
                ),
                "wheel" | "xyz" => (
                    json!([10, 0, -1]),
                    json!([270, 1, 1]),
                    vec![10., 0., -1.],
                    vec![270., 1., 1.],
                ),
                "switch" => (json!(false), json!(true), vec![0.], vec![1.]),
                "choice" => {
                    let last = p.options.len().saturating_sub(1);
                    (json!(0), json!(last), vec![0.], vec![last as f32])
                }
                _ => continue,
            };
            count += 1;
            let held = matches!(p.kind.as_str(), "choice" | "switch");
            for interpolation in [
                Interpolation::Hold,
                Interpolation::Linear,
                Interpolation::Bezier,
            ] {
                if held && interpolation != Interpolation::Hold {
                    continue;
                }
                effect.keyframes.insert(
                    p.id.clone(),
                    vec![
                        Keyframe {
                            curve: None,
                            frame: 4,
                            value: start.clone(),
                            interpolation,
                        },
                        Keyframe {
                            curve: None,
                            frame: 12,
                            value: end.clone(),
                            interpolation,
                        },
                    ],
                );
                for (frame, linear, eased) in [
                    (0., 0., 0.),
                    (4., 0., 0.),
                    (6., 0.25, 0.15625),
                    (8., 0.5, 0.5),
                    (10., 0.75, 0.84375),
                    (12., 1., 1.),
                    (16., 1., 1.),
                    (6., 0.25, 0.15625),
                ] {
                    let t: f32 = match interpolation {
                        Interpolation::Linear => linear,
                        Interpolation::Bezier => eased,
                        Interpolation::Hold => {
                            if frame >= 12. {
                                1.
                            } else {
                                0.
                            }
                        }
                    };
                    let actual = match p.kind.as_str() {
                        "point" => fx::pair(&effect, id, frame, [f32::NAN; 2]).to_vec(),
                        "wheel" | "xyz" => fx::wheel(&effect, id, frame, [f32::NAN; 3]).to_vec(),
                        "color" => fx::tint(&effect, id, frame, 0).to_vec(),
                        _ => vec![fx::value(&effect, id, frame, f32::NAN)],
                    };
                    for ((left, right), got) in a.iter().zip(&b).zip(actual) {
                        let expected = left * (1. - t) + right * t;
                        let tol = f32::EPSILON * 4. * left.abs().max(right.abs()).max(1.);
                        assert!(got.is_finite() && (got-expected).abs()<=tol,
                            "{}.{id} at {frame} with {interpolation:?} expected {expected}, got {got}",d.key);
                    }
                }
            }
        }
    }
    eprintln!("{count} native parameter tracks");
    assert!(count >= 755);
}

fn hex_chart() -> RgbaImage {
    RgbaImage::from_fn(101, 101, |x, y| {
        Rgba([(2 * x) as u8, (2 * y) as u8, 20, 255])
    })
}

#[test]
fn hex_rotate_fixed_centers_and_local_quarter_turns() {
    use serde_json::json;
    let src = hex_chart();
    let render = |args| filter_chart("hexagontilerotate", args, &src, 0.);
    let rot = render(json!({"rotate":90,"size":19.802}));
    for x in [30, 50, 70] {
        assert_eq!(rot[(x, 50)], src[(x, 50)]);
        assert_eq!(rot[(x + 4, 50)], src[(x, 46)]);
    }
    assert_eq!(render(json!({"rotate":0})), src);
    let swirl = render(json!({"rotate":0,"size":19.802,"warpAngle":180}));
    assert_eq!(swirl[(55, 50)], src[(50, 45)]);
    let random = |seed| render(json!({"twirl":90,"seed":seed}));
    assert_eq!(random(2), random(2));
    assert!(random(1) != random(2));
    let offset = render(json!({"rotate":90,"position":[5,0]}));
    assert_eq!(offset[(55, 50)], src[(55, 50)]);
}

#[test]
fn hex_shift_seeded_translation_per_cell() {
    use egui::vec2;
    use serde_json::json;
    let src = hex_chart();
    let render = |args| filter_chart("hexagontileshift", args, &src, 0.);
    let im = render(json!({"size":19.802,"seed":2}));
    let displacement =
        |x, y| vec2(im[(x, y)][0] as f32, im[(x, y)][1] as f32) - vec2(x as f32, y as f32) * 2.;
    let a = displacement(50, 50);
    assert!((a.length() - 20.2).abs() < 0.75);
    assert_eq!(a, displacement(55, 53));
    assert_ne!(a, displacement(70, 50));
    assert_ne!(a, displacement(60, 67));
    assert_eq!(render(json!({"strength":0})), src);
    assert_eq!(render(json!({"size":19.802,"seed":2})), im);
    assert!(render(json!({"size":19.802,"seed":3})) != im);
    let mut cut = src.clone();
    cut[(50, 50)] = Rgba([0; 4]);
    for key in ["hexagontileshift", "hexagontiling"] {
        assert_eq!(
            filter_chart(key, json!({"maskToLayer":true}), &cut, 0.)[(50, 50)][3],
            0
        );
    }
}

#[test]
fn hex_tiling_six_neighbors_seam_and_crop() {
    use serde_json::json;
    let src = hex_chart();
    let render = |args| filter_chart("hexagontiling", args, &src, 0.);
    let im = render(json!({"size":19.802,"lineWidth":0.1,"feather":0.2}));
    for xy in [(30, 50), (70, 50), (40, 33), (60, 33), (40, 67), (60, 67)] {
        let c = im[xy];
        assert!(
            c[0].abs_diff(100) <= 1 && c[1].abs_diff(100) <= 4,
            "{xy:?} {c:?}"
        );
    }
    assert_eq!(im[(60, 50)][3], 0);
    assert!(im[(59, 50)][3].abs_diff(128) <= 1);
    assert_eq!(im[(58, 50)][3], 255);
    assert_eq!(im[(54, 50)], im[(74, 50)]);
    assert_eq!(
        render(json!({"size":19.802,"texCrop":3,"edgeMode":0}))[(55, 50)][3],
        0
    );
    assert_eq!(render(json!({"size":19.802,"texCrop":3}))[(55, 50)][0], 50);
}

#[test]
fn hex_array_color_classes_and_partial_coverage() {
    use serde_json::json;
    let mut src = hex_chart();
    src[(50, 50)] = Rgba([30, 40, 50, 128]);
    src[(70, 50)] = Rgba([0; 4]);
    let render = |args| filter_chart("hexgrid", args, &src, 0.);
    let im = render(json!({"colorMode":3,"size":19.802}));
    assert_eq!(im[(50, 50)].0, [0, 0, 128, 128]);
    assert_eq!(im[(70, 50)].0, [0; 4]);
    assert_eq!(im[(69, 50)].0, [255, 0, 0, 255]);
    assert_eq!(im[(30, 50)].0, [0, 255, 0, 255]);
    assert_eq!(im[(60, 50)], src[(60, 50)]);
    assert_eq!(
        render(json!({"size":19.802,"alphaScale":true}))[(56, 50)],
        src[(56, 50)]
    );
    assert_eq!(
        render(json!({"copyAlpha":true}))[(50, 50)].0,
        [15, 20, 89, 128]
    );
    assert_eq!(render(json!({"blendMode":4}))[(50, 50)][3], 0);
    assert_eq!(render(json!({"alpha":0})), src);
}

fn spherical_chart(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([x as u8, y as u8, ((x * 5 + y * 17) % 221) as u8, 255])
    })
}

#[test]
fn sphere_yaw_wrap_and_poles() {
    use serde_json::json;
    let mut chart = spherical_chart(128, 65);
    for y in 0..65 {
        chart[(0, y)] = Rgba([0; 4]);
    }
    let project = |params| filter_chart("reorient360", params, &chart, 0.);
    assert_eq!(project(json!({})), chart);
    assert_eq!(project(json!({"rotate":[0,360,0]})), chart);
    let quarter = project(json!({"rotate":[0,90,0]}));
    for y in 0..65 {
        for x in 0..128 {
            assert_eq!(quarter[(x, y)], chart[((x + 32) % 128, y)], "{x},{y}");
        }
    }
    assert_eq!(project(json!({"yaw":90})), quarter);
    let seam = project(json!({"rotate":[0,1.40625,0]}));
    assert_eq!(seam[(127, 32)][3], 128);
    assert_eq!(seam[(127, 32)][0], 64);
    let src = spherical_chart(129, 65);
    let rotate = |angles| filter_chart("reorient360", json!({"rotate":angles}), &src, 0.);
    assert_eq!(rotate([90, 0, 0])[(64, 32)], src[(64, 0)]);
    assert_eq!(rotate([-90, 0, 0])[(64, 32)], src[(64, 64)]);
    let rolled = rotate([0, 0, 90]);
    assert_eq!(rolled[(64, 32)], src[(64, 32)]);
    assert!(rolled[(80, 32)][1].abs_diff(48) <= 1);
}

#[test]
fn spherical_viewer_camera_landmarks() {
    use serde_json::json;
    let src = spherical_chart(201, 101);
    let view = |p| filter_chart("viewer360", p, &src, 0.);
    let image = view(json!({}));
    assert_eq!(image[(100, 50)], src[(100, 50)]);
    assert_eq!(image[(0, 50)][3], 0);
    assert_eq!(image[(11, 50)][3], 255);
    assert_eq!(image[(189, 50)][0], 125);
    let turned = view(json!({"rotate":[0,90,0]}));
    assert_eq!(turned[(100, 50)][0], 150);
    let from_q = view(json!({"orient":[0,1,0,1]}));
    for (a, b) in turned.pixels().zip(from_q.pixels()) {
        for i in 0..4 {
            assert!(a[i].abs_diff(b[i]) <= 1);
        }
    }
    let far = view(json!({"dist":2}));
    assert_eq!(far[(189, 50)][0], 115);
    assert_eq!(view(json!({"aspectRatio":2}))[(45, 50)][3], 0);
    assert_eq!(view(json!({"scale":0.5}))[(151, 50)][3], 0);
    assert_eq!(view(json!({"projection":1})), src);
    let legacy = view(json!({"frame":1,"fov":60,"eyeDistance":0.5}));
    assert_eq!(legacy[(145, 50)][0], 111);
}

#[test]
fn spherical_combined_flatten_and_frame_ratio() {
    use serde_json::json;
    let src = spherical_chart(201, 101);
    let render = |p| filter_chart("vrcombined", p, &src, 0.);
    assert_eq!(render(json!({})), src);
    let ray = json!({"rotate":[-15,75,7]});
    assert_eq!(
        render(ray.clone()),
        filter_chart("reorient360", ray, &src, 0.)
    );
    let view = render(json!({"flatten":true}));
    assert_eq!(view, filter_chart("viewer360", json!({}), &src, 0.));
    let square = render(json!({"flatten":true,"w":9,"h":9}));
    assert_eq!(square[(49, 50)][3], 0);
    assert_eq!(square[(50, 50)][3], 255);
    assert_eq!(square[(150, 50)][0], 125);
    assert_eq!(square[(100, 100)][1], 75);
    let tall = render(json!({"flatten":true,"w":9,"h":18}));
    assert_eq!(tall[(126, 50)][3], 0);
    assert_eq!(tall[(125, 50)][0], 125);
    assert!(render(json!({"flatten":true,"dist":0.2}))[(150, 50)][0] > view[(150, 50)][0]);
}

#[test]
fn sphere_orientation_tracks_normalize_and_reopen() {
    use exomotion_shared::project::Effect;
    use serde_json::json;
    for key in ["viewer360", "reorient360", "vrcombined"] {
        let mut s = fixture(128, 64, None);
        assert!(add_catalog_effect(&mut s, key));
        let def = s.effect_catalog.as_ref().unwrap().get(key).unwrap();
        for (id, v) in [
            ("orient", json!([0, 0, 0, 0])),
            ("orient", json!([0, 1, 0])),
            ("rotate", json!([0, 3601, 0])),
        ] {
            assert!(def.validate_parameter(id, &v).is_err());
        }
        let e = &mut s.layers[0].effects[0];
        let sample = |e: &Effect, f| crate::motion_effects::orientation(e, "orient", f);
        for curve in [
            Interpolation::Linear,
            Interpolation::Bezier,
            Interpolation::Hold,
        ] {
            e.keyframes.insert(
                "orient".into(),
                vec![
                    Keyframe {
                        curve: None,
                        frame: 4,
                        value: json!([0, 0, 0, 1]),
                        interpolation: curve,
                    },
                    Keyframe {
                        curve: None,
                        frame: 12,
                        value: json!([0, -1, 0, -1]),
                        interpolation: curve,
                    },
                ],
            );
            for (frame, t) in [
                (0., 0.),
                (4., 0.),
                (6., 0.25),
                (8., 0.5),
                (12., 1.),
                (6., 0.25),
            ] {
                let u: f32 = match curve {
                    Interpolation::Linear => t,
                    Interpolation::Bezier => t * t * (3. - 2. * t),
                    Interpolation::Hold => {
                        if t == 1. {
                            1.
                        } else {
                            0.
                        }
                    }
                };
                let theta = u * std::f32::consts::FRAC_PI_4;
                let [x, y, z, w] = sample(e, frame);
                assert!(
                    x.abs() + z.abs() < 1e-6
                        && (y.abs() - theta.sin()).abs() < 1e-5
                        && (w.abs() - theta.cos()).abs() < 1e-5
                );
            }
        }
        e.keyframes.get_mut("orient").unwrap()[0].interpolation = Interpolation::Linear;
        let mut r = reopen(&mut s);
        r.state.seek_frame(8);
        let mid = r.render().unwrap();
        r.state.seek_frame(4);
        assert!(mid != r.render().unwrap());
        let mut saved =
            Renderer::new(crate::archive::read(&crate::archive::zip(&s.project).unwrap()).unwrap())
                .unwrap();
        saved.state.seek_frame(8);
        assert_eq!(mid, saved.render().unwrap());
    }
}

#[test]
fn sphere_excludes_guard_pixels_at_half_pixel_bounds() {
    let mut s = fixture(128, 64, None);
    assert!(add_catalog_effect(&mut s, "reorient360"));
    s.layers[0].effects[0]
        .parameters
        .insert("rotate".into(), serde_json::json!([0, 90, 0]));
    let mut src = RgbaImage::from_fn(132, 68, |x, y| {
        if (2..130).contains(&x) && (2..66).contains(&y) {
            Rgba([(x - 2) as u8, (y - 2) as u8, 0, 255])
        } else {
            Rgba([0; 4])
        }
    });
    crate::pixel_effects::process(
        &mut src,
        &s.layers[0],
        0.,
        crate::pixel_effects::Grid {
            canvas: Vec2::new(132., 68.),
            origin: Vec2::ZERO,
            unit: 1.,
            fps: 24.,
            content: Rect::from_min_max(Pos2::new(2.5, 2.5), Pos2::new(130.5, 66.5)),
        },
    );
    for (x, y, pixel) in src.enumerate_pixels() {
        let expected = if (2..130).contains(&x) && (2..66).contains(&y) {
            [((x - 2 + 32) % 128) as u8, (y - 2) as u8, 0, 255]
        } else {
            [0; 4]
        };
        assert_eq!(pixel.0, expected, "at {x},{y}");
    }
}

#[test]
fn sphere_yaw_stays_in_source_space_on_rotated_media() {
    let mut s = fixture(128, 128, None);
    assert!(add_catalog_effect(&mut s, "reorient360"));
    s.layers[0].effects[0]
        .parameters
        .insert("rotate".into(), serde_json::json!([0, 90, 0]));
    let upright = reopen(&mut s).render().unwrap();
    for degrees in [90_f32, 45.] {
        s.layers[0].rotation = degrees;
        let rotated = reopen(&mut s).render().unwrap();
        let (sin, cos) = degrees.to_radians().sin_cos();
        for (x, y) in [(32, 64), (64, 64), (60, 35), (88, 30), (88, 64)] {
            let (u, v) = (x as f32 - 63.5, y as f32 - 63.5);
            let px = (63.5 + u * cos - v * sin).round() as u32;
            let py = (63.5 + u * sin + v * cos).round() as u32;
            let sample = rotated[(px, py)];
            let expected = upright[(x, y)];
            assert!(
                sample
                    .0
                    .iter()
                    .zip(expected.0)
                    .all(|(a, b)| a.abs_diff(b) <= 6),
                "at {degrees}° and {px},{py}, {sample:?} vs {expected:?}"
            );
        }
    }
}

fn beat_pose(key: &str, t: f32) -> crate::state::Layer {
    let mut s = fixture(90, 90, None);
    assert!(add_catalog_effect(&mut s, key));
    let layer = &mut s.layers[0];
    layer.position = [0.5; 2];
    layer.scale = [1.; 2];
    layer.start_sec = 1.;
    crate::motion_effects::animated(layer, 1. + t, 24., Vec2::splat(90.)).unwrap()
}
#[test]
fn local_beatzoom() {
    let peak = beat_pose("beatzoom", 0.5);
    assert!((peak.scale[0] - 1.15).abs() < 1e-5);
    assert!(peak.scale[0] > beat_pose("beatzoom", 0.75).scale[0]);
}
#[test]
fn local_beatrotate() {
    assert_eq!(beat_pose("beatrotate", 0.).rotation, 6.);
    assert_eq!(beat_pose("beatrotate", 0.5).rotation, -6.);
    assert!(beat_pose("beatrotate", 0.5).scale[1] > 1.09);
}
#[test]
fn local_beatshake() {
    let hit = beat_pose("beatshake", 0.);
    assert!((hit.position[0] - 0.54).abs() < 1e-5);
    assert_eq!(hit.position[1], 0.5);
    assert!(beat_pose("beatshake", 1. / 28.).position[0] < 0.5);
}

#[path = "tile_checks.rs"]
mod tile_checks;

#[cfg(not(target_os = "android"))]
#[path = "track_checks.rs"]
mod track_checks;
