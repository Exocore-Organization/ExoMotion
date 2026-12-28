//! Layer-textured solids. Geometry lives in an isotropic coordinate system
//! with +Y down and +Z away from the viewer. Interpolate material coordinates
//! and normals with reciprocal depth, including at the camera's near plane.
use super::{
    dot, fx,
    kernels::{blend, bytes, mix, rotate, sample},
    unit, Effect, Grid, Rgba, RgbaImage, V,
};
use eframe::egui::{vec2, Vec2};
use std::f32::consts::{PI, TAU};

mod mesh;
mod particles;
mod projection;
pub(super) use projection::flip_margin;
const NEAR: f32 = 0.02;
mod sheet;

type Pixel = [f32; 4];

fn cross(a: V, b: V) -> V {
    [0, 1, 2].map(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j] * b[k] - a[k] * b[j]
    })
}
fn sub(a: V, b: V) -> V {
    [0, 1, 2].map(|i| a[i] - b[i])
}

fn basis(e: &Effect, f: f32) -> [V; 3] {
    let [x, y, z, w] = fx::orientation(e, "orient", f);
    let axis = [x, y, z];
    let a = fx::wheel(e, "rotate", f, [0.; 3]);
    let rotation = [(1, 2, "rotX"), (2, 0, "rotY"), (0, 1, "rotZ")];
    [0, 1, 2].map(|i| {
        let mut v = [0.; 3];
        v[i] = 1.;
        for ((j, k, id), angle) in rotation.into_iter().zip(a) {
            let (s, c) = (angle + fx::value(e, id, f, 0.)).to_radians().sin_cos();
            (v[j], v[k]) = (c * v[j] - s * v[k], s * v[j] + c * v[k]);
        }
        let t = cross(axis, v);
        let u = cross(axis, t);
        [0, 1, 2].map(|j| v[j] + 2. * (w * t[j] + u[j]))
    })
}

struct Texture<'a> {
    src: &'a RgbaImage,
    origin: Vec2,
    span: Vec2,
    repeat: Vec2,
    crop: f32,
    angle: f32,
    twirl: f32,
    offset: Vec2,
    mirror: bool,
}
impl<'a> Texture<'a> {
    fn new(src: &'a RgbaImage, e: &Effect, f: f32, g: Grid) -> Self {
        let v = |k, d| fx::value(e, k, f, d);
        let pair = |k, d| Vec2::from(fx::pair(e, k, f, [d; 2]));
        let scale = pair("texStretch", 1.) * v("texScale", 1.);
        let repeat =
            vec2(v("texRepeatX", 1.), v("texRepeatY", 1.)) / scale.max(Vec2::splat(0.0001));
        let origin = g.content.min.to_vec2();
        let span = g.content.size();
        Self {
            src,
            origin,
            span,
            repeat,
            crop: v("texCrop", 1.),
            angle: v("texAngle", 0.).to_radians(),
            twirl: v("texTwirl", 0.).to_radians(),
            offset: pair("texOffset", 0.) * 0.01,
            mirror: v("mirror", 0.) >= 0.5 || v("texMirror", 0.) >= 0.5,
        }
    }
    fn lookup(&self, uv: Vec2) -> Pixel {
        let mut p = uv - Vec2::splat(0.5);
        if self.angle != 0. || self.twirl != 0. {
            p = rotate(p, self.angle + self.twirl * p.length());
        }
        p = p * self.repeat + self.offset + Vec2::splat(0.5);
        let wrap = |t: f32| {
            if self.mirror {
                1. - (t.rem_euclid(2.) - 1.).abs()
            } else if (0.0..=1.).contains(&t) {
                t
            } else {
                t.rem_euclid(1.)
            }
        };
        let crop = |t: f32| 0.5 + (wrap(t) - 0.5) * self.crop;
        let pt = vec2(crop(p.x), crop(p.y)) * self.span;
        let half = Vec2::splat(0.5);
        sample(
            self.src,
            self.origin + pt.min(self.span - half).max(half) - half,
        )
    }
}

