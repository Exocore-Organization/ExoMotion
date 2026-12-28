//! Per-editor replay of the stage, excluding all UI, guides and selection handles.
//! Keep the finished paint meshes and their textures, never a project snapshot.
//! Nothing is written to disk or consulted by the export renderer.
use crate::state::{EditorState, FillMode, Layer, LayerKind};
use eframe::egui::{
    self, epaint::ClippedShape, Color32, Painter, Rect, Shape, TextureHandle, TextureId,
};
use std::collections::{BTreeMap, HashMap, VecDeque};

mod low;
const FRAME_LIMIT: usize = 720;
#[derive(PartialEq)]
struct View {
    stage: Rect,
    clip: Rect,
    density: f32,
    canvas: Color32,
    camera: bool,
    solo: bool,
    null_controller: Option<String>,
    dimensions: [u32; 2],
    fps: f32,
    atlas: [usize; 2],
    resolution: Option<[u32; 2]>,
    preview_3d: crate::spatial::Preview3d,
    low_video: bool,
}

struct Frame {
    shapes: Vec<ClippedShape>,
    textures: Vec<TextureHandle>,
    bytes: usize,
    detail: f32,
}
impl Frame {
    fn draw(&self, p: &Painter) {
        p.ctx().graphics_mut(|g| {
            let list = g.entry(p.layer_id());
            for s in &self.shapes {
                list.add(s.clip_rect, s.shape.clone());
            }
        });
    }
}

#[derive(Default)]
pub(crate) struct Frames {
    view: Option<View>,
    low: low::Playback,
    frames: BTreeMap<i64, Frame>,
    // Multiple frames can reference one still image. Charge its payload once.
    texture_refs: HashMap<TextureId, usize>,
    recent: VecDeque<i64>,
    bytes: usize,
    limit: usize,
    atlas_fill: f32,
}

impl Frames {
    pub fn invalidate(&mut self) {
        self.frames.clear();
        self.texture_refs.clear();
        self.recent.clear();
        self.bytes = 0;
        self.view = None;
        self.low = Default::default();
    }
    pub fn set_limit(&mut self, bytes: usize) {
        self.limit = bytes;
        self.trim();
    }
    fn remove(&mut self, index: i64) {
        if let Some(old) = self.frames.remove(&index) {
            let mut released = old.bytes;
            for tex in &old.textures {
                let users = self
                    .texture_refs
                    .get_mut(&tex.id())
                    .expect("cached texture");
                *users -= 1;
                if *users == 0 {
                    self.texture_refs.remove(&tex.id());
                } else {
                    released -= tex.byte_size();
                }
            }
            self.bytes -= released;
        }
    }
    fn trim(&mut self) {
        while self.bytes > self.limit || self.frames.len() > FRAME_LIMIT {
            let Some(old) = self.recent.pop_back() else {
                break;
            };
            self.remove(old);
        }
    }
    fn touch(&mut self, index: i64) {
        if self.recent.front() != Some(&index) {
            self.recent.retain(|i| *i != index);
            self.recent.push_front(index);
        }
    }
    fn insert(&mut self, index: i64, frame: Frame) {
        if frame.bytes > self.limit || frame.shapes.is_empty() {
            return;
        }
        if self.frames.contains_key(&index) {
            self.remove(index);
            self.recent.retain(|i| *i != index);
        }
        self.bytes += frame.bytes;
        for tex in &frame.textures {
            let users = self.texture_refs.entry(tex.id()).or_default();
            if *users > 0 {
                self.bytes -= tex.byte_size();
            }
            *users += 1;
        }
        self.frames.insert(index, frame);
        self.recent.push_front(index);
        self.trim();
    }
    /// A decoder normally updates its texture in place. Rotate it only when a
    /// cached frame still uses that exact texture, including during reverse seeks.
    pub fn holds(&self, id: TextureId) -> bool {
        self.texture_refs.contains_key(&id)
    }
    pub fn rail(&self, p: &Painter, ruler: Rect, start: f32, px: f32, end: i64) {
        if self.limit == 0 || end <= 0 || px <= 0. || ruler.width() <= 0. {
            return;
        }
        let p = p.with_clip_rect(ruler);
        let strip = |a: i64, b: i64, color| {
            let left = (start + a as f32 * px).max(ruler.left());
            let right = (start + b as f32 * px).min(ruler.right());
            if right > left {
                p.rect_filled(
                    Rect::from_min_max(
                        egui::pos2(left, ruler.top()),
                        egui::pos2(right, ruler.top() + 2.5),
                    ),
                    0.,
                    color,
                );
            }
        };
        // Blue is the uncached extent. Leave actual holes for skipped frames.
        strip(0, end, Color32::from_rgb(77, 119, 171));
        let green = Color32::from_rgb(54, 214, 114);
        let first = (((ruler.left() - start) / px).floor() as i64).clamp(0, end);
        let last = (((ruler.right() - start) / px).ceil() as i64).clamp(first, end);
        let mut run = first;
        let mut next = first;
        for (&i, _) in self.frames.range(first..last) {
            if i != next {
                if next > run {
                    strip(run, next, green);
                }
                run = i;
            }
            next = i + 1;
        }
        if next > run {
            strip(run, next, green);
        }
    }
}

