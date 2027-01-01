//! A clip-local, non-destructive horizontal tile clock for 2D scenery.
//! Ordinary views use at most 17 quads. Camera coverage generates only
//! visible horizontal repeats (bounded), never frame images or layers.
use crate::state::{self, EditorState, Layer, LayerKind};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

pub(crate) const MAX_TILES: u8 = 16;
// A normal camera uses only a handful of visible repeats. Keep deliberately
// extreme zoom-outs bounded independently of camera distance or pan offset.
const MAX_CAMERA_QUADS: usize = 513;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    /// Positive rates move the landscape left, negative rates move it right.
    pub rate: f64,
    pub phase: f32,
    pub tiles: u8,
    pub pixel_snap: bool,
    /// Repeat beyond the authored left/right edge in the active camera view.
    pub camera_extend: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { rate: 0.6, phase: 0., tiles: 1, pixel_snap: true, camera_extend: true }
    }
}
impl Settings {
    pub fn validate(self) -> Result<(), String> {
        if !self.rate.is_finite() {
            return Err("World Scroll rate must be a finite number (tiles/sec)".into());
        }
        if !self.phase.is_finite() || !(0. ..=1.).contains(&self.phase) {
            return Err("World Scroll phase must be a fraction from 0 to 1".into());
        }
        if !(1..=MAX_TILES).contains(&self.tiles) {
            return Err("World Scroll supports 1–16 visible tiles".into());
        }
        Ok(())
    }

    /// Wrap the exact represented binary product before adding the phase.
    /// Even a finite rate whose product would overflow f64 is safe; random
    /// access never walks through wraps or accumulates state.
    pub fn phase_at(self, seconds: f32) -> f32 {
        if self.validate().is_err() || !seconds.is_finite() {
            return 0.;
        }
        let travel = product_fraction(self.rate.abs(), f64::from(seconds.max(0.)));
        let signed = if self.rate.is_sign_negative() { -travel } else { travel };
        let p = (f64::from(self.phase) + signed).rem_euclid(1.) as f32;
        if p >= 1. { 0. } else { p }
    }

    fn sampled_phase(self, seconds: f32, columns: u32) -> f32 {
        let p = self.phase_at(seconds);
        if self.pixel_snap {
            let n = columns.max(1) as f32;
            ((p * n).round() / n).rem_euclid(1.)
        } else {
            p
        }
    }

    /// Destination fractions and their source UV fractions. Every boundary
    /// is computed from the same phase, so there is no gap or overlap.
    fn segments(self, seconds: f32, columns: u32) -> Vec<([f32; 2], [f32; 2])> {
        if self.validate().is_err() {
            return vec![([0., 1.], [0., 1.])];
        }
        let p = self.sampled_phase(seconds, columns);
        let n = f32::from(self.tiles);
        (0..=self.tiles).filter_map(|j| {
            let k = f32::from(j);
            let x = [(k - p) / n, (k + 1. - p) / n].map(|v| v.clamp(0., 1.));
            if x[1] <= x[0] {
                return None;
            }
            let uv = x.map(|v| (v * n + p - k).clamp(0., 1.));
            Some((x, uv))
        }).collect()
    }

