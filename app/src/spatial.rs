//! Local perspective before parent and camera transforms. A flat layer stays
//! vector geometry. Only imported meshes need a depth buffer.
use crate::state::Layer;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
mod import;
mod lettering;
mod motion;
mod quality;
pub(crate) use quality::{quality_button, Preview3d};
mod shot;
mod studio;
pub(crate) use import::load;
pub(crate) use studio::{edit, menu, open_import, workspace, Studio};
type Point = [f32; 3];
const MAX_TRIANGLES: usize = 20_000;

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub(crate) struct Model {
    #[serde(deserialize_with = "read_faces")]
    faces: Vec<Face>,
    #[serde(default)]
    parts: Vec<Part>,
    #[serde(default)]
    light: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shot: Option<Arc<shot::Shot>>,
    #[serde(skip)]
    import_note: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Part {
    start: usize,
    name: String,
    pivot: Point,
    offset: Point,
    angles: Point,
    scale: Point,
    color: Option<[u8; 3]>,
    hidden: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keys: Vec<motion::Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<usize>,
    #[serde(default)]
    text: Option<(String, f32)>,
}
impl Part {
    fn new(start: usize, name: &str) -> Self {
        Self {
            start,
            name: name.chars().take(80).collect(),
            pivot: [0.; 3],
            offset: [0.; 3],
            angles: [0.; 3],
            scale: [1.; 3],
            color: None,
            hidden: false,
            keys: Vec::new(),
            parent: None,
            text: None,
        }
    }
    fn center(&self) -> Point {
        std::array::from_fn(|i| self.pivot[i] + self.offset[i])
    }
    fn point(&self, p: Point) -> Point {
        let mut v: Point = std::array::from_fn(|i| (p[i] - self.pivot[i]) * self.scale[i]);
        for (i, angle) in self.angles.iter().enumerate() {
            if *angle == 0. {
                continue;
            }
            let (a, b) = ((i + 1) % 3, (i + 2) % 3);
            let (s, c) = angle.to_radians().sin_cos();
            (v[a], v[b]) = (v[a] * c - v[b] * s, v[a] * s + v[b] * c);
        }
        let center = self.center();
        std::array::from_fn(|i| center[i] + v[i])
    }
}

type Face = ([Point; 3], [u8; 3]);

// Project archives can bypass the external format importers. Reject invalid
// geometry before allocating an unbounded face table or touching the rasterizer.
fn read_faces<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Face>, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct Faces;
    impl<'de> Visitor<'de> for Faces {
        type Value = Vec<Face>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a non-empty list of normalized model triangles")
        }
        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let mut faces = Vec::new();
            while let Some(face) = seq.next_element::<Face>()? {
                if faces.len() >= MAX_TRIANGLES
                    || !face
                        .0
                        .iter()
                        .flatten()
                        .all(|v| v.is_finite() && v.abs() <= 0.45)
                {
                    return Err(S::Error::custom(
                        "Invalid model geometry or triangle limit exceeded",
                    ));
                }
                faces.push(face);
            }
            if faces.is_empty() {
                return Err(S::Error::custom("Empty model"));
            }
            Ok(faces)
        }
    }
    d.deserialize_seq(Faces)
}

pub fn neutral(v: &Point) -> bool {
    *v == [0.; 3]
}

pub fn controls(ui: &mut egui::Ui, l: &mut Layer) -> bool {
    let before = (l.orbit, l.rotation);
    ui.spacing_mut().item_spacing = Vec2::new(3., 2.);
    ui.horizontal_wrapped(|ui| {
        let flat = l.model.is_none();
        // Avoid an exactly edge-on, invisible title when trying a preset.
        let side = if flat { 65. } else { 90. };
        for (name, pose) in [
            ("Front", [0., 0.]),
            ("Side", [0., side]),
            ("Top", [side, 0.]),
            ("Angle", [-23., 35.]),
        ] {
            if ui.small_button(name).clicked() {
                l.orbit[..2].copy_from_slice(&pose);
            }
        }
    });
    if l.model.is_some() {
        ui.strong("Scene camera");
    }
    let [tilt, turn, lens] = &mut l.orbit;
    for (label, value, suffix, range) in [
        ("Tilt X", tilt, "°", -360.0..=360.),
        ("Turn Y", turn, "°", -360.0..=360.),
        ("Roll Z", &mut l.rotation, "°", -360.0..=360.),
        ("Lens", lens, "%", -200.0..=200.),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized([45., 22.], egui::Label::new(label));
            ui.spacing_mut().slider_width = (ui.available_width() - 56.).max(28.);
            ui.add(
                egui::Slider::new(value, range.clone())
                    .show_value(false)
                    .clamping(egui::SliderClamping::Edits),
            );
            ui.add(
                egui::DragValue::new(value)
                    .speed(0.5)
                    .range(if label == "Lens" {
                        f32::MIN..=f32::MAX
                    } else {
                        range
                    })
                    .clamp_existing_to_range(false)
                    .suffix(suffix)
                    .max_decimals(1),
            );
        });
    }
    before != (l.orbit, l.rotation)
}

