//! Software output of the editor's composition meshes, without selection UI.
use crate::{app, inspector, rig, state::EditorState, theme, viewport};
use eframe::egui::{self, epaint::ImageData, ColorImage, Pos2, Rect, TextureId, Vec2};
pub(crate) use exomotion_raster::raster;
use exomotion_shared::project::Project;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Project,
    Png,
    Mp4,
    #[cfg(not(target_os = "android"))]
    Mp4FullChroma,
    Gif,
    Sequence,
}
// Choose once at export setup. A later explicit compatibility choice must
// survive any further taps on the video header and must use its own cache key.
#[cfg(not(target_os = "android"))]
fn visual_effect(id: &str) -> bool {
    if id.starts_with(crate::custom_effects::PREFIX) {
        return true;
    }
    let key = exomotion_shared::effects::resolve_key(id);
    key != "textblips" && exomotion_shared::effect_runtime::stage(key).is_some()
}

#[cfg(not(target_os = "android"))]
pub(crate) fn full_color_layers(layers: &[crate::state::Layer]) -> bool {
    layers.iter().any(|layer| {
        layer.visible
            && (layer
                .effects
                .iter()
                .any(|e| e.enabled && visual_effect(&e.effect_type))
                || full_color_layers(&layer.children))
    })
}

// MCP already has the serialized project. Walk just the borrowed layer fields
// instead of decoding a second copy of all images, video and font payloads.
#[cfg(not(target_os = "android"))]
pub(crate) fn full_color_metadata(layers: &serde_json::Value) -> bool {
    layers.as_array().is_some_and(|rows| {
        rows.iter().any(|layer| {
            layer["visible"] == true
                && (layer["effects"].as_array().is_some_and(|effects| {
                    effects.iter().any(|e| {
                        e["enabled"] == true && e["effect_type"].as_str().is_some_and(visual_effect)
                    })
                }) || full_color_metadata(&layer["children"]))
        })
    })
}

#[cfg(all(test, not(target_os = "android")))]
#[test]
fn automatic_color_profile_honors_groups_toggles_and_nonvisual_effects() {
    use crate::state::{Layer, LayerKind};
    let make = |kind| {
        Layer::new(
            "test".into(),
            kind,
            "Rectangle",
            egui::Color32::WHITE,
            0.,
            1.,
        )
    };
    let mut group = make(LayerKind::Group);
    group.children.push(make(LayerKind::Shape));
    let check = |layer: &Layer, expected| {
        let rows = std::slice::from_ref(layer);
        assert_eq!(full_color_layers(rows), expected);
        assert_eq!(
            full_color_metadata(&serde_json::to_value(rows).unwrap()),
            expected
        );
    };
    check(&group, false);
    group.children[0].effects.push(
        serde_json::from_value(serde_json::json!({
            "id":"test","effect_type":"absent.textblips","enabled":true
        }))
        .unwrap(),
    );
    check(&group, false);
    group.children[0].effects[0].effect_type = "absent.noise".into();
    check(&group, true);
    group.visible = false;
    check(&group, false);
    group.visible = true;
    group.children[0].effects[0].enabled = false;
    check(&group, false);
}

