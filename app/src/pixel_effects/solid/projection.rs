//! Square pyramid and hinged card, using the same camera and light model as the solids.
use super::*;

fn spin(v: &mut V, i: usize, j: usize, degrees: f32) {
    let (s, c) = degrees.to_radians().sin_cos();
    (v[i], v[j]) = (c * v[i] - s * v[j], s * v[i] + c * v[j]);
}

// Use the same hinge, orientation and focal length for allocation and drawing.
// Raster coordinates must still refer to the unpadded artwork.
struct Card {
    axes: [V; 3],
    pos: V,
    pivot: V,
    focal: f32,
}
impl Card {
    fn new(e: &Effect, f: f32, span: Vec2, unit: f32) -> Self {
        let v = |k, d| fx::value(e, k, f, d);
        let angle = v("angle", 0.) + v("rotY", 0.);
        let axis = v("axis", 0.);
        let axes = [0, 1, 2].map(|i| {
            let mut a = [0.; 3];
            a[i] = 1.;
            spin(&mut a, 0, 1, -axis);
            spin(&mut a, 1, 2, v("rotX", 0.));
            spin(&mut a, 2, 0, angle);
            spin(&mut a, 0, 1, axis + v("rotZ", 0.));
            a
        });
        // At zero distance a flat, unscaled card covers its content rect exactly.
        let [x, y] = fx::pair(e, "position", f, [0.; 2]);
        let translate = vec2(x, y) * (2. * unit / span.min_elem());
        let travel = v("depthTravel", 0.) * (1. - angle.to_radians().cos()) * 0.5;
        let pos = [
            translate.x,
            translate.y,
            4. + v("zdist", 0.) + v("alZ", 0.) * 0.01 + travel,
        ];
        let focal = span.min_elem() * 2.;
        // Percent pivots refer to the centres of the first and last texels.
        let hinge = Vec2::from(fx::pair(e, "pivot", f, [0.; 2]))
            * ((span - Vec2::splat(1.)) / span.min_elem())
            * 0.01;
        let pivot = [hinge.x, hinge.y, v("pivotDepth", 0.)];
        Self {
            axes,
            pos,
            pivot,
            focal,
        }
    }
}

pub(in crate::pixel_effects) fn flip_margin(
    e: &Effect,
    f: f32,
    span: Vec2,
    unit: f32,
    canvas: Vec2,
) -> Vec2 {
    if span.min_elem() <= 0. {
        return Vec2::ZERO;
    }
    let card = Card::new(e, f, span, unit);
    let scale = fx::value(e, "scale", f, 1.);
    let perspective = 2. * fx::value(e, "perspective", f, 0.5);
    let thickness = if fx::value(e, "solid", f, 0.) >= 0.5 {
        fx::value(e, "thickness", f, 1.) * 0.1
    } else {
        0.
    };
    let half = span / span.min_elem();
    let mut extent = span * 0.5;
    let mut nearest = f32::INFINITY;
    let mut farthest = f32::NEG_INFINITY;
    for z in [0., thickness] {
        for x in [-half.x, half.x] {
            for y in [-half.y, half.y] {
                let q = rotate_axes(card.axes, sub([x, y, z], card.pivot));
                let [u, v, w] =
                    [0, 1, 2].map(|i| card.pos[i] + q[i] * scale + card.pivot[i] * scale);
                let depth = mix(card.pos[2], w, perspective);
                nearest = nearest.min(depth);
                farthest = farthest.max(depth);
                if depth >= NEAR {
                    extent = extent.max(vec2(u, v).abs() * (card.focal / depth));
                }
            }
        }
        if thickness == 0. {
            break;
        }
    }
    // A face crossing the near plane can cover the viewport even if its
    // surviving corners are small. The rasterizer clips those triangles.
    if nearest < NEAR && farthest >= NEAR {
        return canvas;
    }
    (extent - span * 0.5).min(canvas)
}

impl Texture<'_> {
    fn anchor_at_corner(&mut self) {
        let center = Vec2::splat(0.5);
        self.offset += rotate(center, self.angle) * self.repeat - center;
    }
}

