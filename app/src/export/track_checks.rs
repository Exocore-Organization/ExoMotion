//! Exercise motion analysis with real MP4 decoding, including the coalescing
//! preview worker, the exact renderer and the project archive.
use super::{add_catalog_effect, fixture, reopen, EditorState, Renderer, RgbaImage};
use eframe::egui::{ColorImage, Context};
use serde_json::json;
use std::{
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

fn moving_video() -> Vec<u8> {
    // Shake a textured surface by eight pixels between alternating frames.
    // A white square is the landmark. A changing strip below the landmark
    // distinguishes perfectly registered frames after a seek.
    let mut gray = Vec::with_capacity(96 * 96 * 12);
    for i in 0..12 {
        let dx = if i % 2 == 0 { -4 } else { 4 };
        for y in 0_i32..96 {
            for x in 0_i32..96 {
                let u = x - dx;
                let a = u.div_euclid(4);
                let b = y.div_euclid(4);
                gray.push(if (u - 48).abs() <= 3 && (y - 48).abs() <= 3 {
                    255
                } else if (72..76).contains(&y) {
                    20 + 10 * i
                } else {
                    (20 + (109 * a + 37 * b + 29 * a * b).rem_euclid(147)) as u8
                });
            }
        }
    }
    encode(&gray, "gray", "96x96")
}

fn encode(frames: &[u8], format: &str, size: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("motion.raw"), frames).unwrap();
    let out = Command::new("ffmpeg")
        .current_dir(dir.path())
        .args([
            "-v",
            "error",
            "-nostdin",
            "-f",
            "rawvideo",
            "-pixel_format",
            format,
            "-video_size",
            size,
            "-framerate",
            "24",
            "-i",
            "motion.raw",
            "-frames:v",
            "12",
            "-c:v",
            "libx264",
            "-threads",
            "1",
            "-crf",
            "8",
            "-pix_fmt",
            "yuv420p",
            "motion.mp4",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read(dir.path().join("motion.mp4")).unwrap()
}

// Use the same moving landscape for both thumbnails. Face tracking crops in
// on the smiling sun. Stabilization holds the whole landscape steady.
fn render_tiles(out: &std::path::Path) {
    let mut chart = super::chart(128, 128);
    for (x, y, pixel) in chart.enumerate_pixels_mut() {
        let dx = x as i32 - 94;
        let dy = y as i32 - 36;
        let eye = (dx.abs() - 6).pow(2) * 2 + (dy + 4).pow(2) <= 8;
        let smile = dy >= 4 && (48..=91).contains(&(dx * dx + dy * dy));
        if eye || smile {
            *pixel = image::Rgba([44, 31, 72, 255]);
        } else if pixel[3] != 255 {
            *pixel = image::Rgba([39, 27, 108, 255]);
        }
    }
    let mut frames = Vec::with_capacity(12 * 128 * 128 * 4);
    for i in 0..12 {
        let offset = if i % 2 == 0 { 4 } else { 124 };
        for y in 0..128 {
            for x in 0..128 {
                frames.extend_from_slice(&chart[((x + offset) % 128, y)].0);
            }
        }
    }
    let mut s = fixture(128, 128, Some(encode(&frames, "rgba", "128x128")));
    std::fs::create_dir_all(out).unwrap();
    let raw = at(&mut reopen(&mut s), 11);
    for (key, params) in [
        ("stabilizer", json!({"stabilization":3})),
        (
            "facetrack",
            json!({"target":[90.5/128.,36.5/128.],"zoom":2.4,"smoothing":0}),
        ),
    ] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, key));
        s.layers[0].effects[0]
            .parameters
            .extend(params.as_object().unwrap().clone());
        if std::env::var_os("EXO_FX_MOTION").is_some() {
            let mut renderer = reopen(&mut s);
            renderer.state.seek_frame(11);
            super::motion_sheet(out, key, renderer);
        }
        let tile = at(&mut reopen(&mut s), 11);
        assert!(tile != raw, "{key} left the moving landscape unchanged");
        tile.save(out.join(format!("{key}.png"))).unwrap();
    }
}

fn landmark(image: &RgbaImage) -> f32 {
    let mut sum = 0.;
    let mut count = 0;
    for (x, _, p) in image.enumerate_pixels() {
        if p[0] > 210 && p[3] == 255 {
            sum += x as f32;
            count += 1;
        }
    }
    assert!(count > 16, "Missing white landmark");
    sum / count as f32
}

fn texture(ctx: &Context, state: &EditorState) -> Option<Arc<ColorImage>> {
    let layer = &state.layers[0];
    let id = state.image_previews.get(&layer.id)?.0.id();
    crate::pixel_effects::source(ctx, layer, id)
}

fn at(r: &mut Renderer, index: i64) -> RgbaImage {
    r.state.seek_frame(index);
    r.render().unwrap()
}