#[derive(Clone, Copy)]
pub struct Projection {
    sx: f32,
    cx: f32,
    sy: f32,
    cy: f32,
    lens: f32,
    zoom: f32,
    raster_offset: Vec2,
}
impl Projection {
    fn new([x, y, lens]: Point, span: f32) -> Self {
        let (sx, cx) = x.to_radians().sin_cos();
        let (sy, cy) = y.to_radians().sin_cos();
        Self {
            sx,
            cx,
            sy,
            cy,
            // Preserve legacy 0..100 optics. Outside that band the lens
            // changes magnification continuously without crossing the eye.
            raster_offset: Vec2::ZERO,
            zoom: ((lens - lens.clamp(0., 100.)) / 100.)
                .clamp(-12., 12.)
                .exp2(),
            lens: (0.32 + 0.006 * lens.clamp(0., 100.)) / span.max(1.),
        }
    }
    pub fn plane(l: &Layer, stage: Rect) -> Option<Self> {
        (l.model.is_none()
            && (l.orbit[0] != 0. || l.orbit[1] != 0. || !(0.0..=100.).contains(&l.orbit[2])))
        .then(|| Self::new(l.orbit, (stage.size() * Vec2::from(l.scale)).length()))
    }
    fn rotate(self, [x, y, z]: Point) -> Point {
        let (y, z) = (self.cx * y - self.sx * z, self.sx * y + self.cx * z);
        [self.cy * x + self.sy * z, y, self.cy * z - self.sy * x]
    }
    pub fn map(self, c: Pos2, p: Pos2) -> Pos2 {
        let [x, y, z] = self.rotate([p.x - c.x, p.y - c.y, 0.]);
        c + Vec2::new(x, y) * self.zoom / (1. - self.lens * z).max(0.1)
    }
    pub fn unmap(self, c: Pos2, p: Pos2) -> Pos2 {
        let v = (p - c) / self.zoom;
        let a = self.cy - v.x * self.lens * self.sy;
        let b = self.sx * (self.sy + v.x * self.lens * self.cy);
        let d = -v.y * self.lens * self.sy;
        let e = self.cx + v.y * self.lens * self.cy * self.sx;
        let det = a * e - b * d;
        if det.abs() < 1e-6 {
            return c + Vec2::splat(1e6);
        }
        c + Vec2::new(v.x * e - v.y * b, a * v.y - d * v.x) / det
    }
    pub fn apply(self, c: Pos2, m: &mut egui::Mesh, preview: Preview3d) {
        // Bound perspective interpolation error on image quads without
        // subdividing glyphs and complex vector paths.
        if m.vertices.len() == 4 && m.indices.len() == 6 {
            for _ in 0..preview.subdivisions() {
                let old = std::mem::take(&mut m.indices);
                for tri in old.as_chunks::<3>().0 {
                    let [a, b, d] = [tri[0], tri[1], tri[2]];
                    let i = m.vertices.len() as u32;
                    for (u, v) in [(a, b), (b, d), (d, a)] {
                        let (u, v) = (m.vertices[u as usize], m.vertices[v as usize]);
                        m.vertices.push(egui::epaint::Vertex {
                            pos: u.pos.lerp(v.pos, 0.5),
                            uv: u.uv.lerp(v.uv, 0.5),
                            color: u.color.lerp_to_gamma(v.color, 0.5),
                        });
                    }
                    m.indices.extend_from_slice(&[
                        a,
                        i,
                        i + 2,
                        i,
                        b,
                        i + 1,
                        i + 2,
                        i + 1,
                        d,
                        i,
                        i + 1,
                        i + 2,
                    ]);
                }
            }
        }
        for v in &mut m.vertices {
            v.pos = self.map(c, v.pos);
        }
    }
}