impl Scene<'_> {
    pub(super) fn orient_pyramid(&mut self, e: &Effect, f: f32) {
        // Swiping the viewport edits separate Euler tracks. Compose them
        // with the animated quaternion and XYZ rotation, preserving both.
        for axis in &mut self.axes {
            for (i, j, id) in [(0, 1, "orientZ"), (1, 2, "orientX"), (2, 0, "orientY")] {
                spin(axis, i, j, fx::value(e, id, f, 0.));
            }
        }
        let legacy = fx::value(e, "precision", f, 60.);
        if legacy != 60. && self.precision == 60 {
            self.precision = legacy.clamp(10., 200.) as usize;
        }
        // Fit maps one image to the face. Tile keeps the stored UV repeat.
        // New instances include an explicit zero Squeeze, so key presence
        // alone cannot distinguish an authored override from the default.
        let mode = fx::value(e, "texMode", f, 1.);
        if mode == 0. {
            self.texture.repeat = Vec2::splat(1.);
            self.texture.offset = Vec2::ZERO;
        } else if mode == 2. && self.squeeze == 0. && !e.keyframes.contains_key("texSqueeze") {
            self.squeeze = 1.;
        }
        self.squeeze += fx::value(e, "squeeze", f, 0.);
        if mode != 0. && fx::value(e, "texAnchor", f, 0.) >= 0.5 {
            self.texture.anchor_at_corner();
        }
    }

    pub(super) fn pyramid(&mut self, r: f32, h: f32) {
        let corners = [[-r, h, -r], [r, h, -r], [r, h, r], [-r, h, r]];
        let top = [0., -h, 0.];
        let smooth = self.smooth / (self.smooth + r.min(h)).max(1.0e-6);
        let normal = |face: V, p: V| {
            let rounded = unit(p);
            [0, 1, 2].map(|j| mix(face[j], rounded[j], smooth))
        };
        for i in 0..4 {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            let n = unit(cross(sub(a, top), sub(b, top)));
            let tri = [(top, vec2(0.5, 0.)), (a, Vec2::Y), (b, Vec2::splat(1.))]
                .map(|(p, uv)| self.vertex(p, normal(n, p), uv));
            self.triangle(tri);
        }
        // Squeeze compensates for the narrowing triangles, never the square base.
        let squeeze = self.squeeze;
        self.squeeze = 0.;
        let base = corners.map(|p| {
            let uv = Vec2::splat(0.5) + vec2(p[0], p[2]) / (2. * r);
            self.vertex(p, normal([0., 1., 0.], p), uv)
        });
        self.quad(base);
        self.squeeze = squeeze;
    }

    pub(super) fn flip(&mut self, e: &Effect, f: f32, g: Grid) {
        let v = |k, d| fx::value(e, k, f, d);
        let card = Card::new(e, f, self.texture.span, g.unit);
        self.axes = card.axes;
        self.pos = card.pos;
        self.focal = card.focal;
        let half = self.texture.span / self.texture.span.min_elem();
        let pivot = card.pivot;
        let tex = &mut self.texture;
        let texture_mode = v("texMode", 0.);
        if texture_mode == 0. {
            tex.angle = 0.;
            tex.repeat = Vec2::splat(1.);
            tex.offset = Vec2::ZERO;
        } else {
            // Legacy flip offsets and crop are in tile units. Move the
            // transform origin to the corner when the anchor requests it.
            tex.offset *= 100.;
            tex.repeat /= tex.crop.max(0.05);
            // Tile preserves the tile size as the card grows. Stretch keeps
            // the same number of repeats across the entire card.
            if texture_mode == 1. {
                tex.repeat *= self.scale;
            }
            if v("texAnchor", 0.) >= 0.5 {
                tex.anchor_at_corner();
            }
        }
        tex.crop = v("crop", 1.);
        // Flip uses negative Z for its default front light.
        self.lighting.direction[2] = v("lightDepth", -100.) * 0.01;
        self.lighting.mode = if v("enableLight", 0.) >= 0.5 { 1 } else { 0 };
        let solid = v("solid", 0.) >= 0.5;
        let thickness = if solid { v("thickness", 1.) * 0.1 } else { 0. };
        let corners = [Vec2::ZERO, Vec2::X, Vec2::splat(1.), Vec2::Y];
        let vertex = |scene: &Self, uv: Vec2, z: f32, n: V| {
            let xy = (uv * 2. - Vec2::splat(1.)) * half;
            let mut vertex = scene.vertex(sub([xy.x, xy.y, z], pivot), n, uv);
            for (x, t) in vertex.p.iter_mut().zip(pivot) {
                *x += t * scene.scale;
            }
            vertex
        };
        let face = |scene: &Self, z: f32, sign: f32| {
            corners.map(|uv| vertex(scene, uv, z, [0., 0., sign]))
        };
        let front = face(self, 0., -1.);
        // Cull the far face, including for rotations about an off-center hinge.
        let [x, y, z] = front[0].p;
        let ray = [
            x * self.perspective,
            y * self.perspective,
            self.pos[2] + (z - self.pos[2]) * self.perspective,
        ];
        let facing = dot(ray, self.axes[2]);
        let tint = |id, default| Some([(fx::tint(e, id, f, default), 1.), ([0.; 4], 0.)]);
        if facing > 1e-6 {
            self.quad(front);
        } else if facing < -1e-6 {
            let back = v("back", 1.) as u8;
            if solid || back != 0 {
                if solid {
                    self.side = tint("solidColor", 0xffdd4455);
                } else if back == 2 {
                    self.side = tint("backColor", 0xffffffff);
                }
                self.quad(face(self, thickness, 1.));
            }
        }
        if thickness > 0. {
            self.side = tint("solidColor", 0xffdd4455);
            for i in 0..4 {
                let a = corners[i];
                let b = corners[(i + 1) % 4];
                let d = b - a;
                let n = [d.y, -d.x, 0.];
                let wall = [(a, 0.), (b, 0.), (b, thickness), (a, thickness)]
                    .map(|(uv, z)| vertex(self, uv, z, n));
                self.quad(wall);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::filter_chart;
    use serde_json::{json, Value};

    fn chart() -> RgbaImage {
        RgbaImage::from_fn(101, 101, |x, y| Rgba([x as u8, y as u8, 64, 192]))
    }

    fn width(img: &RgbaImage, y: u32) -> usize {
        (0..img.width()).filter(|&x| img[(x, y)][3] > 0).count()
    }

    #[test]
    fn solid_pyramid() {
        let src = chart();
        let draw = |args: Value| filter_chart("pyramid", args, &src, 0.);
        let flat = draw(json!({"position":[0,0],"shadingType":0,"perspective":0}));
        assert!(width(&flat, 35) < width(&flat, 65));
        assert!(width(&flat, 65) > 30);
        assert_eq!(width(&flat, 90), 0);
        let distant = draw(json!({"position":[0,0],"alZ":800,"perspective":0}));
        assert!(width(&distant, 50) < width(&flat, 50));
        let normals = draw(json!({"position":[0,0],"rotate":[0,45,0],"shadingType":4}));
        assert!(normals[(43, 50)][0] < normals[(57, 50)][0]);
        assert_eq!(normals[(50, 50)][3], 192);
        let depth = draw(json!({"position":[0,0],"shadingType":3}));
        let [r, g, b, a] = depth[(50, 50)].0;
        assert_eq!([r, g, a], [b, b, 192]);
        assert!(depth[(50, 65)][0] > depth[(50, 45)][0]);
        let base = draw(json!({"position":[0,0],"orient":[-0.707,0,0,0.707],"shadingType":0}));
        assert_eq!(width(&base, 35), width(&base, 65));
        assert!(width(&base, 50) > 50);
    }

    #[test]
    fn pyramid_texture_normals_and_edge_samples() {
        let src = chart();
        let draw = |args: Value| filter_chart("pyramid", args, &src, 0.);
        let flat = draw(json!({"position":[0,0],"shadingType":0,"perspective":0}));
        let squeezed =
            draw(json!({"position":[0,0],"shadingType":0,"perspective":0,"texSqueeze":1}));
        assert!(squeezed[(54, 45)][0] > flat[(54, 45)][0]);
        assert_eq!(squeezed[(54, 45)][1], flat[(54, 45)][1]);
        let sharp = draw(json!({"position":[0,0],"shadingType":4}));
        let soft = draw(json!({"position":[0,0],"shadingType":4,"smooth":1}));
        assert_eq!(sharp[(44, 60)][0], sharp[(56, 60)][0]);
        assert!(soft[(44, 60)][0] < soft[(56, 60)][0]);
        let high = draw(json!({"MAX_ITER":150,"rotate":[23,17,9]}));
        assert!(high.pixels().any(|p| p[3] > 0 && p[3] < 192));
    }

    #[test]
    fn pyramid_mapping_modes_with_materialized_defaults() {
        let src = chart();
        let face = |mode, repeats, squeeze| {
            filter_chart(
                "pyramid",
                json!({
                    "position":[0,0], "shadingType":0, "perspective":0, "texMode":mode,
                    "texRepeatX":repeats, "texSqueeze":squeeze
                }),
                &src,
                0.,
            )
        };
        let fit = face(0, 2, 0.);
        let tiled = face(1, 2, 0.);
        let stretched = face(2, 1, 0.);
        assert_eq!(fit, face(1, 1, 0.));
        assert_eq!(stretched, face(1, 1, 1.));
        assert_eq!(face(2, 1, 0.35), face(1, 1, 0.35));
        for y in [42, 50, 61] {
            assert_eq!(width(&fit, y), width(&stretched, y));
            assert!(tiled[(54, y)][0] > fit[(54, y)][0]);
            assert!(stretched[(54, y)][0] > fit[(54, y)][0]);
            assert_eq!(stretched[(54, y)][1], fit[(54, y)][1]);
        }
    }

    #[test]
    fn projected_card_expands_for_the_near_edge() {
        let mut e = Effect {
            id: "test".into(),
            effect_type: "flip".into(),
            enabled: true,
            strength: 1.,
            parameters: Default::default(),
            keyframes: Default::default(),
        };
        let span = vec2(300., 100.);
        let canvas = vec2(640., 360.);
        assert_eq!(flip_margin(&e, 0., span, 1., canvas), Vec2::ZERO);
        e.parameters.insert("rotY".into(), json!(45));
        // Near corners have depth 4 - 3 sin(45°). Project onto a 200 px lens.
        let inv = 200. / (4. - 3. * std::f32::consts::FRAC_1_SQRT_2);
        let expected = vec2(3. * std::f32::consts::FRAC_1_SQRT_2 * inv - 150., inv - 50.);
        assert!((flip_margin(&e, 0., span, 1., canvas) - expected).length() < 0.001);
        assert_eq!(flip_margin(&e, 0., vec2(800., 100.), 1., canvas), canvas);
    }

    #[test]
    fn solid_flip() {
        let src = chart();
        let draw = |args: Value| filter_chart("flip", args, &src, 0.);
        assert_eq!(draw(json!({"angle":0})), src);
        let mirrored = draw(json!({"angle":180,"back":1}));
        assert_eq!(mirrored[(11, 24)], src[(89, 24)]);
        assert_eq!(
            filter_chart(
                "com.alightcreative.effects.flip3",
                json!({"rotX":0,"rotY":180,"back":1}),
                &src,
                0.,
            ),
            mirrored
        );
        let vertical = draw(json!({"angle":180,"axis":90,"back":1}));
        assert_eq!(vertical[(11, 24)], src[(11, 76)]);
        let hinged = draw(json!({"angle":180,"pivot":[50,0],"back":1}));
        assert_eq!(hinged[(11, 24)][3], 0);
        assert_eq!(hinged[(75, 24)], src[(75, 24)]);
        let far = draw(json!({"zdist":4}));
        assert_eq!(width(&far, 50), 51);
        let edge = draw(json!({"angle":90,"solid":true,"solidColor":"#ffff0000","thickness":1}));
        assert!(width(&edge, 50) > 2);
        assert_eq!(edge[(52, 50)].0, [192, 0, 0, 192]);
        assert_eq!(width(&draw(json!({"angle":90})), 50), 0);
    }

    #[test]
    fn projection_texture_modes_and_corner_anchor() {
        let src = chart();
        let tile = filter_chart("flip", json!({"scale":2,"texMode":1}), &src, 0.);
        let stretch = filter_chart("flip", json!({"scale":2,"texMode":2}), &src, 0.);
        assert_eq!(tile[(30, 50)], src[(30, 50)]);
        assert_eq!(stretch[(30, 50)], src[(40, 50)]);
        let pyramid = |anchor| {
            filter_chart(
                "com.alightcreative.effects.pyramid",
                json!({"texAnchor":anchor,"texRepeatX":2,"position":[0,0],"shadingType":0}),
                &src,
                0.,
            )
        };
        assert_ne!(pyramid(0)[(54, 55)], pyramid(1)[(54, 55)]);
    }

    #[test]
    fn flip_light_preserves_alpha_and_tints_diffuse_and_specular() {
        let src = chart();
        let draw = |enabled| {
            filter_chart(
                "flip",
                json!({"enableLight":enabled,"lightColor":"#ff00ff00","lightDir":[0,0],"ambient":0,"shine":0.5}),
                &src,
                0.,
            )
        };
        assert_eq!(draw(false), src);
        let [r, g, b, a] = draw(true)[(50, 50)].0;
        assert_eq!([r, b, a], [0, 0, 192]);
        assert!(g > src[(50, 50)][1] && g <= a);
    }
}