struct Lighting {
    mode: u8,
    direction: V,
    tint: Pixel,
    intensity: f32,
    shine: f32,
    gloss: f32,
    ambient: f32,
}
impl Lighting {
    fn new(e: &Effect, f: f32) -> Self {
        let v = |k, d| fx::value(e, k, f, d);
        let [x, y] = fx::pair(e, "lightDir", f, [75., -75.]);
        Self {
            mode: v("shadingType", 1.) as u8,
            direction: [x * 0.01, y * 0.01, -v("lightDepth", 100.) * 0.01],
            tint: fx::tint(e, "lightColor", f, 0xffffffff),
            intensity: v("lightIntensity", 1.),
            shine: v("shine", 0.8),
            gloss: v("spec", 30.).max(1.),
            ambient: v("ambient", 0.1),
        }
    }
    fn apply(&self, mut tex: Pixel, p: V, mut n: V) -> Rgba<u8> {
        if self.mode == 0 {
            return bytes(tex);
        }
        let view = unit([-p[0], -p[1], -p[2]]);
        if dot(view, n) < 0. {
            n = n.map(|x| -x);
        }
        let a = tex[3];
        if self.mode >= 3 {
            let depth = (1. - p[2] * 0.1).clamp(0., 1.);
            let normal = [0.5 + 0.5 * n[0], 0.5 - 0.5 * n[1], 0.5 - 0.5 * n[2]];
            let rgb = match self.mode {
                3 => [depth; 3],
                4 => normal,
                _ => [normal[0], normal[1], depth],
            };
            for i in 0..3 {
                tex[i] = rgb[i] * a;
            }
        } else {
            let light = if self.mode == 1 {
                unit(sub(self.direction, p.map(|x| x * 0.25)))
            } else {
                unit(self.direction)
            };
            let d = dot(n, light).max(0.);
            let half = unit(sub(light, view.map(|x| -x)));
            let spec = self.shine * dot(n, half).max(0.).powf(self.gloss) * d;
            let power = self.intensity * self.tint[3];
            for (i, c) in tex[..3].iter_mut().enumerate() {
                *c = *c * self.ambient + (*c * d + spec * a) * power * self.tint[i];
            }
        }
        bytes(tex)
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    p: V,
    n: V,
    uv: Vec2,
}
impl Vertex {
    fn lerp(self, b: Self, t: f32) -> Self {
        Self {
            p: [0, 1, 2].map(|i| mix(self.p[i], b.p[i], t)),
            n: [0, 1, 2].map(|i| mix(self.n[i], b.n[i], t)),
            uv: self.uv + (b.uv - self.uv) * t,
        }
    }
}
struct Scene<'a> {
    texture: Texture<'a>,
    lighting: Lighting,
    out: RgbaImage,
    depth: Vec<f32>,
    axes: [V; 3],
    pos: V,
    scale: f32,
    focal: f32,
    center: Vec2,
    perspective: f32,
    precision: usize,
    smooth: f32,
    stretch: bool,
    squeeze: f32,
    side: Option<[(Pixel, f32); 2]>,
}
fn rotate_axes(axes: [V; 3], x: V) -> V {
    [0, 1, 2].map(|i| axes[0][i] * x[0] + axes[1][i] * x[1] + axes[2][i] * x[2])
}
impl Scene<'_> {
    fn vertex(&self, p: V, n: V, uv: Vec2) -> Vertex {
        let q = rotate_axes(self.axes, p);
        Vertex {
            p: [0, 1, 2].map(|i| self.pos[i] + q[i] * self.scale),
            n: rotate_axes(self.axes, n),
            uv,
        }
    }
    fn quad(&mut self, [a, b, c, d]: [Vertex; 4]) {
        self.triangle([a, b, c]);
        self.triangle([a, c, d]);
    }
    fn distance(&self, v: Vertex) -> f32 {
        mix(self.pos[2], v.p[2], self.perspective)
    }
    fn triangle(&mut self, tri: [Vertex; 3]) {
        let w = tri.map(|p| self.distance(p));
        if w.iter().all(|&z| z >= NEAR) {
            self.rasterize(tri);
            return;
        }
        if w.iter().all(|&z| z < NEAR) {
            return;
        }
        let mut clipped = [tri[0]; 4];
        let mut count = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            if w[i] >= NEAR {
                clipped[count] = tri[i];
                count += 1;
            }
            if (w[i] >= NEAR) != (w[j] >= NEAR) {
                clipped[count] = tri[i].lerp(tri[j], (NEAR - w[i]) / (w[j] - w[i]));
                count += 1;
            }
        }
        for i in 2..count {
            self.rasterize([clipped[0], clipped[i - 1], clipped[i]]);
        }
    }
    fn rasterize(&mut self, tri: [Vertex; 3]) {
        let inv = tri.map(|p| 1. / self.distance(p));
        let [a, b, c] = [0, 1, 2].map(|i| {
            let [x, y, _] = tri[i].p;
            self.center + vec2(x, y) * (self.focal * inv[i])
        });
        let (w, h) = self.out.dimensions();
        let min = a.min(b).min(c).ceil();
        let max = a.max(b).max(c).floor();
        let edge = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
        let area = edge(b - a, c - a);
        if area.abs() < 1e-7 || max.x < 0. || max.y < 0. {
            return;
        }
        for y in min.y as u32..=(max.y as u32).min(h - 1) {
            for x in min.x as u32..=(max.x as u32).min(w - 1) {
                let delta = vec2(x as f32, y as f32) - a;
                let u = edge(delta, c - a) / area;
                let v = edge(b - a, delta) / area;
                if u.min(v).min(1. - u - v) < -0.00001 {
                    continue;
                }
                let weights = [(1. - u - v) * inv[0], u * inv[1], v * inv[2]];
                let sum = weights[0] + weights[1] + weights[2];
                let weight = weights.map(|k| k / sum);
                let interpolate =
                    |v: fn(Vertex) -> V| [0, 1, 2].map(|i| dot(weight, tri.map(|p| v(p)[i])));
                let p = interpolate(|v| v.p);
                let idx = (y * w + x) as usize;
                if p[2] >= self.depth[idx] {
                    continue;
                }
                let mut uv = tri[0].uv * weight[0] + tri[1].uv * weight[1] + tri[2].uv * weight[2];
                uv.x = 0.5 + (uv.x - 0.5) / (1. - self.squeeze * (1. - uv.y)).max(0.001);
                let mut pixel = self.texture.lookup(uv);
                if pixel[3] < 0.5 {
                    continue;
                }
                if let Some([(color, strength), (fade, amount)]) = self.side {
                    let a = pixel[3];
                    for i in 0..3 {
                        pixel[i] = mix(pixel[i], a * color[i], strength * color[3]);
                        pixel[i] = mix(
                            pixel[i],
                            a * fade[i],
                            amount * fade[3] * (p[2] - self.pos[2] + 0.5).clamp(0., 1.),
                        );
                    }
                }
                self.depth[idx] = p[2];
                self.out[(x, y)] = self.lighting.apply(pixel, p, unit(interpolate(|v| v.n)));
            }
        }
    }
}

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    if src.is_empty() || g.content.size().min_elem() <= 0. {
        return src.clone();
    }
    let key = fx::key(e);
    match key {
        "pagecurl" => return sheet::curl(src, e, f, g),
        "tunnel" => return sheet::tunnel(src, e, f, g),
        "fracture3d" if fx::value(e, "progress", f, 0.) <= 0. => return src.clone(),
        _ => {}
    }
    let v = |k, d| fx::value(e, k, f, d);
    let [x, y] = fx::pair(e, "position", f, [0.; 2]);
    let z = v("alZ", v("zdist", 6.) * 100.) * 0.01;
    let (w, h) = src.dimensions();
    let scale = v("scale", 1.);
    let out = RgbaImage::new(w, h);
    if scale <= 0. {
        return out;
    }
    let mut scene = Scene {
        texture: Texture::new(src, e, f, g),
        lighting: Lighting::new(e, f),
        out,
        depth: vec![f32::INFINITY; w as usize * h as usize],
        axes: basis(e, f),
        pos: [x * 0.01, y * 0.01, z],
        scale,
        focal: g.content.size().min_elem() * 0.84,
        center: g.content.center().to_vec2() - Vec2::splat(0.5),
        perspective: 2. * v("perspective", 0.5),
        precision: v("MAX_ITER", 60.).clamp(10., 800.) as usize,
        smooth: v("smooth", v("smoothing", 0.)),
        stretch: v("texStretch", 0.) >= 0.5,
        squeeze: v("texSqueeze", 0.),
        side: None,
    };
    if key == "flip" {
        scene.flip(e, f, g);
        return scene.out;
    }
    if key == "pyramid" {
        scene.orient_pyramid(e, f);
    }
    if matches!(key, "fracture3d" | "scatter3d") {
        scene.fragments(e, f, g);
        return scene.out;
    }
    // Flat faces already have exact geometry. At higher precision settings
    // resolve partial pixel coverage with a rotated sample grid. Reuse the
    // depth buffer, keeping memory independent of the number of samples.
    let offsets: &[Vec2] = match (key, scene.precision) {
        ("rasterextrude", _) | (_, 0..=79) => &[],
        (_, 80..=139) => &[vec2(-0.25, -0.25), vec2(0.25, 0.25)],
        _ => &[
            vec2(-0.375, -0.125),
            vec2(0.125, -0.375),
            vec2(0.375, 0.125),
            vec2(-0.125, 0.375),
        ],
    };
    if offsets.is_empty() {
        scene.draw(e, f);
        return scene.out;
    }
    let center = scene.center;
    let mut result = RgbaImage::new(w, h);
    for (i, &offset) in offsets.iter().enumerate() {
        scene.center = center + offset;
        scene.depth.fill(f32::INFINITY);
        scene.out.fill(0);
        scene.draw(e, f);
        for (prev, &value) in result.iter_mut().zip(scene.out.as_raw()) {
            *prev = ((*prev as usize * i + value as usize + i / 2) / (i + 1)) as u8;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::effect_checks::filter_chart;
    use serde_json::{json, Value};
    fn chart() -> RgbaImage {
        RgbaImage::from_fn(101, 101, |x, y| Rgba([x as u8 + 10, y as u8 + 10, 96, 192]))
    }
    fn run(key: &str, args: Value) -> RgbaImage {
        let src = chart();
        let img = filter_chart(key, args, &src, 0.);
        assert_ne!(img, src);
        assert!(img.pixels().any(|p| p[3] > 0));
        assert!(img.pixels().all(|p| p.0[..3].iter().all(|&c| c <= p[3])));
        img
    }
    fn width(img: &RgbaImage, y: u32) -> usize {
        img.rows()
            .nth(y as usize)
            .unwrap()
            .filter(|p| p[3] > 0)
            .count()
    }
    #[test]
    fn solid_pagecurl() {
        let src = chart();
        assert_eq!(
            filter_chart("pagecurl", json!({"progress":0.}), &src, 0.),
            src
        );
        let img = run("pagecurl", json!({}));
        assert_eq!(img[(100, 100)][3], 0);
        assert_eq!(img[(0, 0)], src[(0, 0)]);
        assert!(img.pixels().any(|p| p[3] > 192));
    }
    #[test]
    fn solid_cube() {
        let a = run("cube", json!({"position":[0,0]}));
        let b = run("cube", json!({"position":[0,0],"rotate":[0,45,0]}));
        assert!(width(&b, 50) > width(&a, 50));
    }
    #[test]
    fn solid_box() {
        let a = run(
            "box",
            json!({"position":[0,0],"depth":0.2,"rotate":[0,45,0]}),
        );
        let b = run(
            "box",
            json!({"position":[0,0],"depth":1.5,"rotate":[0,45,0]}),
        );
        assert!(width(&b, 50) > width(&a, 50));
    }
    #[test]
    fn solid_hollowbox() {
        let a = run(
            "hollowbox",
            json!({"position":[0,0],"frontMode":3,"backMode":1}),
        );
        assert_eq!(a[(50, 50)][3], 0);
        assert!(width(&a, 50) > 0);
    }
    #[test]
    fn solid_cylinder() {
        let a = run("cylinder", json!({"position":[0,0],"shadingType":4}));
        assert!(a[(60, 50)][0] > a[(50, 50)][0]);
        assert!(a[(60, 50)][2] < a[(50, 50)][2]);
    }
    #[test]
    fn cylinder_odd_facets_keep_the_front_rim_closed() {
        let img = run(
            "cylinder",
            json!({"position":[0,0],"rotate":[45,0,0],"radius":1,"height":1,
                   "scale":2,"alZ":400,"perspective":0,"MAX_ITER":11,"shadingType":3}),
        );
        // On the center ray at 45°, the front wall has local z equal
        // to the negative apothem of the eleven-sided polygon. Intersect
        // that plane and the bottom cap at the actual scale of two.
        let apothem = (std::f32::consts::PI / 11.).cos();
        let reach = 2. * std::f32::consts::SQRT_2;
        for y in 48..=51 {
            let height = (y as f32 - 50.) * 4. / (101. * 0.84);
            let depth = 4. + (-reach - height).max(-reach * apothem + height);
            let expected = (192. * (1. - depth / 10.)).round() as u8;
            let [r, g, b, a] = img[(50, y)].0;
            assert_eq!([r, g, a], [b, b, 192]);
            assert!(r.abs_diff(expected) <= 1, "depth at {y}: {r} vs {expected}");
        }
    }
    #[test]
    fn solid_ellipsoid() {
        let a = run("ellipsoid", json!({"position":[0,0],"squeeze":0.5}));
        assert!(width(&a, 50) < 50);
        assert!(a[(50, 16)][3] > 0);
    }
    #[test]
    fn solid_torus() {
        let a = run(
            "torus",
            json!({"position":[0,0],"orient":[0.707,0,0,0.707]}),
        );
        assert_eq!(a[(50, 50)][3], 0);
        assert!(a[(80, 50)][3] > 0);
    }
    #[test]
    fn solid_ring() {
        let a = run(
            "ring",
            json!({"position":[0,0],"rotate":[90,0,0],"thickness":0.2}),
        );
        let b = run(
            "ring",
            json!({"position":[0,0],"rotate":[90,0,0],"thickness":0.5}),
        );
        assert_eq!(a[(50, 50)][3], 0);
        assert!(width(&b, 50) > width(&a, 50));
    }
    #[test]
    fn solid_octahedron() {
        let a = run("octahedron", json!({"position":[0,0],"shadingType":4}));
        assert!(width(&a, 50) > width(&a, 25));
        assert_ne!(a[(40, 40)], a[(60, 40)]);
    }
    #[test]
    fn solid_hexprism() {
        let a = run("hexprism", json!({"position":[0,0]}));
        assert!(width(&a, 50) > width(&a, 20));
        assert_eq!(width(&a, 50), width(&a, 55));
    }
    #[test]
    fn solid_starprism() {
        let a = run("starprism", json!({"position":[0,0]}));
        assert!(a[(50, 20)][3] > 0);
        assert_eq!(a[(50, 75)][3], 0);
        assert!(a[(32, 75)][3] > 0);
    }
    #[test]
    fn solid_starpolyhedron() {
        let a = run("starpolyhedron", json!({"position":[0,0],"shadingType":3}));
        assert!(a[(50, 50)][0] > a[(50, 24)][0]);
    }
    #[test]
    fn solid_heart() {
        let a = run("heart", json!({"position":[0,0]}));
        assert_eq!(a[(50, 26)][3], 0);
        assert!(a[(31, 26)][3] > 0);
        assert_eq!(a[(31, 26)][3], a[(69, 26)][3]);
    }
    #[test]
    fn solid_cross() {
        let a = run("cross", json!({"position":[0,0]}));
        assert!(width(&a, 50) > width(&a, 37));
        assert_eq!(a[(37, 37)][3], 0);
    }
    #[test]
    fn solid_rasterextrude() {
        let mut src = chart();
        for (x, y, p) in src.enumerate_pixels_mut() {
            if (x as i32 - 50).pow(2) + (y as i32 - 50).pow(2) < 20 * 20 {
                *p = Rgba([0; 4]);
            }
        }
        let a = filter_chart(
            "rasterextrude",
            json!({"position":[0,0],"rotate":[0,30,0],"depth":0.3,"interiorColor":"#ffff0000","interiorBlend":1.,"shadingType":0}),
            &src,
            0.,
        );
        assert_eq!(a[(50, 50)][3], 0);
        assert!(a.pixels().any(|p| p.0 == [192, 0, 0, 192]));
    }
    #[test]
    fn solid_spherize() {
        let a = run("spherize", json!({"position":[0,0],"shadingType":0}));
        assert_eq!(a[(50, 50)], chart()[(50, 50)]);
        assert_eq!(a[(10, 10)][3], 0);
        assert!(a[(80, 50)][0] > a[(50, 50)][0]);
    }
    #[test]
    fn solid_tunnel() {
        let a = run("tunnel", json!({}));
        let b = run("tunnel", json!({"phase":0.25}));
        assert!(a[(50, 50)][2] < a[(95, 50)][2]);
        assert_ne!(a[(80, 50)], b[(80, 50)]);
    }
    #[test]
    fn solid_triprism() {
        let a = run("triprism", json!({}));
        assert!(width(&a, 55) > width(&a, 35));
        assert_eq!(width(&a, 70), 0);
    }

    #[test]
    fn solid_scatter3d() {
        let a = run(
            "scatter3d",
            json!({"shape":2,"spacing":25,"size":0.5,"depth":3,"depthSpacing":25}),
        );
        let b = run(
            "scatter3d",
            json!({"shape":2,"spacing":25,"size":0.5,"depth":1}),
        );
        assert_eq!(a[(50, 50)], b[(50, 50)]);
        assert!(a.pixels().filter(|p| p[3] > 0).count() > b.pixels().filter(|p| p[3] > 0).count());
        let c = run(
            "scatter3d",
            json!({"shape":1,"spacing":25,"size":0.5,"depth":1}),
        );
        assert!(width(&c, 54) < width(&b, 54));
    }
    #[test]
    fn solid_fracture3d() {
        let src = chart();
        assert_eq!(filter_chart("fracture3d", json!({}), &src, 0.), src);
        let moving = json!({"pieces":9,"progress":0.5,"force":15,"gravity":5,"depthPush":10});
        let a = run("fracture3d", moving.clone());
        let b = run("fracture3d", moving);
        assert_eq!(a, b);
        assert!(a.pixels().all(|p| p[3] <= 96));
        assert!(a.pixels().any(|p| p[3] == 0));
        assert!(filter_chart("fracture3d", json!({"progress":1.}), &src, 0.)
            .pixels()
            .all(|p| p[3] == 0));
    }
}