impl Format {
    pub(crate) fn video(self) -> bool {
        match self {
            Self::Mp4 => true,
            #[cfg(not(target_os = "android"))]
            Self::Mp4FullChroma => true,
            _ => false,
        }
    }
}
pub(crate) fn preview_png(project: Project, size: (u32, u32)) -> Result<Vec<u8>, String> {
    let mut renderer = Renderer::at_size(project, size)?;
    renderer.state.seek(renderer.state.playhead_sec);
    let mut bytes = std::io::Cursor::new(Vec::new());
    renderer
        .render()?
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

/// One renderer and at most one temporary frame per tile, even for large projects.
pub(crate) fn contact_sheet(
    project: Project,
    frames: &[u64],
    side: u32,
) -> Result<(Vec<u8>, [u32; 2], u32), String> {
    if !(1..=12).contains(&frames.len())
        || !(64..=384).contains(&side)
        || frames.iter().any(|&f| f >= project.duration_frames)
    {
        return Err("Use 1–12 project frames and a tile size of 64–384".into());
    }
    let scale = (side as f64 / project.width.max(project.height) as f64).min(1.);
    let w = (project.width as f64 * scale).round().max(1.) as u32;
    let h = (project.height as f64 * scale).round().max(1.) as u32;
    let cols = (frames.len() as u32).min(3);
    let mut tiles = image::RgbaImage::new(w * cols, h * (frames.len() as u32).div_ceil(cols));
    let mut r = Renderer::at_size(project, (w, h))?;
    for (i, frame) in frames.iter().enumerate() {
        r.state.seek_frame(*frame as i64);
        let tile = r.render()?;
        image::imageops::replace(
            &mut tiles,
            &tile,
            (i as u32 % cols * w).into(),
            (i as u32 / cols * h).into(),
        );
    }
    let mut cursor = std::io::Cursor::new(Vec::new());
    tiles
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((cursor.into_inner(), [w, h], cols))
}

/// Compare the same composition twice using one private renderer. No project
/// writes, no selection changes and no second copy of the source media.
pub(crate) fn compare_layer_fx(
    project: Project,
    size: (u32, u32),
    id: &str,
) -> Result<(Vec<u8>, usize), String> {
    let mut renderer = Renderer::at_size(project, size)?;
    renderer.state.seek(renderer.state.playhead_sec);
    let actual = renderer.render()?;
    let layer = crate::state::find_layer_mut(&mut renderer.state.layers, id)
        .ok_or("Unknown comparison layer")?;
    let changed = if layer.effects.iter().any(|e| e.enabled) {
        layer.effects.clear();
        // A new destination image must be painted even for identical meshes.
        renderer.previous = None;
        let bypass = renderer.render()?;
        actual
            .pixels()
            .zip(bypass.pixels())
            .filter(|(a, b)| a != b)
            .count()
    } else {
        0
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    actual
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((bytes.into_inner(), changed))
}

/// Render both sides through the native compositor with shared decoded media.
/// The editor never receives temporary effects, history entries or playhead changes.
pub(crate) fn try_preset(
    state: EditorState,
    key: &str,
    preset: &inspector::effect_browser::Preset,
    edge: u32,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<[image::RgbaImage; 2], String> {
    let (w, h) = (state.project.width, state.project.height);
    if w == 0 || h == 0 || edge == 0 || edge > 640 {
        return Err("Invalid preview dimensions".into());
    }
    let ratio = (edge as f64 / w.max(h) as f64).min(1.);
    let scale = |n| ((n as f64 * ratio).round() as u32).max(1);
    let mut r = Renderer::with_state(state, (scale(w), scale(h)), edge * 2)?;
    let stopped = || cancel.load(std::sync::atomic::Ordering::Relaxed);
    if stopped() {
        return Err("Preview closed".into());
    }
    if let Some(reason) = crate::motion_effects::project_problem(&r.state, key) {
        return Err(reason.into());
    }
    let time = r.state.playhead_sec;
    r.state.seek(time);
    let before = r.render()?;
    if stopped() {
        return Err("Preview closed".into());
    }
    inspector::effect_browser::apply(&mut r.state, key, preset);
    if r.state.tab != crate::state::InspectorTab::Effects {
        return Err(r
            .state
            .status
            .unwrap_or_else(|| "Cannot apply preset".into()));
    }
    r.state.seek(time);
    Ok([before, r.render()?])
}

pub(crate) struct Renderer {
    // Bind matrices and pivots use original project pixels. Only the output
    // surface, video sampling and painter viewport use the requested size.
    size: (u32, u32),
    ctx: egui::Context,
    state: EditorState,
    textures: exomotion_raster::Textures,
    videos: crate::media::Videos,
    live_images: crate::playback::images::Active,
    previous: Option<([u8; 4], Vec<egui::ClippedPrimitive>)>,
}

// The headless compositor keeps textures in CPU memory, not a GPU atlas.
// Advertise the existing validated 8192-pixel media/render limit before the
// first texture upload, and again on every input frame. Egui otherwise
// assumes a conservative 2048 side before the first RawInput.
const CPU_TEXTURE_SIDE: usize = 8192;

fn raster_context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.input_mut(|input| input.max_texture_side = CPU_TEXTURE_SIDE);
    ctx
}

impl Renderer {
    #[cfg(test)]
    fn new(project: Project) -> Result<Self, String> {
        let size = (project.width, project.height);
        Self::at_size(project, size)
    }
    fn at_size(project: Project, size: (u32, u32)) -> Result<Self, String> {
        if project.width == 0
            || project.height == 0
            || size.0 == 0
            || size.1 == 0
            || u64::from(size.0) * u64::from(size.1) > 67_108_864
        {
            return Err("Invalid export dimensions".into());
        }
        Self::with_state(EditorState::new(project, None), size, 8192)
    }

    fn with_state(mut state: EditorState, size: (u32, u32), limit: u32) -> Result<Self, String> {
        let ctx = raster_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("effect-export"), true));
        theme::install_fonts(&ctx);
        app::load_project_images(&ctx, &mut state, limit);
        inspector::load_fills(&ctx, &mut state, limit);
        let mut all = Vec::new();
        crate::state::collect_layers(&state.layers, &mut all);
        if let Some(layer) = all.into_iter().find(|l| {
            l.kind == crate::state::LayerKind::Media
                && l.source.is_some()
                && !state.image_previews.contains_key(&l.id)
        }) {
            return Err(format!("Missing image for {}", layer.name));
        }
        Ok(Self::initialized(ctx, state, size))
    }
    fn initialized(ctx: egui::Context, state: EditorState, size: (u32, u32)) -> Self {
        Self {
            size,
            ctx,
            state,
            live_images: Default::default(),
            textures: Default::default(),
            videos: Default::default(),
            previous: None,
        }
    }

    fn render(&mut self) -> Result<image::RgbaImage, String> {
        let mut image = image::RgbaImage::new(self.size.0, self.size.1);
        self.previous = None;
        self.render_into(&mut image)?;
        Ok(image)
    }

    pub(crate) fn for_playback(
        state: EditorState,
        [w, h]: [u32; 2],
        budget: crate::playback::Budget,
        preview_3d: crate::spatial::Preview3d,
    ) -> Result<Self, String> {
        let ctx = raster_context();
        preview_3d.install(&ctx);
        theme::install_fonts(&ctx);
        crate::fonts::install(&ctx, &state.project)?;
        let r = Self::initialized(ctx, state, (w, h));
        r.ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("preview-resolution"), [w, h]);
            d.insert_temp(egui::Id::unique("interactive-filters"), budget);
        });
        Ok(r)
    }

    pub(crate) fn playback_frame(
        &mut self,
        time: f32,
        image: &mut image::RgbaImage,
    ) -> Result<ColorImage, String> {
        self.state.seek(time);
        self.live_images
            .update(&self.ctx, &mut self.state, self.size.0.max(self.size.1))?;
        self.compose_into(image, true)?;
        Ok(ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        ))
    }

    fn render_into(&mut self, image: &mut image::RgbaImage) -> Result<(), String> {
        self.compose_into(image, false)
    }

    fn compose_into(&mut self, image: &mut image::RgbaImage, live: bool) -> Result<(), String> {
        self.videos
            .render(&self.ctx, &mut self.state, self.size.0.max(self.size.1))?;
        let state = &self.state;
        let (w, h) = self.size;
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32));
        crate::custom_effects::take_error();
        let mut out = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(stage),
                max_texture_side: Some(CPU_TEXTURE_SIDE),
                ..Default::default()
            },
            |ui| {
                let rig = if live {
                    rig::Frame::preview(state)
                } else {
                    rig::Frame::new(state)
                };
                viewport::draw_layer_tree(
                    &ui.painter_at(stage),
                    stage,
                    &state.layers,
                    state.playhead_sec,
                    false,
                    &state.image_previews,
                    &rig,
                );
            },
        );
        if let Some(err) = crate::custom_effects::take_error() {
            return Err(format!("Custom effect: {err}"));
        }
        for (id, updates) in &out.textures_delta.set {
            for delta in updates {
                let ImageData::Color(src) = &delta.image;
                if let Some([x, y]) = delta.pos {
                    let dst = Arc::make_mut(self.textures.get_mut(id).ok_or("Missing texture")?);
                    for row in 0..src.height() {
                        let a = (row + y) * dst.width() + x;
                        dst.pixels_mut()[a..a + src.width()].copy_from_slice(
                            &src.pixels()[row * src.width()..(row + 1) * src.width()],
                        );
                    }
                } else {
                    self.textures.insert(*id, src.clone());
                }
            }
        }
        let meshes = self
            .ctx
            .tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        // The editor paints grid and background below the transparent scene.
        let bg = if live {
            [0; 4]
        } else {
            crate::state::background(&state.project).unwrap_or([0; 4])
        };
        // The frame writers reuse their pixel buffer. A held title or still
        // only needs rasterizing again if the geometry, clip or texture changed.
        use egui::epaint::Primitive;
        let held = out.textures_delta.set.is_empty()
            && out.textures_delta.free.is_empty()
            && self.previous.as_ref().is_some_and(|(color, old)| {
                *color == bg
                    && old.len() == meshes.len()
                    && old.iter().zip(&meshes).all(|(a, b)| {
                        a.clip_rect == b.clip_rect
                            && matches!((&a.primitive,&b.primitive),
                        (Primitive::Mesh(x),Primitive::Mesh(y)) if x == y)
                    })
            });
        if !held {
            exomotion_raster::compose(image, bg, &meshes, &self.textures)?;
            self.previous = if out.textures_delta.free.is_empty()
                && meshes
                    .iter()
                    .map(|m| match &m.primitive {
                        Primitive::Mesh(mesh) => mesh.vertices.len() + mesh.indices.len(),
                        _ => 0,
                    })
                    .sum::<usize>()
                    <= 250_000
            {
                Some((bg, meshes))
            } else {
                None
            };
        }
        for id in &out.textures_delta.free {
            self.textures.remove(id);
        }
        out.drop_without_applying_deltas();
        Ok(())
    }
}