#[derive(Clone, Default)]
struct Uploads(Vec<TextureHandle>);
fn uploads() -> egui::Id {
    egui::Id::unique("stage-cache-uploads")
}
fn recording() -> egui::Id {
    egui::Id::unique("stage-cache-recording")
}

/// Called before the one-frame effect handle drops. Outside a live viewport
/// capture (including export), the normal end-of-frame release is unchanged.
pub(crate) fn retain(ctx: &egui::Context, texture: &TextureHandle) {
    ctx.data_mut(|d| {
        if d.get_temp::<bool>(recording()) == Some(true) {
            d.get_temp_mut_or_default::<Uploads>(uploads())
                .0
                .push(texture.clone());
        }
    });
}

fn inputs_ready(s: &EditorState, layers: &[Layer], rig: &crate::rig::Frame) -> bool {
    layers.iter().all(|l| {
        if !l.visible || !rig.includes(l) || !(l.start_sec..l.end_sec).contains(&s.playhead_sec) {
            return true;
        }
        if l.kind == LayerKind::Media
            && !crate::audio::is_audio(l)
            && !s.image_previews.contains_key(&l.id)
        {
            return false;
        }
        if l.fill_mode == FillMode::Media
            && l.fill_media_source.is_some()
            && !s
                .image_previews
                .contains_key(&crate::state::fill_preview_key(&l.id))
        {
            return false;
        }
        inputs_ready(s, &l.children, rig)
    })
}