impl Model {
    #[cfg(test)]
    fn render(&self, orbit: Point, n: usize) -> egui::ColorImage {
        self.raster(Projection::new(orbit, 1.), n, None)
    }
    #[cfg(test)]
    fn raster(&self, proj: Projection, n: usize, ids: Option<&mut [u16]>) -> egui::ColorImage {
        self.raster_at(proj, n, ids, None)
    }
    fn raster_at(
        &self,
        proj: Projection,
        n: usize,
        ids: Option<&mut [u16]>,
        time: Option<f32>,
    ) -> egui::ColorImage {
        self.raster_world(proj, n, ids, &self.transforms(time))
    }
    fn raster_world(
        &self,
        proj: Projection,
        n: usize,
        mut ids: Option<&mut [u16]>,
        world: &[motion::Matrix],
    ) -> egui::ColorImage {
        let mut depth = vec![f32::NEG_INFINITY; n * n];
        let mut image = egui::ColorImage::filled([n, n], Color32::TRANSPARENT);
        let pixels = image.pixels_mut();
        let mut index = 0;
        let [lx, ly, intensity] = self.light.unwrap_or([-0.4, -0.6, 1.]);
        let lz = (1. - lx * lx - ly * ly).max(0.).sqrt();
        let lz = if self.light.is_none() { 0.69 } else { lz };
        for (j, (face, rgb)) in self.faces.iter().take(MAX_TRIANGLES).enumerate() {
            while self.parts.get(index + 1).is_some_and(|p| p.start <= j) {
                index += 1;
            }
            let part = self.parts.get(index);
            if part.is_some_and(|p| p.hidden) {
                continue;
            }
            let rgb = part.and_then(|p| p.color).unwrap_or(*rgb);
            let rotated = face.map(|v| proj.rotate(world.get(index).map_or(v, |m| m.point(v))));
            if rotated.iter().any(|v| 1. - proj.lens * v[2] <= 0.1) {
                continue;
            }
            let [a, b, c] = rotated;
            let u: Point = std::array::from_fn(|i| b[i] - a[i]);
            let v: Point = std::array::from_fn(|i| c[i] - a[i]);
            let normal = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let len = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            if !len.is_finite() || len < 1e-10 {
                continue;
            }
            let light = 0.44
                + intensity
                    * 0.65
                    * ((lx * normal[0] + ly * normal[1] + lz * normal[2]) / len).abs();
            let [r, g, b] = rgb.map(|c| (c as f32 * light) as u8);
            let color = Color32::from_rgb(r, g, b);
            let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] = rotated.map(|[x, y, z]| {
                let q = 1. / (1. - proj.lens * z).max(0.1);
                [
                    (0.5 + proj.raster_offset.x + x * q * proj.zoom) * n as f32,
                    (0.5 + proj.raster_offset.y + y * q * proj.zoom) * n as f32,
                    if proj.lens == 0. { z } else { q },
                ]
            });
            let det = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
            if !det.is_finite() || det.abs() < 1e-6 {
                continue;
            }
            let inv = det.recip();
            let span = |x: f32, y: f32, z: f32| {
                (x.min(y).min(z) as usize)..(x.max(y).max(z).ceil() as usize).min(n)
            };
            for y in span(ay, by, cy) {
                let dy = y as f32 + 0.5 - ay;
                for x in span(ax, bx, cx) {
                    let dx = x as f32 + 0.5 - ax;
                    let u = (dx * (cy - ay) - dy * (cx - ax)) * inv;
                    let v = (dy * (bx - ax) - dx * (by - ay)) * inv;
                    if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
                        let i = y * n + x;
                        let z = az + u * (bz - az) + v * (cz - az);
                        if z > depth[i] {
                            pixels[i] = color;
                            depth[i] = z;
                            if let Some(map) = ids.as_deref_mut() {
                                map[i] = index as u16;
                            }
                        }
                    }
                }
            }
        }
        image
    }
    pub fn paint(self: &Arc<Self>, p: &egui::Painter, l: &Layer, c: Pos2, size: Vec2, time: f32) {
        // Retain one pose per model so two static layers don't invalidate
        // one another. Bound both the texture count and total texel cost.
        type Cached = (
            std::sync::Weak<Model>,
            Point,
            usize,
            usize,
            egui::TextureHandle,
        );
        let local = time - l.model_origin_sec.unwrap_or(l.start_sec);
        let shot_frame = self.shot.as_ref().map_or(0, |s| s.sample(local));
        let frame = if self.parts.iter().any(|p| !p.keys.is_empty()) {
            local.to_bits() as usize
        } else {
            shot_frame
        };
        let ctx = p.ctx();
        let id = egui::Id::unique("mesh-preview");
        let pixels = (size.max_elem() * ctx.pixels_per_point()).ceil() as usize;
        let (n, max_side) = if let Some(budget) = crate::playback::Budget::for_context(ctx) {
            Preview3d::current(ctx).layer_limits(pixels, budget)
        } else {
            let cap = if self.shot.is_some() { 1920 } else { 1024 };
            (pixels.clamp(32, cap), cap)
        };
        let weak = Arc::downgrade(self);
        type Cache = std::collections::VecDeque<Cached>;
        let old = ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<Cache>(id);
            cache.retain(|(m, _, _, _, _)| m.strong_count() != 0);
            cache
                .iter()
                .position(|(m, _, _, _, _)| m.ptr_eq(&weak))
                .and_then(|i| cache.remove(i))
        });
        let handle = if let Some((_, _, _, _, handle)) =
            old.filter(|(_, o, s, f, _)| *o == l.orbit && *s == n && *f == frame)
        {
            handle
        } else {
            ctx.load_texture(
                "model",
                self.shot.as_ref().map_or_else(
                    || self.raster_at(Projection::new(l.orbit, 1.), n, None, Some(local)),
                    |s| s.image_at(self, shot_frame, n, l.orbit, Some(local)),
                ),
                egui::TextureOptions::LINEAR,
            )
        };
        ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<Cache>(id);
            cache.push_front((weak, l.orbit, n, frame, handle.clone()));
            let mut pixels = 0;
            let count = cache
                .iter()
                .take(4)
                .take_while(|(_, _, side, _, _)| {
                    pixels += side * side;
                    pixels <= max_side * max_side * 2
                })
                .count();
            cache.truncate(count);
        });
        crate::frame_cache::retain(ctx, &handle);
        let mut m = egui::Mesh::with_texture(handle.id());
        m.add_rect_with_uv(
            Rect::from_center_size(c, size),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            Color32::WHITE.gamma_multiply(l.opacity.clamp(0., 1.)),
        );
        m.rotate(egui::emath::Rot2::from_angle(l.rotation.to_radians()), c);
        p.add(egui::Shape::mesh(m));
    }
}

