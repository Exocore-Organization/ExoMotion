//! Local perspective before parent and camera transforms. A flat layer stays
//! vector geometry. Only imported meshes need a depth buffer.
use crate::{
    media::planes::{Pictures, Surface},
    state::Layer,
};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
mod faces;
mod flight;
use faces::Mesh;
use flight::FlightView;
pub(crate) mod import;
mod lettering;
mod motion;
mod quality;
pub(crate) use quality::{quality_button, Preview3d};
mod shot;
mod studio;
pub(crate) use import::load;
pub(crate) use studio::{
    bridge,
    kit::{encode, save_library},
};
pub(crate) use studio::{edit, menu, open_import, workspace, FlyControls, Studio};
type Point = [f32; 3];
pub(crate) const MAX_TRIANGLES: usize = 20_000;
const MAX_SCENE_FACES: usize = 1_000_000;

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub(crate) struct Model {
    #[serde(deserialize_with = "read_faces")]
    faces: Mesh,
    #[serde(default)]
    parts: Vec<Part>,
    #[serde(default)]
    light: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shot: Option<Arc<shot::Shot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera_frame: Option<[u32; 2]>,
    // Camera translation in scene-local seconds. Older scenes stay centered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    camera_move: Vec<motion::Key>,
    #[serde(skip)]
    import_note: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Part {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    group: bool,
    // Timeline membership is independent of mechanical joint parenting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<usize>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    face: Option<Arc<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    surface: Option<Arc<Surface>>,
}
impl Part {
    fn new(start: usize, name: &str) -> Self {
        Self {
            group: false,
            owner: None,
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
            face: None,
            surface: None,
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

impl Model {
    fn camera_position(&self, time: f32) -> [f32; 2] {
        motion::sample(&self.camera_move, time)
            .map(|p| [p.offset[0], p.offset[1]])
            .unwrap_or_default()
    }
    pub(crate) fn picture(asset: crate::media::Asset, start: f32) -> Self {
        let mut p = Part::new(0, &asset.name);
        let [w, h] = [asset.width, asset.height];
        let scale = 0.36 / w.max(h) as f32;
        let (x, y) = (w as f32 * scale, h as f32 * scale);
        let [a, b, c, d] = [[-x, -y, 0.], [x, -y, 0.], [x, y, 0.], [-x, y, 0.]];
        p.surface = Some(Arc::new(Surface {
            duration_ms: asset.duration_ms,
            uri: asset.uri,
            size: [w, h],
            start,
        }));
        Self {
            parts: vec![p],
            faces: vec![([a, b, c], [255; 3]), ([a, c, d], [255; 3])].into(),
            ..Self::default()
        }
    }
    pub(crate) fn surfaces(&self) -> impl Iterator<Item = (usize, &Surface)> {
        self.parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.surface.as_deref()?)))
    }
    pub(crate) fn visible_surfaces(&self) -> impl Iterator<Item = (usize, &Surface)> {
        let hidden = self.group_styles().0;
        self.surfaces()
            .filter(move |(i, _)| !self.parts[*i].hidden && hidden.get(*i) == Some(&false))
    }
    fn quad(&self, p: &Part) -> Option<[Point; 4]> {
        let [a, b, c] = self.faces.get(p.start)?.0;
        let d = self.faces.get(p.start.checked_add(1)?)?.0[2];
        Some([a, b, c, d])
    }
}

type Face = ([Point; 3], [u8; 3]);

// Project archives can bypass the external format importers. Reject invalid
// geometry before allocating an unbounded face table or touching the rasterizer.
fn read_faces<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Mesh, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct Faces;
    impl<'de> Visitor<'de> for Faces {
        type Value = Mesh;
        fn visit_str<E: Error>(self, input: &str) -> Result<Mesh, E> {
            Mesh::unpack(input).map_err(E::custom)
        }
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
            Ok(faces.into())
        }
    }
    d.deserialize_any(Faces)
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
    eye_xy: [f32; 2],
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
            eye_xy: [0.; 2],
            zoom: ((lens - lens.clamp(0., 100.)) / 100.)
                .clamp(-12., 12.)
                .exp2(),
            lens: (0.32 + 0.006 * lens.clamp(0., 100.)) / span.max(1.),
        }
    }
    fn translated(mut self, xy: [f32; 2]) -> Self {
        self.eye_xy = xy;
        self
    }
    fn inverse_rotate(self, [x, y, z]: Point) -> Point {
        let (x, z) = (self.cy * x - self.sy * z, self.sy * x + self.cy * z);
        [x, self.cx * y + self.sx * z, self.cx * z - self.sx * y]
    }
    pub fn plane(l: &Layer, stage: Rect) -> Option<Self> {
        (l.model.is_none()
            && (l.orbit[0] != 0. || l.orbit[1] != 0. || !(0.0..=100.).contains(&l.orbit[2])))
        .then(|| Self::new(l.orbit, (stage.size() * Vec2::from(l.scale)).length()))
    }
    fn rotate(self, [x, y, z]: Point) -> Point {
        let (y, z) = (self.cx * y - self.sx * z, self.sx * y + self.cx * z);
        [
            self.cy * x + self.sy * z - self.eye_xy[0],
            y - self.eye_xy[1],
            self.cy * z - self.sy * x,
        ]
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
    #[cfg(test)]
    fn raster_at(
        &self,
        proj: Projection,
        n: usize,
        ids: Option<&mut [u16]>,
        time: Option<f32>,
    ) -> egui::ColorImage {
        self.raster_world(proj, n, ids, &self.transforms(time), None)
    }
    #[cfg(test)]
    fn raster_world(
        &self,
        proj: Projection,
        n: usize,
        ids: Option<&mut [u16]>,
        world: &[motion::Matrix],
        targets: Option<&[u16; studio::MAX_PARTS]>,
    ) -> egui::ColorImage {
        self.raster_pictures(proj, n, ids, world, targets, &Pictures::default())
    }
    fn raster_pictures(
        &self,
        proj: Projection,
        n: usize,
        mut ids: Option<&mut [u16]>,
        world: &[motion::Matrix],
        targets: Option<&[u16; studio::MAX_PARTS]>,
        pictures: &Pictures,
    ) -> egui::ColorImage {
        let mut planes = Vec::new();
        let mut depth = vec![f32::NEG_INFINITY; n * n];
        let mut image = egui::ColorImage::filled([n, n], Color32::TRANSPARENT);
        let pixels = image.pixels_mut();
        let (hidden, colors) = self.group_styles();
        let [lx, ly, intensity] = self.light.unwrap_or([-0.4, -0.6, 1.]);
        let lz = (1. - lx * lx - ly * ly).max(0.).sqrt();
        let lz = if self.light.is_none() { 0.69 } else { lz };
        let view = exomotion_raster::world::MeshView {
            size: n,
            angles: [proj.cx, proj.sx, proj.cy, proj.sy],
            eye: proj.eye_xy,
            offset: [proj.raster_offset.x, proj.raster_offset.y],
            zoom: proj.zoom,
            lens: proj.lens,
            light: [lx, ly, lz, intensity],
        };
        for index in 0..self.parts.len().clamp(1, studio::MAX_PARTS) {
            let hit = targets.map_or(index as u16, |t| t[index]);
            if hit == u16::MAX {
                continue;
            }
            let part = self.parts.get(index);
            if hidden.get(index) == Some(&true) || part.is_some_and(|p| p.hidden) {
                continue;
            }
            if let Some(part) = part.filter(|p| p.surface.is_some()) {
                if let (Some(corners), Some(texture)) =
                    (self.quad(part), pictures.frames.get(&index))
                {
                    planes.push(exomotion_raster::planes::Plane {
                        hit,
                        image: texture,
                        corners: corners.map(|p| {
                            let [x, y, z] = proj.rotate(world.get(index).map_or(p, |m| m.point(p)));
                            let d = 1. - proj.lens * z;
                            [
                                ((0.5 + proj.raster_offset.x) * d + x * proj.zoom) * n as f32,
                                ((0.5 + proj.raster_offset.y) * d + y * proj.zoom) * n as f32,
                                if proj.lens == 0. { z } else { 1. },
                                d,
                            ]
                        }),
                    });
                }
                continue;
            }
            let rgb = colors
                .get(index)
                .copied()
                .flatten()
                .or_else(|| part.and_then(|p| p.color));
            let start = part.map_or(0, |p| p.start);
            if let Some(faces) = self.faces.get(start..self.end(index)) {
                view.draw_blocks(
                    faces,
                    self.faces.blocks().map(|b| (b, start)),
                    world.get(index).map(|m| m.0),
                    rgb,
                    hit,
                    pixels,
                    &mut depth,
                    ids.as_deref_mut(),
                );
            }
        }
        exomotion_raster::planes::draw(&mut planes, &mut image, &mut depth, ids);
        image
    }
    pub fn paint(
        self: &Arc<Self>,
        p: &egui::Painter,
        l: &Layer,
        c: Pos2,
        size: Vec2,
        time: f32,
        needs_pixels: bool,
    ) {
        // Retain one pose per model so two static layers don't invalidate
        // one another. Bound both the texture count and total texel cost.
        type Cached = (
            std::sync::Weak<Model>,
            Point,
            usize,
            usize,
            egui::TextureHandle,
            Vec<(usize, std::sync::Weak<egui::ColorImage>)>,
        );
        let local = time - l.model_origin_sec.unwrap_or(l.start_sec);
        let shot_frame = self.shot.as_ref().map_or(0, |s| s.sample(local));
        let frame = if self.camera_move.len() > 1 || self.parts.iter().any(|p| !p.keys.is_empty()) {
            local.to_bits() as usize
        } else {
            shot_frame
        };
        let ctx = p.ctx();
        let pictures = if self.surfaces().next().is_some() {
            Pictures::get(ctx, l)
        } else {
            Pictures::default()
        };
        let id = egui::Id::unique("mesh-preview");
        let pixels = (size.max_elem() * ctx.pixels_per_point()).ceil() as usize;
        let (n, max_side) = if let Some(budget) = crate::playback::Budget::for_context(ctx) {
            Preview3d::current(ctx).layer_limits(pixels, budget)
        } else {
            let cap = if self.shot.is_some() { 1920 } else { 1024 };
            (pixels.clamp(32, cap), cap)
        };
        let eye = motion::sample(&self.camera_move, local).and_then(|k| k.eye);
        let weak = Arc::downgrade(self);
        type Cache = std::collections::VecDeque<Cached>;
        let old = ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<Cache>(id);
            cache.retain(|(m, _, _, _, _, _)| m.strong_count() != 0);
            cache
                .iter()
                .position(|(m, _, _, _, _, _)| m.ptr_eq(&weak))
                .and_then(|i| cache.remove(i))
        });
        let handle = if let Some((_, _, _, _, handle, _)) =
            old.filter(|(_, o, s, f, tex, images)| {
                images.len() == pictures.frames.len()
                    && images.iter().all(|(i, m)| {
                        pictures
                            .frames
                            .get(i)
                            .is_some_and(|p| std::ptr::eq(m.as_ptr(), Arc::as_ptr(p)))
                    })
                    && *o == l.orbit
                    && *s == n
                    && *f == frame
                    && (!needs_pixels || crate::pixel_effects::source(ctx, l, tex.id()).is_some())
            }) {
            handle
        } else {
            let image = Arc::new(if let Some(eye) = eye {
                let mut world = self.at_time(local, true);
                let proj =
                    FlightView::new(eye, l.orbit, self.camera_position(local)).apply(&mut world);
                self.raster_pictures(proj, n, None, &world, None, &pictures)
            } else {
                self.shot.as_ref().map_or_else(
                    || {
                        self.raster_pictures(
                            Projection::new(l.orbit, 1.).translated(self.camera_position(local)),
                            n,
                            None,
                            &self.transforms(Some(local)),
                            None,
                            &pictures,
                        )
                    },
                    |s| {
                        s.image_at(
                            self,
                            shot_frame,
                            n,
                            l.orbit,
                            Some(local),
                            &pictures,
                            self.camera_position(local),
                        )
                    },
                )
            });
            let tex = ctx.load_texture("model", image.clone(), egui::TextureOptions::LINEAR);
            if needs_pixels {
                crate::pixel_effects::remember(ctx, tex.id(), image);
            }
            tex
        };
        ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<Cache>(id);
            cache.push_front((
                weak,
                l.orbit,
                n,
                frame,
                handle.clone(),
                pictures
                    .frames
                    .iter()
                    .map(|(&i, m)| (i, Arc::downgrade(m)))
                    .collect(),
            ));
            let mut pixels = 0;
            let count = cache
                .iter()
                .take(4)
                .take_while(|(_, _, side, _, _, _)| {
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
            self.camera_uv(eye.is_some()),
            Color32::from_rgba_unmultiplied(l.color[0], l.color[1], l.color[2], l.color[3])
                .gamma_multiply(l.opacity.clamp(0., 1.)),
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
        m.faces = vec![(near, [255, 0, 0]), (tri, [0, 255, 0])].into();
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

#[cfg(test)]
mod media_tests {
    use super::*;
    use crate::{export::effect_checks::render_state, media::Asset, state::EditorState};
    use exomotion_shared::project::{FrameRate, Project, TrackKind};
    fn reopened(bytes: Vec<u8>, start: f32) -> EditorState {
        let mut project = Project::new(
            "3d-media",
            "Scene",
            128,
            128,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        project.duration_frames = 48;
        let mut s = EditorState::new(project, None);
        let m = Model::picture(Asset::read("Plane", bytes).unwrap(), start);
        insert(&mut s, "Plane", m);
        s.sync_project().unwrap();
        let zip = crate::archive::zip(&s.project).unwrap();
        let restored = crate::archive::read(&zip).unwrap();
        assert!(restored.tracks.iter().all(|t| t.kind != TrackKind::Audio));
        let editor = EditorState::new(restored, None);
        assert!(editor.layers[0]
            .model
            .as_ref()
            .unwrap()
            .surfaces()
            .next()
            .is_some());
        editor
    }
    #[test]
    fn still_preserves_aspect_and_deserializes_in_export() {
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(64, 32, image::Rgba([239, 65, 44, 255]))
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let mut s = reopened(buf.into_inner(), 0.);
        let img = render_state(&mut s, 0);
        let red = |x, y| img.get_pixel(x, y).0 == [239, 65, 44, 255];
        assert!(red(64, 64) && red(34, 64) && !red(64, 34));
    }
    #[test]
    fn gif_starts_at_scene_time_and_loops() {
        let mut data = Vec::new();
        {
            let mut encoder = gif::Encoder::new(&mut data, 1, 1, &[255, 0, 0, 0, 255, 0]).unwrap();
            for i in [0, 1] {
                encoder
                    .write_frame(&gif::Frame {
                        width: 1,
                        height: 1,
                        delay: 25,
                        buffer: std::borrow::Cow::Owned(vec![i]),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        let mut s = reopened(data, 0.25);
        let pixel = |s: &mut EditorState, f| render_state(s, f).get_pixel(64, 64).0;
        assert_ne!(pixel(&mut s, 1), [255, 0, 0, 255]);
        for (f, color) in [
            (6, [255, 0, 0, 255]),
            (12, [0, 255, 0, 255]),
            (18, [255, 0, 0, 255]),
        ] {
            assert_eq!(pixel(&mut s, f), color);
        }
    }
    #[test]
    fn mp4_decodes_in_scene_without_audio() {
        if std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("beats.mp4");
        let status=std::process::Command::new("ffmpeg").args([
            "-v","error","-f","lavfi","-i","color=red:size=64x64:rate=24:duration=0.5,drawbox=color=blue:t=fill:enable='gte(t,0.25)'",
            "-f","lavfi","-i","sine=frequency=220:duration=0.5","-c:v","mpeg4","-c:a","aac","-threads","1",
        ]).arg(&file).status().unwrap();
        assert!(status.success());
        let mut s = reopened(std::fs::read(file).unwrap(), 0.);
        let a = render_state(&mut s, 0);
        let b = render_state(&mut s, 8);
        assert!(a[(64, 64)][0] > 235 && a[(64, 64)][2] < 15);
        assert!(b[(64, 64)][2] > 235 && b[(64, 64)][0] < 15);
        assert_eq!(a, render_state(&mut s, 0));

        // Exercise interactive decoder polling separately from exact rendering.
        let ctx = eframe::egui::Context::default();
        let mut pool = crate::media::planes::Pool::default();
        let model = s.layers[0].model.as_ref().unwrap();
        for (frame, channel) in [(0, 0), (8, 2), (0, 0)] {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                let (pictures, _) = pool
                    .studio(&ctx, model, frame as f32 / 24., 24., 128)
                    .unwrap();
                if pictures
                    .frames
                    .get(&0)
                    .is_some_and(|img| img.pixels()[0][channel] > 235)
                {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "stale studio frame at {frame}"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
}
