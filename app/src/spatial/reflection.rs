//! Native planar reflections. Render the actual mirrored solid geometry
//! clipped to the visible side of an editable planar receiver, then composite
//! only its depth-tested pixels. No screen-space reuse or painted reflection.
use super::*;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Reflection {
    pub strength: f32,
    pub roughness: f32,
}
impl Default for Reflection {
    fn default() -> Self {
        Self {
            strength: 0.66,
            roughness: 0.12,
        }
    }
}
impl Reflection {
    pub(crate) fn validate(self) -> Result<Self, String> {
        if (0.0..=1.).contains(&self.strength) && (0.0..=1.).contains(&self.roughness) {
            Ok(self)
        } else {
            Err("Reflection strength and roughness must be 0–1".into())
        }
    }
}
fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: Point, b: Point) -> f32 {
    a.iter().zip(b).map(|(&v, w)| v * w).sum()
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normal(a: Point, b: Point, c: Point) -> Option<Point> {
    let n = cross(sub(b, a), sub(c, a));
    let len = dot(n, n).sqrt();
    (len > 1e-7 && len.is_finite()).then(|| n.map(|x| x / len))
}
pub(super) const MAX_RECEIVERS: usize = 2;
fn plane(faces: &[Face]) -> Option<(Point, Point)> {
    let (anchor, n) = faces
        .iter()
        .find_map(|([a, b, c], _)| normal(*a, *b, *c).map(|n| (*a, n)))?;
    faces
        .iter()
        .flat_map(|(tri, _)| tri)
        .all(|&p| dot(sub(p, anchor), n).abs() < 0.001)
        .then_some((anchor, n))
}
impl Model {
    pub(super) fn planar_receiver(&self, index: usize) -> bool {
        self.parts.get(index).is_some_and(|p| {
            !p.group
                && p.surface.is_none()
                && p.start < self.end(index)
                && plane(&self.faces[p.start..self.end(index)]).is_some()
        })
    }
}
pub(super) fn controls(
    ui: &mut egui::Ui,
    reflection: &mut Option<Reflection>,
    supported: bool,
) -> bool {
    let before = *reflection;
    if supported || reflection.is_some() {
        let mut enabled = reflection.is_some();
        if ui.checkbox(&mut enabled, "Planar reflection").changed() {
            *reflection = enabled.then(Reflection::default);
        }
        if let Some(r) = reflection {
            ui.add(egui::Slider::new(&mut r.strength, 0.0..=1.0).text("Reflection"));
            ui.add(egui::Slider::new(&mut r.roughness, 0.0..=1.0).text("Reflection blur"));
            ui.small("Mirrored solid geometry, clipped by a true planar surface. Two receivers per scene; media planes are not reflected.");
        }
    }
    before != *reflection
}
fn matrix_for_view(proj: Projection) -> motion::Matrix {
    let o = proj.rotate([0.; 3]);
    motion::Matrix(std::array::from_fn(|i| {
        if i == 3 {
            o
        } else {
            let mut p = [0.; 3];
            p[i] = 1.;
            sub(proj.rotate(p), o)
        }
    }))
}
fn mirror(anchor: Point, n: Point) -> motion::Matrix {
    motion::Matrix(std::array::from_fn(|i| {
        if i < 3 {
            std::array::from_fn(|j| if i == j { 1. } else { 0. } - 2. * n[i] * n[j])
        } else {
            n.map(|x| 2. * dot(anchor, n) * x)
        }
    }))
}
/// Clip source-local triangles against the receiver's camera-space plane.
fn clip(
    tri: [Point; 3],
    transform: motion::Matrix,
    anchor: Point,
    n: Point,
    out: &mut Vec<Face>,
    rgb: [u8; 3],
) {
    let distances = tri.map(|p| dot(sub(transform.point(p), anchor), n));
    let mut polygon = [[0.; 3]; 4];
    let mut count = 0;
    for i in 0..3 {
        let j = (i + 1) % 3;
        let a = distances[i];
        let b = distances[j];
        if a >= -1e-6 {
            polygon[count] = tri[i];
            count += 1;
        }
        if (a >= -1e-6) != (b >= -1e-6) {
            let t = ((a + 1e-6) / (a - b)).clamp(0., 1.);
            polygon[count] = std::array::from_fn(|k| tri[i][k] + (tri[j][k] - tri[i][k]) * t);
            count += 1;
        }
    }
    for i in 2..count {
        out.push(([polygon[0], polygon[i - 1], polygon[i]], rgb));
    }
}
pub(super) fn apply(
    model: &Model,
    proj: Projection,
    view: &exomotion_raster::world::MeshView,
    world: &[motion::Matrix],
    hidden: &[bool],
    colors: &[Option<[u8; 3]>],
    visible: &[u16],
    targets: Option<&[u16; studio::MAX_PARTS]>,
    image: &mut egui::ColorImage,
    local: f32,
) {
    let n = view.size;
    if n == 0 || visible.len() != n * n {
        return;
    }
    let camera = matrix_for_view(proj);
    for (receiver, part) in model
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.reflection.is_some() && !p.hidden)
        .take(MAX_RECEIVERS)
    {
        let Some(settings) = part.reflection.and_then(|r| r.validate().ok()) else {
            continue;
        };
        if settings.strength <= 0.
            || !model.planar_receiver(receiver)
            || !visible.contains(&(receiver as u16))
        {
            continue;
        }
        let Some(transform) = world.get(receiver).map(|m| camera.child(*m)) else {
            continue;
        };
        let Some((a, b, c)) = model.faces[part.start..model.end(receiver)]
            .iter()
            .find_map(|([a, b, c], _)| {
                normal(*a, *b, *c).map(|_| {
                    (
                        transform.point(*a),
                        transform.point(*b),
                        transform.point(*c),
                    )
                })
            })
        else {
            continue;
        };
        let Some(mut axis) = normal(a, b, c) else {
            continue;
        };
        let eye = [
            0.,
            0.,
            if view.lens.abs() > 1e-6 {
                1. / view.lens
            } else {
                100.
            },
        ];
        if dot(sub(eye, a), axis) < 0. {
            axis = axis.map(|v| -v);
        }
        let matrix = mirror(a, axis);
        // Fixed-size reflection target, independent of the main export size.
        let side = n.min(if model.faces.len() > 100_000 {
            256
        } else {
            512
        });
        let light = matrix.vector([view.light[0], view.light[1], view.light[2]]);
        let reflected_view = exomotion_raster::world::MeshView {
            size: side,
            angles: [1., 0., 1., 0.],
            eye: [0.; 2],
            offset: view.offset,
            zoom: view.zoom,
            lens: view.lens,
            light: [light[0], light[1], light[2], view.light[3]],
        };
        let mut reflected = vec![Color32::TRANSPARENT; side * side];
        let mut z = vec![f32::NEG_INFINITY; side * side];
        let mut batch = Vec::with_capacity(2048);
        for (i, p) in model.parts.iter().enumerate() {
            if i == receiver
                || targets.is_some_and(|t| t[i] == u16::MAX)
                || hidden.get(i) == Some(&true)
                || p.hidden
                || p.group
                || p.surface.is_some()
            {
                continue;
            }
            let Some(w) = world.get(i).map(|m| camera.child(*m)) else {
                continue;
            };
            let reflected_transform = matrix.child(w);
            let tint = colors.get(i).copied().flatten().or(p.color);
            for &(tri, rgb) in &model.faces[p.start..model.end(i)] {
                clip(tri, w, a, axis, &mut batch, rgb);
                if batch.len() >= 2048 {
                    // Surface color stays object-local; mirrored light uses the
                    // actual reflected directional vector. No geometry is baked.
                    reflected_view.draw_blocks_pattern(
                        &batch,
                        None,
                        Some(reflected_transform.0),
                        tint,
                        p.material.map(|m| m.raster_at(local)),
                        i as u16,
                        &mut reflected,
                        &mut z,
                        None,
                    );
                    batch.clear();
                }
            }
            if !batch.is_empty() {
                reflected_view.draw_blocks_pattern(
                    &batch,
                    None,
                    Some(reflected_transform.0),
                    tint,
                    p.material.map(|m| m.raster_at(local)),
                    i as u16,
                    &mut reflected,
                    &mut z,
                    None,
                );
                batch.clear();
            }
        }
        let rough = (settings.roughness * 5.).round() as isize;
        for (i, p) in image.pixels_mut().iter_mut().enumerate() {
            if visible[i] != receiver as u16 || p.a() == 0 {
                continue;
            }
            let x = ((i % n) * side / n) as isize;
            let y = ((i / n) * side / n) as isize;
            let mut color = [0f32; 3];
            let mut weight = 0f32;
            let offsets = if rough == 0 {
                [(0, 0); 5]
            } else {
                [(0, 0), (-rough, 0), (rough, 0), (0, -rough), (0, rough)]
            };
            for (dx, dy) in offsets {
                let a = reflected[(y + dy).clamp(0, side as isize - 1) as usize * side
                    + (x + dx).clamp(0, side as isize - 1) as usize];
                if a.a() == 0 {
                    continue;
                }
                for k in 0..3 {
                    color[k] += a.to_array()[k] as f32;
                }
                weight += 1.;
            }
            if weight == 0. {
                continue;
            }
            let blend = settings.strength * (weight / offsets.len() as f32).sqrt();
            let [r, g, b, a] = p.to_array();
            let base = [r, g, b];
            let out: [u8; 3] = std::array::from_fn(|j| {
                ((base[j] as f32 * (1. - blend) + color[j] / weight * blend).round() as u8).min(a)
            });
            *p = Color32::from_rgba_premultiplied(out[0], out[1], out[2], a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirror_transform_and_plane_validity() {
        let m = mirror([0., 0.25, 0.], [0., 1., 0.]);
        let p = [0.2, -0.1, 0.4];
        let q = m.point(p);
        assert!((q[1] - 0.6).abs() < 1e-6);
        assert!(m.point(q).iter().zip(p).all(|(&a, b)| (a - b).abs() < 1e-6));
        let quad = [
            (
                [[-0.4, 0.25, -0.4], [0.4, 0.25, -0.4], [0.4, 0.25, 0.4]],
                [100; 3],
            ),
            (
                [[-0.4, 0.25, -0.4], [0.4, 0.25, 0.4], [-0.4, 0.25, 0.4]],
                [100; 3],
            ),
        ];
        assert!(plane(&quad).is_some());
        let mut bad = quad;
        bad[1].0[2][1] = 0.4;
        assert!(plane(&bad).is_none());
    }
    #[test]
    fn actual_planar_receiver_reflects_mesh_and_respects_depth() {
        let mut model = Model::default();
        model.parts.push(Part::new(0, "Water receiver"));
        model.faces.extend([
            (
                [
                    [-0.45, 0.22, -0.45],
                    [0.45, 0.22, -0.45],
                    [0.45, 0.22, 0.45],
                ],
                [48, 102, 125],
            ),
            (
                [
                    [-0.45, 0.22, -0.45],
                    [0.45, 0.22, 0.45],
                    [-0.45, 0.22, 0.45],
                ],
                [48, 102, 125],
            ),
        ]);
        model.parts.push(Part::new(2, "Reflectable coral object"));
        model.faces.extend([
            (
                [[-0.15, -0.4, 0.05], [0.15, -0.4, 0.05], [0.15, 0.20, 0.05]],
                [240, 60, 40],
            ),
            (
                [[-0.15, -0.4, 0.05], [0.15, 0.20, 0.05], [-0.15, 0.20, 0.05]],
                [240, 60, 40],
            ),
        ]);
        model.centers().unwrap();
        let proj = Projection::new([-38., 0., 10.], 1.);
        let before = model.raster_at(proj, 240, None, None);
        model.parts[0].reflection = Some(Reflection {
            strength: 1.,
            roughness: 0.,
        });
        let after = model.raster_at(proj, 240, None, None);
        let changed = before
            .pixels()
            .iter()
            .zip(after.pixels())
            .filter(|(a, b)| a != b && b.r() > a.r().saturating_add(10))
            .count();
        assert!(
            changed > 50,
            "reflected warm pixels on receiver = {changed}"
        );
        assert!(before
            .pixels()
            .iter()
            .zip(after.pixels())
            .all(|(a, b)| a.a() == b.a()));
    }
}