fn wait_preview(
    videos: &mut crate::media::Videos,
    ctx: &Context,
    s: &mut EditorState,
    expected: &ColorImage,
    index: i64,
) {
    s.seek_frame(index);
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        videos.update(ctx, s);
        if texture(ctx, s).as_deref() == Some(expected) {
            assert_ne!(s.status.as_deref(), Some("Analyzing video motion…"));
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Preview failed to reach frame {index}: {:?}",
            s.status
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn frame_cache_replays_exact_mp4_pixels_after_a_reverse_seek() {
    use eframe::egui::{self, Pos2, Rect, Vec2};
    let mut s = fixture(96, 96, Some(moving_video()));
    s.dirty = false;
    s.preview_frames.set_limit(8 << 20);
    let ctx = Context::default();
    let mut videos = crate::media::Videos::default();
    let mut textures = std::collections::HashMap::new();
    let stage = Rect::from_min_size(Pos2::ZERO, Vec2::splat(96.));
    let mut replay = |index: i64, cached: bool| {
        s.seek_frame(index);
        if cached {
            videos.clear();
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let out = ctx.run_ui(Default::default(), |ui| {
                let rig = crate::rig::Frame::preview(&s);
                crate::frame_cache::render(&ui.painter_at(stage), stage, &mut s, &mut videos, &rig);
            });
            for (&id, deltas) in &out.textures_delta.set {
                let egui::ImageData::Color(image) = &deltas[0].image;
                textures.insert(id, image.clone());
            }
            let ready = if cached {
                assert!(out
                    .textures_delta
                    .set
                    .keys()
                    .all(|id| *id == egui::TextureId::default()));
                true
            } else {
                s.image_previews.get(&s.layers[0].id).is_some_and(|(t, _)| {
                    s.preview_frames.holds(t.id()) && out.textures_delta.set.contains_key(&t.id())
                })
            };
            let mut pixels = RgbaImage::new(96, 96);
            if ready {
                let items = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
                exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &items, &textures).unwrap();
            }
            for id in &out.textures_delta.free {
                textures.remove(id);
            }
            out.drop_without_applying_deltas();
            if ready {
                return pixels;
            }
            assert!(
                Instant::now() < deadline,
                "Frame {index} was never ready: {:?}",
                s.status
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let first = replay(0, false);
    let last = replay(11, false);
    assert!((landmark(&last) - landmark(&first) - 8.).abs() < 0.5);
    assert_eq!(replay(0, true), first);
    assert_eq!(replay(11, true), last);
}

#[test]
fn tracking_mp4_preview_archive_and_disable() {
    let mut s = fixture(96, 96, Some(moving_video()));
    let mut raw = reopen(&mut s);
    let original = [0, 11].map(|i| at(&mut raw, i));
    let bypass = texture(&raw.ctx, &raw.state).unwrap();
    assert!((landmark(&original[1]) - landmark(&original[0]) - 8.).abs() < 0.5);

    for key in ["stabilizer", "facetrack"] {
        s.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut s, key), "{key} {:?}", s.status);
        let settings = if key == "stabilizer" {
            json!({"stabilization":3})
        } else {
            json!({"target":[44.5/96.,48.5/96.],"position":[60.5/96.,48.5/96.],"zoom":1.25,"smoothing":0})
        };
        s.layers[0].effects[0]
            .parameters
            .extend(settings.as_object().unwrap().clone());
        let mut exact = reopen(&mut s);
        let expected = [0, 11].map(|i| at(&mut exact, i));
        let [first, last] = expected.each_ref().map(landmark);
        assert!(
            (first - last).abs() < 2.,
            "{key} drifted from {first} to {last}"
        );
        let center = if key == "stabilizer" { 48. } else { 60. };
        assert!(
            (first - center).abs() < 1.5 && (last - center).abs() < 1.5,
            "{key} misplaced landmark at {first}, {last}"
        );
        assert!(expected[0] != expected[1], "{key} repeated a stale frame");
        assert!(
            at(&mut exact, 0) == expected[0],
            "{key} failed reverse seek"
        );

        let zipped = crate::archive::zip(&s.project).unwrap();
        let project = crate::archive::read(&zipped).unwrap();
        let mut restored = Renderer::new(project.clone()).unwrap();
        assert_eq!(restored.state.layers[0].effects, s.layers[0].effects);
        let mut preview = EditorState::new(project, None);
        let mut videos = crate::media::Videos::default();
        let ctx = Context::default();
        // Cancel before the async decoder has delivered its first picture.
        // Re-enabling must analyze again even if the playhead stays still.
        preview.seek_frame(0);
        videos.update(&ctx, &mut preview);
        assert_eq!(preview.status.as_deref(), Some("Analyzing video motion…"));
        preview.layers[0].effects[0].enabled = false;
        videos.update(&ctx, &mut preview);
        assert!(preview.status.is_none());
        preview.layers[0].effects[0].enabled = true;
        for (i, reference) in [0, 11].into_iter().zip(&expected) {
            assert!(
                at(&mut restored, i) == *reference,
                "{key} changed after ZIP at {i}"
            );
            let pixels = texture(&restored.ctx, &restored.state).unwrap();
            wait_preview(&mut videos, &ctx, &mut preview, &pixels, i);
        }
        // Toggle while paused. The cached decoder may produce no new frame.
        restored.state.layers[0].effects[0].enabled = false;
        preview.layers[0].effects[0].enabled = false;
        assert!(
            at(&mut restored, 11) == original[1],
            "{key} disabled at frame 11"
        );
        wait_preview(&mut videos, &ctx, &mut preview, &bypass, 11);
        assert!(
            at(&mut restored, 0) == original[0],
            "{key} disabled at frame 0"
        );
    }
    if let Some(dir) = std::env::var_os("EXO_FX_OUTPUT") {
        render_tiles(std::path::Path::new(&dir));
    }
}