#[cfg(any(target_os = "android", test))]
mod phone;
pub mod native {
    use super::*;
    use std::path::Path;
    #[cfg(test)]
    pub(crate) fn write_frames(
        project: Project,
        format: Format,
        path: &Path,
        progress: impl FnMut(f32) -> Result<(), String>,
    ) -> Result<(), String> {
        let size = (project.width, project.height);
        write_frames_at(project, size, format, path, progress)
    }
    pub(crate) fn write_frames_at(
        project: Project,
        size: (u32, u32),
        format: Format,
        path: &Path,
        mut progress: impl FnMut(f32) -> Result<(), String>,
    ) -> Result<(), String> {
        progress(0.)?;
        let mut renderer = Renderer::at_size(project, size)?;
        // H.264 has no alpha plane. Choose the matte before composition so a
        // partly keyed pixel cannot turn opaque when the encoder drops alpha.
        if format.video() {
            let [r, g, b, a] = crate::state::background(&renderer.state.project).unwrap_or([0; 4]);
            let matte = [r, g, b].map(|v| (u16::from(v) * u16::from(a) + 127) / 255);
            renderer.state.project.metadata.insert(
                crate::state::BACKGROUND_METADATA_KEY.into(),
                serde_json::json!([matte[0], matte[1], matte[2], 255]),
            );
        }
        if format == Format::Png {
            return renderer
                .render()?
                .save_with_format(path, image::ImageFormat::Png)
                .map_err(|e| e.to_string());
        }
        if format == Format::Sequence {
            std::fs::create_dir(path)
                .map_err(|e| format!("Cannot create a new sequence directory: {e}"))?;
            let p = &renderer.state.project;
            let count = p.duration_frames.max(1);
            let mut image = image::RgbaImage::new(size.0, size.1);
            for frame in 0..count {
                renderer.state.seek(frame as f32 / renderer.state.fps());
                renderer.render_into(&mut image)?;
                image
                    .save(path.join(format!("{frame:06}.png")))
                    .map_err(|e| e.to_string())?;
                progress((frame + 1) as f32 / count as f32)?;
            }
            return Ok(());
        }
        #[cfg(target_os = "android")]
        match format {
            Format::Mp4 => super::phone::mp4(&mut renderer, path, progress),
            Format::Gif => super::phone::gif(&mut renderer, path, progress),
            _ => Err("Unknown video format".into()),
        }
        #[cfg(not(target_os = "android"))]
        desktop(renderer, format, path, progress)
    }