    /// Tile only the inverse-projected camera window. A far pan does not
    /// generate intervening geometry between the authored layer and the lens.
    /// Preserve the source tile scale and its existing clip-local phase.
    fn camera_segments(self, seconds: f32, columns: u32, range: [f32; 2])
        -> Vec<([f32; 2], [f32; 2])>
    {
        let [left, right] = range.map(f64::from);
        if self.validate().is_err() || !left.is_finite() || !right.is_finite() || right <= left {
            return self.segments(seconds, columns);
        }
        if left >= 0. && right <= 1. {
            return self.segments(seconds, columns);
        }
        let phase = f64::from(self.sampled_phase(seconds, columns));
        let tiles = f64::from(self.tiles);
        let start = left * tiles + phase;
        let end = right * tiles + phase;
        let span = end - start;
        if !span.is_finite() || span <= 0. {
            return self.segments(seconds, columns);
        }

        // If an extreme zoom-out exposes more than our geometry budget,
        // reduce sampling density while still covering the camera, keeping
        // the original phase at the visible left edge. Ordinary zoom keeps
        // exact source size and never alters the authored setting.
        let cycles = span.min((MAX_CAMERA_QUADS - 2) as f64);
        let p = start.rem_euclid(1.);
        let slope = cycles / (right - left);
        let n = (p + cycles).ceil() as usize;
        let mut segments = Vec::with_capacity(n);
        for j in 0..n {
            let k = j as f64;
            let a = (k - p).clamp(0., cycles);
            let b = (k + 1. - p).clamp(0., cycles);
            if b <= a { continue; }
            let lo = if a == 0. { left } else { left + a / slope };
            let hi = if b == cycles { right } else { left + b / slope };
            let x = [lo as f32, hi as f32];
            if x[1] <= x[0] { continue; }
            let uv = [(a + p - k) as f32, (b + p - k) as f32].map(|v| v.clamp(0., 1.));
            segments.push((x, uv));
        }
        segments
    }
}

/// Integer significand and binary exponent for a finite non-negative f64.
/// This also handles subnormals and zero without forming an infinite value.
fn float_parts(value: f64) -> (u64, i32) {
    let bits = value.to_bits();
    let significand = bits & ((1_u64 << 52) - 1);
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    if exponent == 0 {
        (significand, -1074)
    } else {
        (significand | (1_u64 << 52), exponent - 1023 - 52)
    }
}

/// Fractional part of the product of two finite non-negative binary floats.
/// Two 53-bit significands fit exactly in a bounded 106-bit product. Integer
/// wraps are discarded before conversion to f64, preserving the fractional
/// phase at extreme rates without multiplication overflow or per-wrap work.
fn product_fraction(a: f64, b: f64) -> f64 {
    let (ma, ea) = float_parts(a);
    let (mb, eb) = float_parts(b);
    let exponent = ea + eb;
    if exponent >= 0 || ma == 0 || mb == 0 {
        return 0.;
    }
    let fraction_bits = (-exponent) as u32;
    let product = u128::from(ma) * u128::from(mb);
    let remainder = if fraction_bits < 128 {
        product & ((1_u128 << fraction_bits) - 1)
    } else {
        product
    };
    // Extremely tiny products may round to zero, well below the f32 UV
    // resolution. They never cause an overflow or unbounded allocation.
    remainder as f64 * 2_f64.powi(exponent)
}

/// Still images and looping GIFs use the same native media picture path.
/// 3D models, sound, portrait deformation and group containers are excluded.
pub(crate) fn usable(l: &Layer) -> bool {
    l.kind == LayerKind::Media && l.model.is_none() && l.portrait.is_none()
        && l.source.as_deref().is_some_and(|s| s.starts_with("data:image/"))
}

pub(crate) fn configure(s: &mut EditorState, id: &str, settings: Option<Settings>,
                        validate_only: bool) -> Result<bool, String> {
    if let Some(v) = settings { v.validate()?; }
    let l = state::find_layer(&s.layers, id).ok_or("Unknown media layer ID")?;
    if settings.is_some() && !usable(l) {
        return Err("World Scroll requires an embedded 2D image or GIF, not a portrait rig, audio, video or 3D model".into());
    }
    let changed = l.media_display.world_scroll != settings;
    if changed && !validate_only {
        s.record_history();
        state::find_layer_mut(&mut s.layers, id).ok_or("Layer disappeared")?
            .media_display.world_scroll = settings;
        s.dirty = true;
        s.preview_frames.invalidate();
    }
    Ok(changed)
}

/// Map a fraction of the actual image box to its repeated source fraction.
/// The original crop and flip are applied afterward by the caller.
pub(crate) fn source_u(cfg: Settings, u: f32, seconds: f32, columns: u32) -> f32 {
    if cfg.validate().is_err() || !u.is_finite() || (!cfg.camera_extend && !(0. ..=1.).contains(&u)) { return u; }
    (f64::from(u) * f64::from(cfg.tiles) + f64::from(cfg.sampled_phase(seconds, columns))).rem_euclid(1.) as f32
}