pub(crate) fn insert(state: &mut crate::state::EditorState, name: &str, model: Model) {
    use crate::state::{InspectorTab, LayerKind, TransformSubTab};
    state.playing = false;
    state.add_layer(LayerKind::Shape, name, "3D model", Color32::WHITE);
    let w = state.project.width.max(1) as f32;
    let h = state.project.height.max(1) as f32;
    let side = w.min(h) * 0.85;
    if let Some(l) = state.selected_mut() {
        l.model_origin_sec = Some(l.start_sec);
        l.model = Some(Arc::new(model));
        l.scale = [side / w, side / h];
    }
    state.tab = InspectorTab::Transform;
    state.transform_subtab = TransformSubTab::Rotation;
    state.orbit_open = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::{fixture, render_state};
    #[test]
    fn invalid_archive_mesh_is_rejected() {
        assert!(serde_json::from_str::<Model>(r#"{"faces":[]}"#).is_err());
        let triangle = ([[0.1f32, 0.2, 1e9]; 3], [128u8, 255, 42]);
        let data = serde_json::json!({"faces":[triangle]});
        assert!(serde_json::from_value::<Model>(data).is_err());
    }
    #[test]
    fn projected_corners_and_inverse() {
        let proj = Projection::new([25., 50., 75.], 150.);
        let c = Pos2::new(64., 66.);
        for x in [-50., 50.] {
            let p = c + Vec2::new(x, 40.);
            let q = proj.map(c, p);
            assert!(p.distance(q) > 4.);
            assert!(proj.unmap(c, q).distance(p) < 0.001);
        }
        let height = |x| {
            proj.map(c, c + Vec2::new(x, 50.))
                .distance(proj.map(c, c + Vec2::new(x, -50.)))
        };
        assert!(height(-50.) > height(50.) * 1.3);
    }
    #[test]
    fn animated_plane_survives_roundtrip() {
        let mut s = fixture(160, 100, None);
        let id = s.layers[0].id.clone();
        s.select_layer(Some(id));
        crate::inspector::keyframe(&mut s);
        s.seek_frame(24);
        s.layers[0].orbit = [0., 70., 50.];
        crate::inspector::keyframe(&mut s);
        let a = render_state(&mut s, 0);
        let b = render_state(&mut s, 12);
        let c = render_state(&mut s, 24);
        let width = |im: &image::RgbaImage| {
            (0..im.width())
                .filter(|x| im[(*x, 50)] != c[(0, 50)])
                .count()
        };
        assert!(
            width(&a) > width(&b) && width(&b) > width(&c) && width(&c) > 30,
            "{:?}",
            [width(&a), width(&b), width(&c)]
        );
        s.seek_frame(12);
        assert!((s.layers[0].orbit[1] - 35.).abs() < 0.1);
    }
    #[test]
    fn depth_test_and_obj() {
        let mut m = Model::default();
        m.ufbx(b"v -1 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n", true, &[])
            .unwrap();
        m.normalize().unwrap();
        let tri = m.faces[0].0;
        let near = tri.map(|[x, y, _]| [x, y, 0.1]);
        m.faces = vec![(near, [255, 0, 0]), (tri, [0, 255, 0])];
        let im = m.render([0.; 3], 64);
        assert!(im[(32, 32)].r() > 128 && im[(32, 32)].g() == 0);
        m.faces.reverse();
        assert_eq!(im, m.render([0.; 3], 64));
    }
    #[test]
    #[ignore = "Set EXO_MODELS and EXO_DEMO_OUTPUT for the ExoBot archive and MP4"]
    fn animated_model_archive() {
        use crate::export::{native, Format};
        use exomotion_shared::project::{FrameRate, Project};
        let root = std::path::PathBuf::from(std::env::var_os("EXO_MODELS").unwrap());
        let out = std::path::PathBuf::from(std::env::var_os("EXO_DEMO_OUTPUT").unwrap());
        let (_, model) = load(&[root.join("Matched-ExoBot/ExoBot.glb")]).unwrap();
        let mut project = Project::new(
            "exobot-turn",
            "ExoBot · Turntable",
            640,
            480,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        project.duration_frames = 72;
        project.metadata.insert(
            crate::state::BACKGROUND_METADATA_KEY.into(),
            serde_json::json!([17, 23, 35, 255]),
        );
        let mut s = crate::state::EditorState::new(project, None);
        insert(&mut s, "ExoBot", model);
        s.layers[0].end_sec = 3.;
        for (frame, tilt, turn) in [
            (0, 0., 0.),
            (18, -15., 90.),
            (36, -20., 180.),
            (54, -15., 270.),
            (71, 0., 360.),
        ] {
            s.seek_frame(frame);
            s.layers[0].orbit = [tilt, turn, 20.];
            crate::inspector::keyframe(&mut s);
        }
        s.seek_frame(0);
        s.sync_project().unwrap();
        let bytes = crate::archive::zip(&s.project).unwrap();
        let restored = crate::archive::read(&bytes).unwrap();
        let mut copy = crate::state::EditorState::new(restored.clone(), None);
        assert_eq!(copy.layers[0].model.as_ref().unwrap().faces.len(), 440);
        assert_eq!(copy.layers[0].transform_keyframes.len(), 5);
        assert_eq!(render_state(&mut s, 18), render_state(&mut copy, 18));
        assert_ne!(render_state(&mut copy, 0), render_state(&mut copy, 18));
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("ExoBot.zip"), bytes).unwrap();
        native::write_frames(restored, Format::Mp4, &out.join("ExoBot.mp4"), |_| Ok(())).unwrap();
    }
    #[test]
    #[ignore = "Set EXO_MODELS to extracted ExoMotion-3D-Samples"]
    fn sample_models() {
        let root = std::path::PathBuf::from(std::env::var_os("EXO_MODELS").unwrap());
        let out = root.parent().unwrap();
        let mut paths = vec![root.clone()];
        let mut n = 0;
        let mut robot = None;
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                paths.extend(std::fs::read_dir(path).unwrap().map(|p| p.unwrap().path()));
                continue;
            }
            if !matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("blend" | "obj" | "fbx" | "gltf" | "glb")
            ) {
                continue;
            }
            let (name, m) = load(std::slice::from_ref(&path))
                .unwrap_or_else(|e| panic!("{} {e}", path.display()));
            eprintln!("{} {} triangles", path.display(), m.faces.len());
            let mut s = fixture(320, 240, None);
            s.layers.clear();
            insert(&mut s, &name, m);
            let im = render_state(&mut s, 0);
            assert!(im.pixels().filter(|p| **p != im[(0, 0)]).count() > 80);
            im.save(out.join(format!(
                "{}.png",
                path.file_name().unwrap().to_string_lossy()
            )))
            .unwrap();
            s.layers[0].orbit = [-21., 35., 25.];
            let im2 = render_state(&mut s, 0);
            assert!(im != im2, "No visible rotation on {}", path.display());
            if name == "ExoBot" {
                assert_eq!(s.layers[0].model.as_ref().unwrap().faces.len(), 440);
                assert!(
                    robot.get_or_insert_with(|| im2.clone()) == &im2,
                    "ExoBot projection diverged on {}",
                    path.display()
                );
                im2.save(out.join(format!(
                    "angle-{}.png",
                    path.extension().unwrap().to_string_lossy()
                )))
                .unwrap();
            }
            n += 1;
        }
        assert_eq!(n, 17);
    }
}