pub(crate) fn render(
    p: &Painter,
    stage: Rect,
    s: &mut EditorState,
    videos: &mut crate::media::Videos,
    rig: &crate::rig::Frame,
) {
    let ctx = p.ctx();
    let index = s.frame(s.playhead_sec);
    let fps = s.fps();
    let changing = s.dirty
        || s.timeline_drag_start.is_some()
        || s.viewport_drag.is_some()
        || s.timeline_reorder_drag.is_some();
    if changing {
        s.preview_frames.invalidate();
    }
    let eligible = !changing
        && s.preview_frames.limit > 0
        && s.playhead_sec < s.duration_sec
        && (s.playhead_sec - index as f32 / fps).abs() < 0.00001;
    if !s.playing || !eligible {
        s.preview_frames.low = Default::default();
    }
    let detail = crate::playback::Budget::for_context(ctx).map_or(0., |b| b.pixels);
    if eligible {
        let (atlas, fill) = ctx.fonts(|f| (f.font_image_resolution(), f.font_atlas_fill_ratio()));
        let view = View {
            stage,
            clip: p.clip_rect(),
            density: ctx.pixels_per_point(),
            canvas: crate::theme::palette().canvas,
            camera: s.camera_view || s.null_preview,
            solo: s.null_preview && s.null_solo,
            null_controller: s.null_preview.then(|| {
                s.preview_controller()
                    .map(|l| l.id.clone())
                    .unwrap_or_default()
            }),
            resolution: crate::playback::resolution(ctx),
            preview_3d: crate::spatial::Preview3d::current(ctx),
            dimensions: [s.project.width, s.project.height],
            fps,
            atlas,
            low_video: videos.low_quality,
        };
        let cache = &mut s.preview_frames;
        if cache.view.as_ref() != Some(&view) || fill < cache.atlas_fill {
            cache.invalidate();
            cache.view = Some(view);
        }
        cache.atlas_fill = fill;
        if let Some(frame) = cache.frames.get(&index) {
            // Pausing upgrades adaptive playback frames to still-preview quality.
            if s.playing || frame.detail >= detail {
                frame.draw(p);
                cache.touch(index);
                return;
            }
        }
    }
    if eligible && s.playing && low::paint(p, stage, s, videos) {
        return;
    }
    let ready = videos.update(ctx, s);
    let capture = eligible && ready && inputs_ready(s, &s.layers, rig);
    let first = if capture {
        ctx.data_mut(|d| d.insert_temp(recording(), true));
        ctx.graphics_mut(|g| g.entry(p.layer_id()).next_idx().0)
    } else {
        0
    };
    crate::viewport::draw_layer_tree(
        p,
        stage,
        &s.layers,
        s.playhead_sec,
        false,
        &s.image_previews,
        rig,
    );
    if !capture {
        return;
    }
    let mut handles = ctx.data_mut(|d| {
        d.remove::<bool>(recording());
        d.remove_temp::<Uploads>(uploads()).unwrap_or_default().0
    });
    // Capture only the scene. Reuse the same tessellation on the first paint
    // and on replay. UI and the transform overlay are drawn fresh every time.
    let shapes = ctx.graphics_mut(|g| {
        let list = g.entry(p.layer_id());
        let mut out = Vec::new();
        for i in first..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), |entry| {
                if !matches!(entry.shape, Shape::Noop) {
                    out.push(ClippedShape::new(
                        entry.clip_rect,
                        std::mem::replace(&mut entry.shape, Shape::Noop),
                    ));
                }
            });
        }
        out
    });
    let mut frame = Frame {
        shapes: Vec::new(),
        textures: Vec::new(),
        bytes: std::mem::size_of::<Frame>(),
        detail,
    };
    let mut valid = true;
    for primitive in ctx.tessellate(shapes, ctx.pixels_per_point()) {
        let shape = match primitive.primitive {
            egui::epaint::Primitive::Mesh(m) => {
                frame.bytes += m.vertices.capacity() * std::mem::size_of::<egui::epaint::Vertex>()
                    + m.indices.capacity() * std::mem::size_of::<u32>();
                let id = m.texture_id;
                if id != TextureId::default() && !frame.textures.iter().any(|t| t.id() == id) {
                    let t = handles
                        .iter()
                        .position(|t| t.id() == id)
                        .map(|i| handles.swap_remove(i))
                        .or_else(|| {
                            s.image_previews
                                .values()
                                .find(|(t, _)| t.id() == id)
                                .map(|(t, _)| t.clone())
                        });
                    if let Some(t) = t {
                        frame.bytes += t.byte_size();
                        frame.textures.push(t);
                    } else {
                        valid = false;
                    }
                }
                Shape::mesh(m)
            }
            egui::epaint::Primitive::Clear(rect) => Shape::Clear(rect),
            egui::epaint::Primitive::Callback(c) => {
                valid = false;
                Shape::Callback(c)
            }
        };
        frame
            .shapes
            .push(ClippedShape::new(primitive.clip_rect, shape));
    }
    frame.bytes += frame.shapes.capacity() * std::mem::size_of::<ClippedShape>()
        + frame.textures.capacity() * std::mem::size_of::<TextureHandle>();
    frame.draw(p);
    if valid && !frame.shapes.is_empty() && frame.bytes <= s.preview_frames.limit {
        s.preview_frames.insert(index, frame);
        if !s.playing {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Pos2, Vec2};
    use exomotion_shared::project::{FrameRate, Project};
    fn fixture() -> EditorState {
        let mut project = Project::new(
            "test",
            "Test",
            128,
            72,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 120;
        let mut s = EditorState::new(project, None);
        s.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::RED);
        s.preview_frames.set_limit(4 << 20);
        s.dirty = false;
        s
    }
    fn paint(ctx: &Context, s: &mut EditorState, index: i64) -> egui::FullOutput {
        s.seek_frame(index);
        ctx.run_ui(Default::default(), |ui| {
            let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(128., 72.));
            render(
                &ui.painter_at(stage),
                stage,
                s,
                &mut Default::default(),
                &crate::rig::Frame::preview(s),
            );
        })
    }
    #[test]
    fn low_playback_outputs_real_quarter_frame_and_drops_it_on_full() {
        use crate::playback::{Meter, Quality};
        let ctx = Context::default();
        let mut s = fixture();
        s.project.width = 1920;
        s.project.height = 1080;
        assert!(crate::inspector::add_catalog_effect(&mut s, "boxblur"));
        s.dirty = false;
        s.playing = true;
        let mut meter = Meter::default();
        let mut videos = crate::media::Videos::default();
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(640., 360.));
        let mut step = |s: &mut EditorState, mode| {
            ctx.run_ui(Default::default(), |ui| {
                meter.begin(&ctx, 1. / 30., s.playing, mode, [1920, 1080], false);
                render(
                    &ui.painter_at(stage),
                    stage,
                    s,
                    &mut videos,
                    &crate::rig::Frame::preview(s),
                );
            })
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
        for frame in [0, 10, 3] {
            s.seek(frame as f32 / 30.);
            loop {
                let output = step(&mut s, Quality::Quarter);
                if let Some(cached) = s.preview_frames.frames.get(&frame) {
                    let t = &cached.textures[0];
                    assert_eq!(t.resolution(), [480, 270]);
                    let egui::ImageData::Color(im) = &output.textures_delta.set[&t.id()][0].image;
                    assert!(im.pixels().iter().any(|p| p.r() > 180 && p.b() < 10));
                    assert!(im.pixels().iter().any(|p| p.a() > 0 && p.a() < 255));
                    output.drop_without_applying_deltas();
                    break;
                }
                output.drop_without_applying_deltas();
                assert!(std::time::Instant::now() < deadline, "{:?}", s.status);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        s.playing = false;
        step(&mut s, Quality::Full).drop_without_applying_deltas();
        assert!(!s.preview_frames.frames.contains_key(&10));
        assert_eq!(
            s.preview_frames.view.as_ref().unwrap().resolution,
            Some([1920, 1080])
        );
    }

    #[test]
    fn switching_nulls_at_one_frame_does_not_replay_other_artwork() {
        let ctx = Context::default();
        let mut s = fixture();
        assert!(s.new_null_parent());
        let first = s.selected_layer.clone();
        s.add_layer(LayerKind::Shape, "Rectangle", "Rectangle", Color32::BLUE);
        assert!(s.new_null_parent());
        let second = s.selected_layer.clone();
        s.dirty = false;
        s.null_preview = true;
        s.null_solo = true;
        for (id, expected, excluded) in [
            (first.clone(), Color32::RED, Color32::BLUE),
            (second, Color32::BLUE, Color32::RED),
            (first, Color32::RED, Color32::BLUE),
        ] {
            s.select_layer(id);
            for _ in 0..2 {
                let output = paint(&ctx, &mut s, 5);
                let meshes = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
                output.drop_without_applying_deltas();
                let has = |color| {
                    meshes.iter().any(|m| matches!(&m.primitive,
                    egui::epaint::Primitive::Mesh(mesh) if mesh.vertices.iter().any(|v| v.color == color)))
                };
                assert!(has(expected) && !has(excluded));
                assert!(s.preview_frames.frames.contains_key(&5));
            }
        }
    }

    #[test]
    fn replay_holds_rendered_effects_until_eviction_and_never_reuses_edits() {
        let ctx = Context::default();
        let mut s = fixture();
        assert!(crate::inspector::add_catalog_effect(&mut s, "boxblur"));
        s.dirty = false;
        let first = paint(&ctx, &mut s, 0);
        let cached = &s.preview_frames.frames[&0];
        let tex = cached.textures.first().expect("filter texture").id();
        assert!(!first.textures_delta.free.contains(&tex));
        assert!(first.textures_delta.set.contains_key(&tex));
        first.drop_without_applying_deltas();
        let replay = paint(&ctx, &mut s, 0);
        assert!(replay.shapes.iter().any(|p| p.shape.texture_id() == tex));
        assert!(!replay.textures_delta.set.contains_key(&tex));
        replay.drop_without_applying_deltas();
        paint(&ctx, &mut s, 2).drop_without_applying_deltas();
        assert_eq!(s.preview_frames.frames.len(), 2);
        let replay = paint(&ctx, &mut s, 0);
        assert!(replay.shapes.iter().any(|p| p.shape.texture_id() == tex));
        replay.drop_without_applying_deltas();
        s.preview_frames
            .set_limit(s.preview_frames.frames[&0].bytes);
        assert!(s.preview_frames.holds(tex));
        assert_eq!(s.preview_frames.frames.len(), 1);
        s.record_history();
        assert!(!s.preview_frames.holds(tex));
        let fresh = paint(&ctx, &mut s, 0);
        assert!(fresh.textures_delta.free.contains(&tex));
        assert!(!fresh.shapes.iter().any(|p| p.shape.texture_id() == tex));
        fresh.drop_without_applying_deltas();
        s.undo();
        assert_eq!(s.preview_frames.bytes, 0);
    }
    #[test]
    fn shared_image_is_charged_once_and_released_on_last_eviction() {
        let ctx = Context::default();
        let input = ctx.load_texture(
            "still",
            egui::ColorImage::filled([256, 256], Color32::RED),
            egui::TextureOptions::LINEAR,
        );
        let frame = || Frame {
            bytes: input.byte_size() + 1024,
            textures: vec![input.clone()],
            shapes: vec![ClippedShape::new(Rect::EVERYTHING, Shape::Noop)],
            detail: 1.,
        };
        let mut cache = Frames::default();
        cache.set_limit(input.byte_size() + 2048);
        for i in [0, 1, 1, 2] {
            cache.insert(i, frame());
        }
        assert_eq!(cache.frames.len(), 2);
        assert_eq!(cache.bytes, input.byte_size() + 2048);
        assert!(cache.holds(input.id()));
        cache.set_limit(input.byte_size() + 1024);
        assert!(cache.frames.contains_key(&2));
        assert!(cache.holds(input.id()));
        cache.set_limit(0);
        assert!(!cache.holds(input.id()));
        assert_eq!(cache.bytes, 0);
    }
    #[test]
    fn mcp_patch_clears_cached_frames_without_creating_an_undo_entry() {
        let ctx = Context::default();
        let mut s = fixture();
        s.sync_project().unwrap();
        paint(&ctx, &mut s, 0).drop_without_applying_deltas();
        assert!(s.preview_frames.bytes > 0);
        let mut patch = serde_json::to_value(&s.layers[0]).unwrap();
        patch["visible"] = false.into();
        assert!(s.apply_shared_layer(patch));
        assert_eq!(s.preview_frames.bytes, 0);
        assert!(s.undo_stack.is_empty());
    }
    #[test]
    fn bar_preserves_skipped_frames_and_moves_with_ruler() {
        let ctx = Context::default();
        let mut s = fixture();
        for i in [0, 1, 3] {
            paint(&ctx, &mut s, i).drop_without_applying_deltas();
        }
        for start in [4., -1.] {
            let result = ctx.run_ui(Default::default(), |ui| {
                s.preview_frames.rail(
                    ui.painter(),
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(100., 16.)),
                    start,
                    5.,
                    12,
                );
            });
            let ranges: Vec<_> = result
                .shapes
                .iter()
                .filter_map(|p| match &p.shape {
                    Shape::Rect(r) if r.fill == Color32::from_rgb(54, 214, 114) => {
                        Some([r.rect.left(), r.rect.right()])
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                ranges,
                vec![[start.max(0.), start + 10.], [start + 15., start + 20.]]
            );
            result.drop_without_applying_deltas();
        }
        s.preview_frames.set_limit(0);
        assert!(s.preview_frames.frames.is_empty());
        assert_eq!(s.preview_frames.bytes, 0);
    }
    #[test]
    fn changing_3d_quality_invalidates_cached_frames() {
        let ctx = Context::default();
        let mut s = fixture();
        paint(&ctx, &mut s, 0).drop_without_applying_deltas();
        assert!(s.preview_frames.frames.contains_key(&0));
        let mut mode = crate::playback::Quality::Quarter;
        crate::spatial::Preview3d::begin(&ctx, &mut mode, false);
        paint(&ctx, &mut s, 5).drop_without_applying_deltas();
        assert!(!s.preview_frames.frames.contains_key(&0));
    }

    #[test]
    fn cache_skips_missing_media_and_invalidates_changed_view() {
        let ctx = Context::default();
        let mut s = fixture();
        paint(&ctx, &mut s, 0).drop_without_applying_deltas();
        s.camera_view = !s.camera_view;
        paint(&ctx, &mut s, 5).drop_without_applying_deltas();
        assert!(!s.preview_frames.frames.contains_key(&0));
        s.layers[0].kind = LayerKind::Media;
        s.dirty = true;
        paint(&ctx, &mut s, 5).drop_without_applying_deltas();
        s.dirty = false;
        paint(&ctx, &mut s, 5).drop_without_applying_deltas();
        assert!(s.preview_frames.frames.is_empty());
    }
}