pub(crate) fn source_columns(uv: Rect, source_width: u32) -> u32 {
    (uv.width().abs() * source_width as f32).round().max(1.) as u32
}

/// Build the real editable media geometry for viewport and native export.
/// It takes the existing fit/crop rectangle, supports flipped UVs and
/// rotates every strip about the original layer center.
pub(crate) fn mesh(cfg: Settings, texture: egui::TextureId, center: Pos2,
                   size: Vec2, rotation: f32, uv: Rect, opacity: f32,
                   seconds: f32, source_width: u32, camera_range: Option<[f32; 2]>) -> egui::Mesh {
    let cols = source_columns(uv, source_width);
    let mut out = egui::Mesh::with_texture(texture);
    let tint = Color32::from_white_alpha((opacity.clamp(0., 1.) * 255.).round() as u8);
    let (sin, cos) = rotation.to_radians().sin_cos();
    let segments = if let Some(range) = camera_range.filter(|_| cfg.camera_extend) {
        cfg.camera_segments(seconds, cols, range)
    } else { cfg.segments(seconds, cols) };
    for ([x0, x1], [u0, u1]) in segments {
        let base = out.vertices.len() as u32;
        for (x, y, u, v) in [(x0, 0., u0, 0.), (x1, 0., u1, 0.),
                              (x1, 1., u1, 1.), (x0, 1., u0, 1.)] {
            let p = Vec2::new((x - 0.5) * size.x, (y - 0.5) * size.y);
            out.vertices.push(egui::epaint::Vertex {
                pos: center + Vec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos),
                uv: Pos2::new(uv.min.x + u * uv.width(), uv.min.y + v * uv.height()),
                color: tint,
            });
        }
        out.add_triangle(base, base + 1, base + 2);
        out.add_triangle(base, base + 2, base + 3);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use exomotion_shared::project::{Project, FrameRate};

    #[test]
    fn world_scroll_tiles_cover_box_exactly_and_wrap() {
        for tiles in [1, 2, 16] {
            for rate in [-f64::MAX, -12_345.5, -2., 0., 0.5, 8., 256.75, f64::MAX] {
                let cfg = Settings { rate, tiles, phase: 0.37, pixel_snap: false, camera_extend: true };
                for t in [0., 0.02, 1., 315., 12000.] {
                    let s = cfg.segments(t, 128);
                    assert!(!s.is_empty() && s.len() <= (tiles as usize + 1));
                    assert_eq!(s[0].0[0], 0.);
                    assert_eq!(s.last().unwrap().0[1], 1.);
                    for pair in s.windows(2) { assert_eq!(pair[0].0[1], pair[1].0[0]); }
                    assert!(s.iter().all(|(dst, uv)| dst[0] < dst[1] && uv[0] >= 0. && uv[1] <= 1.));
                }
            }
        }
        let cfg = Settings { rate: 0.5, phase: 0., tiles: 1, pixel_snap: false, camera_extend: true };
        assert_eq!(cfg.phase_at(2.), cfg.phase_at(0.));
        assert!((source_u(cfg, 0.8, 1., 100) - 0.3).abs() < 1e-6);
        let reverse = Settings { rate: -0.5, ..cfg };
        assert!((reverse.phase_at(0.5) - 0.75).abs() < 1e-6);
        let snap = Settings { rate: 0.5, pixel_snap: true, ..cfg };
        assert_eq!(snap.sampled_phase(0.21, 10), 0.1);
    }

    #[test]
    fn world_scroll_unbounded_rate_is_deterministic_and_overflow_safe() {
        // Exact fractional product even though travel spans trillions of
        // repeats. No iterating over those wraps.
        let cfg = Settings { rate: 1_000_000_000_001.5, phase: 0.25, tiles: 16, pixel_snap: false, camera_extend: true };
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.phase_at(0.125), 0.4375);
        assert_eq!(cfg.phase_at(1.125), 0.9375);
        assert_eq!(cfg.phase_at(0.125), 0.4375);
        let reversed = Settings { rate: -cfg.rate, ..cfg };
        assert_eq!(reversed.phase_at(0.125), 0.0625);
        assert_eq!(reversed.phase_at(1.125), 0.5625);
        let wrapped = Settings { rate: 128.5, ..cfg };
        assert_eq!(wrapped.phase_at(2.), wrapped.phase_at(0.));
        for rate in [f64::MAX, -f64::MAX] {
            let huge = Settings { rate, ..cfg };
            assert!(huge.validate().is_ok());
            // A naive rate*t overflows; the exact binary inputs have no
            // fractional product here, so the authored phase is retained.
            assert_eq!(huge.phase_at(2.), 0.25);
            assert_eq!(huge.phase_at(f32::MAX), 0.25);
            assert!(huge.segments(10., 768).len() <= usize::from(MAX_TILES) + 1);
        }
        assert!(Settings { rate: f64::INFINITY, ..cfg }.validate().is_err());
        assert!(Settings { rate: f64::NEG_INFINITY, ..cfg }.validate().is_err());
    }

    #[test]
    fn camera_world_scroll_visible_window_keeps_phase_and_bounds() {
        let cfg = Settings { rate: 0.5, phase: 0.2, tiles: 5,
            pixel_snap: false, camera_extend: true };
        for range in [[-0.6, 0.4], [0.7, 1.7], [8000., 8001.]] {
            let parts = cfg.camera_segments(0.6, 64, range);
            assert!(!parts.is_empty() && parts.len() <= 7);
            assert_eq!(parts[0].0[0], range[0]);
            assert_eq!(parts.last().unwrap().0[1], range[1]);
            for pair in parts.windows(2) { assert_eq!(pair[0].0[1], pair[1].0[0]); }
            for (dst, uv) in parts {
                let mid = (dst[0] + dst[1]) * 0.5;
                let expected = source_u(cfg, mid, 0.6, 64);
                let sampled = (uv[0] + uv[1]) * 0.5;
                assert!((expected - sampled).abs() < 0.015, "{mid}: {expected} != {sampled}");
            }
        }
        let wide = cfg.camera_segments(0.6, 64, [-200_000., 200_000.]);
        assert!(wide.len() <= MAX_CAMERA_QUADS);
        assert_eq!(wide.first().unwrap().0[0], -200_000.);
        assert_eq!(wide.last().unwrap().0[1], 200_000.);
        for pair in wide.windows(2) { assert_eq!(pair[0].0[1], pair[1].0[0]); }
        let legacy: Settings = serde_json::from_str(r#"{"rate":0.5,"phase":0,"tiles":5,"pixel_snap":true}"#).unwrap();
        assert!(legacy.camera_extend, "Existing loop-ready scenes gain camera coverage");
    }

    #[test]
    fn camera_world_scroll_native_playback_and_export_cover_pan() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use image::{Rgba, RgbaImage};
        let mut p = Project::new("camera-loop", "Camera Loop", 192, 108,
            FrameRate { numerator: 30, denominator: 1 });
        p.duration_frames = 150;
        let mut s = EditorState::new(p, None);
        let mut l = Layer::new("Scenery".into(), LayerKind::Media, "Rectangle", Color32::WHITE, 0., 5.);
        let picture = RgbaImage::from_fn(96, 54, |x, _| {
            if x < 48 { Rgba([240, 10, 20, 255]) } else { Rgba([10, 20, 240, 255]) }
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        l.position = [0.5, 0.5];
        l.scale = [1., 1.];
        l.media_display.fit = state::FillMediaFit::Stretch;
        l.source = Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes.into_inner())).into());
        let id = l.id.clone();
        s.layers.push(l);
        s.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        let camera = s.layers.iter_mut().find(|l|l.kind == LayerKind::Camera).unwrap();
        camera.position = [1.1, 0.5];
        let camera_id = camera.id.clone();
        let cfg = Settings { rate: 0.5, phase: 0., tiles: 2, pixel_snap: true, camera_extend: true };
        configure(&mut s, &id, Some(cfg), false).unwrap();
        s.sync_project().unwrap();
        let preview = |p: &Project| {
            let png = crate::export::preview_png(p.clone(), (192, 108)).unwrap();
            image::load_from_memory(&png).unwrap().into_rgba8()
        };
        let exact = preview(&s.project);
        let covered = |im: &RgbaImage| (0..192).all(|x| {
            let pixel = im[(x, 54)];
            pixel[1] < 50 && pixel[0].saturating_add(pixel[2]) > 180
        });
        assert!(covered(&exact), "camera pan must have no exposed horizontal gap");
        let mut live = EditorState::new(s.project.clone(), None);
        live.camera_view = true;
        let mut renderer = crate::export::Renderer::for_playback(live, [192, 108],
            crate::playback::Budget { pixels: 192. * 108., taps: 32 },
            crate::spatial::Preview3d::default()).unwrap();
        let mut viewport = RgbaImage::new(192, 108);
        renderer.playback_frame(0., &mut viewport).unwrap();
        assert_eq!(viewport, exact, "live camera view and export must tile identically");
        let saved = crate::archive::read(&crate::archive::zip(&s.project).unwrap()).unwrap();
        assert_eq!(preview(&saved), exact);

        // Ready-world group insertion uses a normal canvas-coordinate group.
        // Camera coverage must recurse through its editable image children.
        let mut grouped = EditorState::new(s.project.clone(), None);
        let index = grouped.layers.iter().position(|l| l.id == id).unwrap();
        let child = grouped.layers.remove(index);
        let mut group = Layer::new("World".into(), LayerKind::Group, "Rectangle", Color32::TRANSPARENT, 0., 5.);
        group.position = [0.5, 0.5];
        group.scale = [1., 1.];
        group.children.push(child);
        grouped.layers.insert(index, group);
        grouped.sync_project().unwrap();
        assert_eq!(preview(&grouped.project), exact, "normal grouped world coverage must match its editable child");

        // Opt-out keeps the original layer box; camera and non-world media
        // must not be silently resized or extended.
        configure(&mut s, &id, Some(Settings { camera_extend: false, ..cfg }), false).unwrap();
        s.sync_project().unwrap();
        assert!(!covered(&preview(&s.project)), "finite box should expose its off-screen edge");
        configure(&mut s, &id, None, false).unwrap();
        s.sync_project().unwrap();
        assert!(!covered(&preview(&s.project)), "ordinary media remains finite");
        configure(&mut s, &id, Some(cfg), false).unwrap();
        state::find_layer_mut(&mut s.layers, &camera_id).unwrap().position[1] = 1.1;
        s.sync_project().unwrap();
        let vertical = preview(&s.project);
        assert_ne!(vertical[(96, 100)], exact[(96, 100)], "horizontal extension must not invent vertical scenery");
    }

    #[test]
    fn world_scroll_preserves_source_and_native_roundtrip() {
        let mut s = EditorState::new(Project::new("world", "World", 320, 180,
            FrameRate { numerator: 30, denominator: 1 }), None);
        let mut l = Layer::new("Background".into(), LayerKind::Media, "Rectangle", Color32::WHITE, 0., 5.);
        let source = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAFElEQVR4nGNkaPj/n4GBgYGJAQoAJRkCgp9o0gYAAAAASUVORK5CYII=";
        l.source = Some(source.into());
        let id = l.id.clone();
        s.layers.push(l);
        let cfg = Settings { rate: -123_456.789_123, phase: 0.2, tiles: 4, pixel_snap: false, camera_extend: true };
        assert!(configure(&mut s, &id, Some(cfg), true).unwrap());
        assert_eq!(s.layers[0].media_display.world_scroll, None);
        assert!(configure(&mut s, &id, Some(cfg), false).unwrap());
        assert_eq!(s.layers[0].source.as_deref(), Some(source));
        assert!(!configure(&mut s, &id, Some(cfg), false).unwrap());
        assert!(configure(&mut s, &id, Some(Settings { rate: f64::NAN, ..cfg }), false).is_err());
        s.sync_project().unwrap();
        let saved = crate::archive::read(&crate::archive::zip(&s.project).unwrap()).unwrap();
        let layer: Layer = serde_json::from_value(saved.metadata[state::LAYERS_METADATA_KEY][0].clone()).unwrap();
        assert_eq!(layer.media_display.world_scroll, Some(cfg));
        assert_eq!(layer.source.as_deref(), Some(source));
        assert!(configure(&mut s, &id, None, false).unwrap());
        assert_eq!(s.layers[0].media_display.world_scroll, None);
    }

    #[test]
    fn world_scroll_mesh_keeps_edges_rotation_and_alpha() {
        let cfg = Settings { rate: 1., tiles: 4, phase: 0., pixel_snap: false, camera_extend: true };
        let m = mesh(cfg, egui::TextureId::default(), Pos2::new(10., 20.), Vec2::new(100., 40.),
            0., Rect::from_min_max(Pos2::new(1., 0.), Pos2::new(0., 1.)), 0.5, 0.25, 64, None);
        assert_eq!(m.vertices.len(), 20);
        assert_eq!(m.indices.len(), 30);
        assert_eq!(m.vertices.first().unwrap().pos, Pos2::new(-40., 0.));
        assert!(m.vertices.iter().all(|v| v.color.a() == 128 && (0. ..=1.).contains(&v.uv.x)));
        for a in m.vertices.chunks_exact(4).collect::<Vec<_>>().windows(2) {
            assert_eq!(a[0][1].pos, a[1][0].pos);
            assert_eq!(a[0][2].pos, a[1][3].pos);
        }
    }

    #[test]
    fn world_scroll_native_preview_is_periodic_and_reopens() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use image::{Rgba, RgbaImage};
        let mut p = Project::new("loop-render", "Loop Render", 64, 64,
            FrameRate { numerator: 30, denominator: 1 });
        p.duration_frames = 150;
        let mut s = EditorState::new(p, None);
        let mut l = Layer::new("Strip".into(), LayerKind::Media, "Rectangle", Color32::WHITE, 0., 5.);
        // The real pack has 2160×1080 background strips. A headless egui
        // context used to assert at >2048 before any frame was painted.
        let picture = RgbaImage::from_fn(2160, 1080, |x, _| {
            if x < 1080 { Rgba([240, 10, 20, 255]) } else { Rgba([10, 20, 240, 255]) }
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        l.scale = [1., 1.];
        l.media_display.fit = state::FillMediaFit::Stretch;
        l.source = Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes.into_inner())).into());
        let id = l.id.clone();
        s.layers.push(l);
        // The previous 8-tiles/s cap would refuse this actual render.
        configure(&mut s, &id, Some(Settings { rate: 100.5, phase: 0., tiles: 1, pixel_snap: true, camera_extend: true }), false).unwrap();
        let original = s.layers[0].source.clone();
        // Simulate a device whose actual maximum texture side is 2048.
        let gpu = egui::Context::default();
        gpu.input_mut(|i| i.max_texture_side = 2048);
        crate::app::load_project_images(&gpu, &mut s, 8192);
        let (texture, dimensions) = &s.image_previews[&id];
        assert_eq!(*dimensions, [2160, 1080]);
        assert_eq!(texture.resolution(), [2048, 1024]);
        assert_eq!(s.layers[0].source, original);
        s.sync_project().unwrap();
        let preview = |p: &Project, frame: u64| {
            let mut p = p.clone();
            p.metadata.insert(state::PLAYHEAD_METADATA_KEY.into(), frame.into());
            let png = crate::export::preview_png(p, (64, 64)).unwrap();
            image::load_from_memory(&png).unwrap().into_rgba8()
        };
        let a = preview(&s.project, 0);
        let b = preview(&s.project, 30);
        let c = preview(&s.project, 60);
        assert_eq!(a, c, "Complete loop must return to the original phase");
        assert!(a[(12, 32)][0] > 200 && a[(52, 32)][2] > 200);
        assert!(b[(12, 32)][2] > 200 && b[(52, 32)][0] > 200);
        // A native archive must preserve both settings and exact output.
        let p = crate::archive::read(&crate::archive::zip(&s.project).unwrap()).unwrap();
        assert_eq!(b, preview(&p, 30));
    }
}