    #[cfg(not(target_os = "android"))]
    fn desktop(
        mut renderer: Renderer,
        format: Format,
        path: &Path,
        mut progress: impl FnMut(f32) -> Result<(), String>,
    ) -> Result<(), String> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let p = &renderer.state.project;
        let count = p.duration_frames.max(1);
        let rate = p.frame_rate;
        let size = format!("{}x{}", renderer.size.0, renderer.size.1);
        let _audio_input;
        let mut cmd = {
            let mut command = Command::new("ffmpeg");
            command.args([
                "-nostdin",
                "-v",
                "error",
                "-n",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                &size,
                "-framerate",
                &format!("{}/{}", rate.numerator, rate.denominator),
                "-i",
                "pipe:0",
            ]);
            if format.video() {
                _audio_input = crate::audio::render::input(&mut command, &renderer.state)?;
                command.args([
                    "-threads",
                    "2",
                    "-filter_threads",
                    "1",
                    "-crf",
                    // Full-chroma review renders need extra headroom for
                    // uncorrelated high-frequency color such as animated grain.
                    if format == Format::Mp4FullChroma {
                        "10"
                    } else {
                        "15"
                    },
                    "-preset",
                    "veryfast",
                    "-vf",
                    "pad=ceil(iw/2)*2:ceil(ih/2)*2:color=black",
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    if format == Format::Mp4FullChroma {
                        "yuv444p"
                    } else {
                        "yuv420p"
                    },
                    "-movflags",
                    "+faststart",
                    "-f",
                    "mp4",
                ]);
            } else {
                command.args([
                    "-an",
                    "-threads",
                    "1",
                    "-filter_threads",
                    "1",
                    "-loop",
                    "0",
                    "-f",
                    "gif",
                ]);
            }
            command
                .arg(path)
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| format!("FFmpeg is required for video and GIF export. {e}"))?
        };
        let result = (|| {
            let mut image = image::RgbaImage::new(renderer.size.0, renderer.size.1);
            for frame in 0..count {
                renderer.state.seek(frame as f32 / renderer.state.fps());
                renderer.render_into(&mut image)?;

                cmd.stdin
                    .as_mut()
                    .ok_or("No FFmpeg stream")?
                    .write_all(image.as_raw())
                    .map_err(|e| format!("FFmpeg stopped. Choose a new filename. {e}"))?;
                progress((frame + 1) as f32 / count as f32)?;
            }
            Ok::<(), String>(())
        })();
        {
            drop(cmd.stdin.take());
            if result.is_err() {
                let _ = cmd.kill();
                let _ = cmd.wait();
                return result;
            }
            if !cmd.wait().map_err(|e| e.to_string())?.success() {
                return Err(
                    "FFmpeg failed. Check the encoder and choose an unused filename.".into(),
                );
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspector::add_catalog_effect, state::LayerKind};
    use egui::Color32;
    use exomotion_shared::project::{FrameRate, Interpolation, Keyframe};
    fn scene() -> EditorState {
        let mut p = Project::new(
            "render",
            "Test",
            96,
            96,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        p.duration_frames = 48;
        let mut state = EditorState::new(p, None);
        state.add_layer(
            LayerKind::Shape,
            "Box",
            "Rectangle",
            Color32::from_rgb(224, 68, 36),
        );
        state.layers[0].scale = [0.5, 0.5];
        state
    }
    #[test]
    fn native_caption_outline_and_highlight_render_and_persist() {
        use crate::text_tool::{CaptionStyle, WordCue};
        let mut s = scene();
        s.layers.clear();
        s.project.width = 420;
        s.project.height = 240;
        s.add_layer(LayerKind::Text, "Caption", "Text", Color32::WHITE);
        let l = &mut s.layers[0];
        l.text = "ONE TWO".into();
        l.text_style.face = crate::text_tool::Face::Bold;
        l.position = [0.5, 0.7];
        l.scale = [0.92, 0.32];
        l.caption_style = Some(CaptionStyle {
            words: vec![
                WordCue {
                    word_index: 0,
                    start_sec: 0.,
                    end_sec: 1.,
                },
                WordCue {
                    word_index: 1,
                    start_sec: 1.,
                    end_sec: 2.,
                },
            ],
            outline_width: 4.,
            ..Default::default()
        });
        l.caption_style.as_ref().unwrap().validate(&l.text).unwrap();
        s.sync_project().unwrap();
        let project =
            serde_json::from_slice::<Project>(&serde_json::to_vec(&s.project).unwrap()).unwrap();
        let mut renderer = Renderer::new(project.clone()).unwrap();
        assert_eq!(renderer.state.layers.len(), 1);
        assert_eq!(
            renderer.state.layers[0].caption_style,
            s.layers[0].caption_style
        );
        renderer.state.seek_frame(0);
        let a = renderer.render().unwrap();
        renderer.state.seek_frame(24);
        let b = renderer.render().unwrap();
        let yellow_x = |img: &image::RgbaImage| {
            let ys: Vec<_> = img
                .enumerate_pixels()
                .filter(|(_, _, p)| p[0] > 180 && p[1] > 160 && p[2] < 80 && p[3] > 200)
                .map(|(x, _, _)| x as f32)
                .collect();
            assert!(ys.len() > 30, "expected active-word pixels");
            ys.iter().sum::<f32>() / ys.len() as f32
        };
        assert!(
            yellow_x(&a) + 30. < yellow_x(&b),
            "active word should move to TWO at exact frame 24"
        );
        renderer.state.layers[0]
            .caption_style
            .as_mut()
            .unwrap()
            .outline_width = 0.;
        renderer.state.seek_frame(0);
        let plain = renderer.render().unwrap();
        assert!(
            a.enumerate_pixels()
                .any(|(x, y, p)| p.0 != plain.get_pixel(x, y).0
                    && p[0] < 30
                    && p[1] < 30
                    && p[2] < 30),
            "outline adds real dark contour pixels"
        );
        assert_eq!(
            a.get_pixel(0, 239),
            plain.get_pixel(0, 239),
            "no footer background added"
        );
        assert!(
            renderer.state.layers[0].effects.is_empty(),
            "outline is a native style, not a persisted effect"
        );
        let mut legacy = serde_json::to_value(&s.layers[0]).unwrap();
        legacy.as_object_mut().unwrap().remove("caption_style");
        assert!(serde_json::from_value::<crate::state::Layer>(legacy)
            .unwrap()
            .caption_style
            .is_none());
    }
    #[test]
    fn timing_export_and_seek_share_half_open_stacked_frames() {
        let mut s = scene();
        s.layers[0].color = [195, 175, 231, 255];
        let green = Color32::from_rgb(63, 181, 138);
        s.add_layer(LayerKind::Shape, "Top", "Rectangle", green);
        let id = s.layers[0].id.clone();
        s.seek_frame(3);
        s.trim_selected_to_playhead(true);
        s.seek_frame(8);
        s.trim_selected_to_playhead(false);
        s.sync_project().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let seq = dir.path().join("frames");
        native::write_frames(s.project.clone(), Format::Sequence, &seq, |_| Ok(())).unwrap();
        let mut r = Renderer::new(s.project).unwrap();
        let center = |img: &image::RgbaImage| img.get_pixel(48, 48).0;
        let mut player = crate::audio::Playback::default();
        r.state.seek_frame(0);
        r.state.playing = true;
        for f in 1..=9 {
            let next = player.advance(&r.state, 1. / 24.);
            r.state.seek(next);
            let png = image::open(seq.join(format!("{f:06}.png")))
                .unwrap()
                .to_rgba8();
            assert_eq!(r.render().unwrap(), png, "playback frame {f}");
        }
        for f in [0, 2, 3, 7, 8, 9, 7, 3, 2] {
            let expected = if (3..8).contains(&f) {
                green.to_array()
            } else {
                [195, 175, 231, 255]
            };
            let png = image::open(seq.join(format!("{f:06}.png")))
                .unwrap()
                .to_rgba8();
            assert_eq!(center(&png), expected, "export frame {f}");
            r.state.seek_frame(f);
            assert_eq!(center(&r.render().unwrap()), expected, "seek frame {f}");
        }
        r.state.seek_frame(6);
        r.state
            .begin_clip_drag(id, crate::state::timing::Edge::End, 0., 60.);
        r.state.adjust_clip(-2, false);
        assert_eq!(center(&r.render().unwrap()), [195, 175, 231, 255]);
        r.state.adjust_clip(0, false);
        assert_eq!(center(&r.render().unwrap()), green.to_array());
        r.state.finish_clip_drag(false);
        r.state.layers[0].visible = false;
        assert_eq!(center(&r.render().unwrap()), [195, 175, 231, 255]);
    }

    #[test]
    fn fx_catalog_render_smoke() {
        let mut s = scene();
        s.sync_project().unwrap();
        let mut renderer = Renderer::new(s.project).unwrap();
        renderer
            .state
            .select_layer(Some(renderer.state.layers[0].id.clone()));
        let source = renderer.render().unwrap();
        let keys: Vec<_> = renderer
            .state
            .effect_catalog
            .as_ref()
            .unwrap()
            .definitions
            .iter()
            .map(|d| d.key.clone())
            .collect();
        let mut changed = Vec::new();
        for key in &keys {
            renderer.state.layers[0].effects.clear();
            renderer.state.undo_stack.clear();
            if let Some(reason) = crate::motion_effects::project_problem(&renderer.state, key) {
                assert!(!add_catalog_effect(&mut renderer.state, key), "{key}");
                assert_eq!(renderer.state.status.as_deref(), Some(reason));
                assert!(renderer.state.layers[0].effects.is_empty());
                assert!(renderer.state.undo_stack.is_empty());
                assert!(
                    crate::inspector::insert_effect_instance(&mut renderer.state, key),
                    "{key}"
                );
            } else {
                assert!(add_catalog_effect(&mut renderer.state, key), "{key}");
            }
            let output = renderer.render().unwrap();
            assert_eq!(output.dimensions(), source.dimensions(), "{key}");
            if output != source {
                changed.push(key.as_str());
            }
            renderer.state.layers[0].effects[0].enabled = false;
            assert_eq!(renderer.render().unwrap(), source, "disabled {key}");
        }
        assert_eq!(keys.len(), 251);
        assert!(changed.contains(&"brightnesscontrast"));
        eprintln!(
            "{} effects, {} changed the test frame at defaults: {changed:?}",
            keys.len(),
            changed.len()
        );
    }

    #[test]
    fn fx_projection_lighting_and_disabled_state_round_trip_to_png() {
        let mut s = scene();
        s.sync_project().unwrap();
        let source = Renderer::new(s.project.clone()).unwrap().render().unwrap();
        for key in ["pyramid", "flip", "bumpmap", "brightnesscontrast"] {
            s.layers[0].effects.clear();
            assert!(add_catalog_effect(&mut s, key));
            if key == "flip" {
                s.layers[0].effects[0]
                    .parameters
                    .insert("angle".into(), 35.into());
            }
            s.sync_project().unwrap();
            let mut render = Renderer::new(s.project.clone()).unwrap();
            let a = render.render().unwrap();
            assert_ne!(a, source, "{key}");
            assert!(a.pixels().any(|p| p[3] > 128), "{key}");
            assert_eq!(a[(0, 0)][3], 0);
            if key == "pyramid" {
                render.state.layers[0].effects[0]
                    .parameters
                    .insert("orientY".into(), 45.into());
                assert_ne!(a, render.render().unwrap());
            }
            render.state.layers[0].effects[0].enabled = false;
            assert_eq!(source, render.render().unwrap());
        }
    }

    #[test]
    fn animated_color_fill_round_trips_to_png_and_svg_without_changing_source() {
        let mut state = scene();
        assert!(add_catalog_effect(&mut state, "invert"));
        state.layers[0].effects[0].keyframes.insert(
            "amount".into(),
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
        state.sync_project().unwrap();
        let mut renderer = Renderer::new(
            serde_json::from_slice(&serde_json::to_vec(&state.project).unwrap()).unwrap(),
        )
        .unwrap();
        renderer.state.seek(1.);
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [31, 187, 219, 255]
        );
        assert!(viewport::export_svg(&renderer.state)
            .unwrap()
            .contains("#1FBBDB"));
        assert_eq!(renderer.state.layers[0].color, [224, 68, 36, 255]);
        renderer.state.seek(0.);
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [224, 68, 36, 255]
        );
    }

    #[test]
    fn camera_fog_and_focus_preserve_transparency_and_round_trip() {
        let mut s = scene();
        s.add_layer(LayerKind::Camera, "Camera", "Camera", Color32::WHITE);
        s.fog = true;
        s.record_history();
        s.fog_settings = crate::state::FogSettings {
            color: [20, 80, 240],
            near: 835.,
            far: 1035.,
        };
        s.undo();
        assert_eq!(s.fog_settings, crate::state::FogSettings::default());
        s.redo();
        s.sync_project().unwrap();
        let mut renderer = Renderer::new(s.project).unwrap();
        let frame = renderer.render().unwrap();
        assert_eq!(frame.get_pixel(48, 48).0, [122, 74, 138, 255]);
        assert_eq!(frame.get_pixel(2, 4)[3], 0);
        assert_eq!(frame.get_pixel(22, 48)[3], 0);
        renderer.state.focus_distance = 0.;
        let frame = renderer.render().unwrap();
        assert!((1..255).contains(&frame.get_pixel(22, 48)[3]));
        renderer.state.focus_blur = false;
        renderer.state.layers[1].z = 110.;
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [20, 80, 240, 255]
        );
        renderer.state.layers[1].z = -110.;
        assert_eq!(
            renderer.render().unwrap().get_pixel(48, 48).0,
            [224, 68, 36, 255]
        );
    }

    #[test]
    fn vector_fill_holes_survive_project_and_raster_export() {
        let mut s = scene();
        s.layers.clear();
        crate::vector::start(&mut s);
        let v = s.layers[0].vector.as_mut().unwrap();
        v.contours = [0.1, 0.35]
            .map(|x| crate::vector::Contour {
                points: vec![[x, x], [1. - x, x], [1. - x, 1. - x], [x, 1. - x]],
                smooth: false,
            })
            .to_vec();
        s.sync_project().unwrap();
        let mut renderer = Renderer::new(s.project).unwrap();
        let img = renderer.render().unwrap();
        assert_eq!(img.get_pixel(24, 48)[3], 255);
        assert_eq!(img.get_pixel(48, 48)[3], 0);
        assert_eq!(img.get_pixel(2, 48)[3], 0);
        let svg = viewport::export_svg(&renderer.state).unwrap();
        assert!(svg.contains("ZM"));
    }

    #[test]
    fn box_blur_softens_edges_and_fade_changes_frame_alpha() {
        let mut state = scene();
        assert!(add_catalog_effect(&mut state, "boxblur"));
        state.layers[0].effects[0]
            .parameters
            .insert("strength".into(), 0.6.into());
        state.sync_project().unwrap();
        let mut renderer = Renderer::new(state.project.clone()).unwrap();
        let frame = renderer.render().unwrap();
        assert_eq!(frame.get_pixel(48, 48)[3], 255);
        assert!((1..255).contains(&frame.get_pixel(23, 48)[3]));
        assert_eq!(frame.get_pixel(5, 48)[3], 0);
        state.layers[0].effects.clear();
        assert!(add_catalog_effect(&mut state, "fade"));
        state.layers[0].effects[0]
            .parameters
            .insert("fadeIn".into(), 0.5.into());
        state.sync_project().unwrap();
        let mut renderer = Renderer::new(state.project).unwrap();
        assert_eq!(renderer.render().unwrap().get_pixel(48, 48)[3], 0);
        renderer.state.seek(0.25);
        assert!((120..136).contains(&renderer.render().unwrap().get_pixel(48, 48)[3]));
    }

    #[test]
    fn png_frame_preserves_transparency_and_animated_scale() {
        let mut state = scene();
        assert!(add_catalog_effect(&mut state, "scaleassist"));
        let e = &mut state.layers[0].effects[0];
        e.parameters.insert("axis".into(), 0.into());
        e.keyframes.insert(
            "scale".into(),
            [1., 2.]
                .into_iter()
                .enumerate()
                .map(|(i, v)| Keyframe {
                    curve: None,
                    frame: 24 * i as u64,
                    value: v.into(),
                    interpolation: Interpolation::Linear,
                })
                .collect(),
        );
        state.sync_project().unwrap();
        let mut r = Renderer::new(state.project).unwrap();
        let image = r.render().unwrap();
        assert_eq!(image.get_pixel(48, 48).0, [224, 68, 36, 255]);
        assert_eq!(image.get_pixel(15, 48)[3], 0);
        r.state.seek(0.5);
        let image = r.render().unwrap();
        assert_eq!(image.get_pixel(15, 48)[3], 255);
        assert_eq!(image.get_pixel(9, 48)[3], 0);
        assert_eq!(r.state.layers[0].scale, [0.5, 0.5]);
        r.state.seek(1.);
        assert_eq!(r.render().unwrap().get_pixel(9, 48)[3], 255);
        assert_eq!(image.get_pixel(48, 9)[3], 0);
    }
    #[test]
    fn particle_and_displacement_frames_are_reproducible() {
        for key in ["particles", "turbulentdisplace"] {
            let mut state = scene();
            assert!(add_catalog_effect(&mut state, key));
            state.sync_project().unwrap();
            let mut r = Renderer::new(state.project).unwrap();
            let first = r.render().unwrap();
            assert!(first.pixels().any(|px| px[3] != 0));
            r.state.layers[0].effects[0]
                .parameters
                .insert("seed".into(), 19.into());
            let different = r.render().unwrap();
            assert!(first != different, "{key}");
            r.state.layers[0].effects[0]
                .parameters
                .insert("seed".into(), 0.into());
            assert!(first == r.render().unwrap(), "{key}");
        }
    }
}

// Blur premultiplied pixels, including transparent padding. Rasterize just
// the layer's bounds and cap the working bitmap for large zooms and exports.
pub(crate) fn blur_mesh(ctx: &egui::Context, mesh: egui::Mesh, radius: f32) -> egui::Mesh {
    raster_effects(ctx, mesh, radius, None)
}

pub(crate) fn raster_effects(
    ctx: &egui::Context,
    mut mesh: egui::Mesh,
    radius: f32,
    effects: Option<(&crate::state::Layer, f32, Rect, f32, f32)>,
) -> egui::Mesh {
    if mesh.vertices.is_empty() {
        return mesh;
    }
    let atlas = if let Some(white) = crate::pixel_effects::solid_texture(&mesh) {
        white
    } else if let Some((source, ..)) = effects {
        let Some(texture) = crate::pixel_effects::source(ctx, source, mesh.texture_id) else {
            return mesh;
        };
        texture
    } else if mesh.texture_id == TextureId::default() {
        std::sync::Arc::new(ctx.fonts(|fonts| fonts.image()))
    } else {
        return mesh;
    };
    let content = mesh.calc_bounds();
    let extra = effects.map_or(egui::Vec2::ZERO, |(l, f, r, design_width, fps)| {
        crate::pixel_effects::padding(
            l,
            f,
            r.size(),
            fps,
            content.size(),
            r.width() / design_width.max(1.),
        )
    });
    let mut bounds = content.expand(radius + 2.).expand2(extra.ceil());
    if let Some((layer, frame, stage, ..)) = effects {
        if layer.effects.iter().any(|e| {
            e.enabled
                && e.strength > 0.
                && (matches!(
                    crate::motion_effects::key(e),
                    "fillbehind" | "tiles" | "hexagontiling"
                ) || (crate::motion_effects::key(e) == "solidmatte"
                    && crate::motion_effects::value(e, "screenSpace", frame, 0.) >= 0.5))
        }) {
            bounds = bounds.union(stage);
        }
    }
    let full = ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::unique("effect-export"))
            .unwrap_or(false)
    });
    let live = (!full)
        .then(|| crate::playback::Budget::for_context(ctx))
        .flatten();
    // Crop only local operators. Keep the full content rect and sample origin
    // so lighting and the shutter still pivot around the original layer.
    if radius < 0.5 && !crate::pixel_effects::background::capturing(ctx) {
        if let Some((l, frame, stage, design_width, fps)) = effects {
            if let Some(halo) = crate::pixel_effects::visible_padding(
                l,
                frame,
                stage.size(),
                stage.width() / design_width.max(1.),
                fps,
                content.size(),
            ) {
                let visible = stage.expand2(halo).expand(8.);
                let part = bounds.intersect(visible);
                if !part.is_positive() {
                    return egui::Mesh::default();
                }
                // Align the new origin to the uncropped sampling lattice.
                let density = ctx.pixels_per_point();
                bounds = Rect::from_min_max(
                    bounds.min + ((part.min - bounds.min) * density).floor() / density,
                    part.max,
                );
            }
        }
    }
    let live_density = if full {
        None
    } else {
        effects.and_then(|(_, _, stage, _, _)| {
            crate::playback::resolution(ctx).map(|[w, _]| w as f32 / stage.width().max(1.))
        })
    };
    let limit = if full {
        8192.0_f32
    } else if live_density.is_some() {
        4096.
    } else {
        2048.
    }.min(ctx.input(|i| i.max_texture_side.max(1) as f32));
    let budget = if full {
        12_582_912.
    } else {
        live.map_or(3_145_728., |b| b.pixels)
    };
    let scale = (limit / bounds.size().max_elem())
        .min((budget / bounds.area()).sqrt())
        .min(live_density.unwrap_or_else(|| ctx.pixels_per_point()));
    if !bounds.is_finite() || !scale.is_finite() || scale <= 0. {
        return mesh;
    }
    let size = (bounds.size() * scale).ceil().min(Vec2::splat(limit));
    let (w, h) = (size.x as u32, size.y as u32);
    let mut pixels = image::RgbaImage::new(w, h);
    for v in &mut mesh.vertices {
        v.pos = ((v.pos - bounds.min) * scale).to_pos2();
    }
    if !exomotion_raster::copy_image_quad(&mut pixels, &atlas, &mesh) {
        for t in mesh.indices.as_chunks::<3>().0 {
            raster(
                &mut pixels,
                &atlas,
                Rect::from_min_size(Pos2::ZERO, size),
                [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]),
            );
        }
    }
    if let Some((l, frame, stage, design_width, fps)) = effects {
        let grid = crate::pixel_effects::Grid {
            canvas: stage.size() * scale,
            fps,
            origin: (bounds.min - stage.min) * scale,
            unit: stage.width() / design_width.max(1.) * scale,
            content: Rect::from_min_size(
                ((content.min - bounds.min) * scale).to_pos2(),
                content.size() * scale,
            ),
        };
        if !full && radius < 0.5 && !crate::pixel_effects::background::capturing(ctx) {
            if let Some(id) = crate::pixel_effects::gpu::preview(ctx, &pixels, l, frame, grid) {
                let mut m = egui::Mesh::with_texture(id);
                m.add_rect_with_uv(
                    Rect::from_min_size(bounds.min, size / scale),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    egui::Color32::WHITE,
                );
                return m;
            }
        }
        if let Some(budget) = live {
            crate::pixel_effects::process_live(&mut pixels, l, frame, grid, budget.taps);
        } else {
            crate::pixel_effects::process(&mut pixels, l, frame, grid);
        }
    }
    if radius >= 0.5 {
        let radius = (radius * scale).round().max(1.) as u32;
        let mut scratch = image::RgbaImage::new(h, w);
        box_pass(&pixels, &mut scratch, radius);
        box_pass(&scratch, &mut pixels, radius);
    }
    let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixels.as_raw());
    let image = Arc::new(image);
    let texture = ctx.load_texture(
        "layer-filters",
        ImageData::Color(image.clone()),
        egui::TextureOptions::LINEAR,
    );
    crate::frame_cache::retain(ctx, &texture);
    if crate::pixel_effects::background::capturing(ctx) {
        crate::pixel_effects::remember(ctx, texture.id(), image);
    }
    let mut result = egui::Mesh::with_texture(texture.id());
    result.add_rect_with_uv(
        Rect::from_min_size(bounds.min, size / scale),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        egui::Color32::WHITE,
    );
    // The delta uploads before this frame is painted and frees after it. Retaining
    // one handle per layer here used to pin every previous scene until app exit.
    result
}

fn box_pass(src: &image::RgbaImage, dst: &mut image::RgbaImage, r: u32) {
    let width = 2 * r + 1;
    for y in 0..src.height() {
        let mut sum = [0u32; 4];
        for x in 0..src.width() + r {
            if x < src.width() {
                for (s, c) in sum.iter_mut().zip(src[(x, y)].0) {
                    *s += u32::from(c);
                }
            }
            if x >= width {
                for (s, c) in sum.iter_mut().zip(src[(x - width, y)].0) {
                    *s -= u32::from(c);
                }
            }
            if x >= r {
                dst[(y, x - r)] = image::Rgba(sum.map(|v| ((v + r) / width) as u8));
            }
        }
    }
}

#[cfg(test)]
mod bench;
#[cfg(test)]
pub(crate) mod effect_checks;

#[test]
fn transient_effect_uploads_are_available_for_one_frame_only() {
    let ctx = egui::Context::default();
    for _ in 0..16 {
        let mut id = TextureId::default();
        let output = ctx.run_ui(Default::default(), |ui| {
            let mut mesh = egui::Mesh::default();
            mesh.add_colored_rect(
                Rect::from_min_size(Pos2::ZERO, egui::vec2(8., 8.)),
                egui::Color32::RED,
            );
            assert_eq!(
                crate::pixel_effects::solid_texture(&mesh).unwrap().width(),
                1
            );
            let result = blur_mesh(ui.ctx(), mesh, 1.);
            id = result.texture_id;
            assert_ne!(id, TextureId::default());
            assert!(crate::pixel_effects::solid_texture(&result).is_none());
            ui.painter().add(egui::Shape::mesh(result));
        });
        let ImageData::Color(img) = &output.textures_delta.set[&id][0].image;
        assert!(img.pixels().iter().any(|p| p.r() > 220 && p.g() == 0));
        assert!(output.textures_delta.free.contains(&id));
        output.drop_without_applying_deltas();
    }
}

#[cfg(test)]
mod null_edit;
