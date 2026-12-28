use super::*;

const MID: Vec2 = Vec2::splat(0.5);
fn polar(t: f32) -> Vec2 {
    let (s, c) = (TAU * t).sin_cos();
    vec2(s, -c)
}
fn axis(i: usize, v: f32) -> V {
    let mut a = [0.; 3];
    a[i] = v;
    a
}

impl Scene<'_> {
    pub(super) fn draw(&mut self, e: &Effect, f: f32) {
        let v = |k, d| fx::value(e, k, f, d);
        let size = v("size", 1.);
        let r = v("radius", 1.);
        let height = v("height", 1.);
        let dims = [v("width", 1.), height, v("depth", 1.)];
        let points = v("pointCount", 5.).round().clamp(2., 16.) as usize;
        match fx::key(e) {
            "cube" | "box" => self.block(dims),
            "pyramid" => self.pyramid(0.5 * size * v("base", 1.), 0.5 * size * height),
            "hollowbox" => self.hollow(dims, e, f),
            "cross" => {
                for i in 0..3 {
                    let mut bar = [size * v("ratio", 0.5); 3];
                    bar[i] = size;
                    self.block(bar);
                }
            }
            "cylinder" => self.pipe(r, 0., height),
            "ring" => self.pipe(r, (r - v("thickness", 0.1)).max(0.), height),
            "torus" => {
                let b = v("thickness", 1.);
                self.surface(|u, v| {
                    let p = polar(u);
                    let (s, c) = (v * TAU).sin_cos();
                    let a = r + b * c;
                    ([a * p.x, b * s, a * p.y], [c * p.x, s, c * p.y], vec2(u, v))
                });
            }
            "ellipsoid" | "spherize" => {
                let radii = [r * v("squeeze", 1.), r * v("flatten", 1.), r];
                let coverage = v("coverage", 0.5).max(0.01);
                let front = fx::key(e) == "spherize" && v("projection", 1.) < 0.5;
                self.surface(|u, v| {
                    let d = polar(u - 0.5);
                    let (s, c) = ((v - 0.5) * PI).sin_cos();
                    let n = [d.x * c, s, d.y * c];
                    let uv = if front {
                        MID + vec2(n[0], n[1]) * (0.25 / coverage)
                    } else {
                        vec2(u, v)
                    };
                    (
                        [0, 1, 2].map(|i| n[i] * radii[i]),
                        unit([0, 1, 2].map(|i| n[i] / radii[i])),
                        uv,
                    )
                });
            }
            "heart" => {
                let shape = v("shape", 1.);
                let pos = |u: f32, v: f32| {
                    let t = u * TAU;
                    let (a, b) = ((v - 0.5) * PI).sin_cos();
                    let x = t.sin().powi(3);
                    let y = (-13. * t.cos()
                        + 5. * (2. * t).cos()
                        + 2. * (3. * t).cos()
                        + (4. * t).cos()
                        - 2.)
                        / 16.;
                    [size * x * b, size * y * b, size * shape * a * 0.55]
                };
                self.surface(|u, v| {
                    let p = pos(u, v);
                    let n = unit(cross(
                        sub(pos(u + 0.001, v), pos(u - 0.001, v)),
                        sub(pos(u, v + 0.001), pos(u, v - 0.001)),
                    ));
                    (p, n, MID + vec2(p[0], p[1]) * (0.5 / size))
                });
            }
            "hexprism" => self.prism(6, r, height, 1., false),
            "triprism" => self.prism(3, r, height, 1., false),
            "starprism" => self.prism(
                points * 2,
                size,
                v("thickness", 0.2),
                v("inner", 0.45),
                false,
            ),
            "starpolyhedron" => self.prism(
                points * 2,
                size * (1. + v("pointLength", 1.)),
                height,
                1. / (1. + v("pointLength", 1.)),
                true,
            ),
            "octahedron" => self.prism(4, size, size * height, 1., true),
            "rasterextrude" => self.extrude(e, f),
            _ => unreachable!(),
        }
    }

    // A regular parameter grid keeps UV seams split at the meridians.
    fn surface(&mut self, surface: impl Fn(f32, f32) -> (V, V, Vec2)) {
        let n = self.precision;
        let mut prev = Vec::with_capacity(n + 1);
        for j in 0..=n / 2 {
            let row: Vec<_> = (0..=n)
                .map(|i| {
                    let (p, norm, uv) = surface(i as f32 / n as f32, j as f32 / (n / 2) as f32);
                    self.vertex(p, norm, uv)
                })
                .collect();
            if j > 0 {
                for i in 1..=n {
                    self.quad([prev[i - 1], prev[i], row[i], row[i - 1]]);
                }
            }
            prev = row;
        }
    }
    fn block(&mut self, d: V) {
        let radius = self.smooth.clamp(0., d[0].min(d[1]).min(d[2]));
        let steps = if radius > 0. {
            (self.precision / 5).clamp(4, 32)
        } else {
            1
        };
        for k in 0..3 {
            let (i, j) = match k {
                0 => (2, 1),
                1 => (0, 2),
                _ => (0, 1),
            };
            for sign in [-1., 1.] {
                for y in 0..steps {
                    for x in 0..steps {
                        let face =
                            [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(u, v)| {
                                let mut p = axis(k, sign * d[k]);
                                p[i] = (2. * u as f32 / steps as f32 - 1.) * d[i];
                                p[j] = (2. * v as f32 / steps as f32 - 1.) * d[j];
                                let n = if radius > 0. {
                                    let core =
                                        [0, 1, 2].map(|q| p[q].clamp(radius - d[q], d[q] - radius));
                                    let normal = unit(sub(p, core));
                                    p = [0, 1, 2].map(|q| core[q] + normal[q] * radius);
                                    normal
                                } else {
                                    axis(k, sign)
                                };
                                let scale = if self.stretch {
                                    vec2(d[i], d[j])
                                } else {
                                    Vec2::splat(d[i].min(d[j]))
                                };
                                self.vertex(p, n, MID + vec2(p[i], p[j]) * 0.5 / scale)
                            });
                        self.quad(face);
                    }
                }
            }
        }
    }
    fn pipe(&mut self, outer: f32, inner: f32, height: f32) {
        let s = (self.smooth / height.min(outer)).clamp(0., 1.);
        for i in 0..self.precision {
            // The cap and both walls must share the same meridians. A half
            // turn of phase offsets the cap by half a facet for odd counts.
            let ends = [i, i + 1].map(|k| {
                let u = k as f32 / self.precision as f32;
                let d = polar(if k == self.precision { -0.5 } else { u - 0.5 });
                (u, d)
            });
            for sign in [-1., 1.] {
                let face = [
                    (ends[0], inner),
                    (ends[0], outer),
                    (ends[1], outer),
                    (ends[1], inner),
                ]
                .map(|((_, d), r)| {
                    let n = unit([s * d.x, sign, s * d.y]);
                    self.vertex(
                        [r * d.x, height * sign, r * d.y],
                        n,
                        MID + d * (0.5 * r / outer),
                    )
                });
                self.quad(face);
            }
            for (r, sign) in [(outer, 1.), (inner, -1.)] {
                if r <= 0. {
                    continue;
                }
                let face = [(ends[0], -1.), (ends[0], 1.), (ends[1], 1.), (ends[1], -1.)].map(
                    |((u, d), y)| {
                        let n = unit([sign * d.x, s * y, sign * d.y]);
                        let repeat = if self.stretch {
                            1.
                        } else {
                            (PI * r / height).round().max(1.)
                        };
                        self.vertex(
                            [r * d.x, height * y, r * d.y],
                            n,
                            vec2(u * repeat, 0.5 + 0.5 * y),
                        )
                    },
                );
                self.quad(face);
            }
        }
    }
    fn prism(&mut self, count: usize, r: f32, h: f32, inner: f32, pointed: bool) {
        let point =
            |i: usize| polar(i as f32 / count as f32) * r * if i % 2 == 0 { 1. } else { inner };
        let smooth = (self.smooth / r).clamp(0., 1.);
        let aspect = if !self.stretch && !pointed && inner < 1. {
            Vec2::splat(self.texture.span.max_elem()) / self.texture.span
        } else {
            Vec2::splat(1.)
        };
        for i in 0..count {
            let (a, b) = (point(i), point(i + 1));
            for sign in [-1., 1.] {
                let pts = [
                    [0., 0., h * sign],
                    [a.x, a.y, if pointed { 0. } else { h * sign }],
                    [b.x, b.y, if pointed { 0. } else { h * sign }],
                ];
                let n = unit(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0]))).map(|x| x * sign);
                let tri = [0, 1, 2].map(|k| {
                    let p = pts[k];
                    let uv = if count == 4 {
                        [vec2(0.5, 0.), vec2(0., 1.), vec2(1., 1.)][k]
                    } else {
                        MID + vec2(p[0], p[1]) * aspect * (0.5 / r)
                    };
                    self.vertex(p, [0, 1, 2].map(|j| mix(n[j], unit(p)[j], smooth)), uv)
                });
                self.triangle(tri);
            }
            if !pointed {
                let d = b - a;
                let n = unit([d.y, -d.x, 0.]);
                let repeat = if self.stretch {
                    1.
                } else {
                    d.length() / (2. * h)
                };
                let face = [(a, -1., 0.), (b, -1., repeat), (b, 1., repeat), (a, 1., 0.)]
                    .map(|(q, z, u)| self.vertex([q.x, q.y, z * h], n, vec2(u, z * 0.5 + 0.5)));
                self.quad(face);
            }
        }
    }
    fn hollow(&mut self, d: V, e: &Effect, f: f32) {
        let val = |k: &str, d| fx::value(e, k, f, d);
        let thickness = val("thick", 0.05);
        let outset = val("outset", 0.);
        let steps = (self.precision / 4).max(2) * 4;
        for (name, k, sign) in [
            ("front", 2, -1.),
            ("back", 2, 1.),
            ("top", 1, -1.),
            ("bottom", 1, 1.),
            ("left", 0, -1.),
            ("right", 0, 1.),
        ] {
            let (i, j) = match k {
                0 => (2, 1),
                1 => (0, 2),
                _ => (0, 1),
            };
            let mode = val(&format!("{name}Mode"), 0.) as u8;
            if mode == 1 {
                continue;
            }
            let amount = val(&format!("{name}Amount"), 0.5);
            let distance = d[k] + outset * val(&format!("{name}Outset"), 0.5);
            let profile = |idx: usize| {
                let circle = polar(idx as f32 / steps as f32 + 0.125);
                let square = circle / circle.abs().max_elem();
                let edge = if matches!(mode, 3 | 5) {
                    circle
                } else {
                    square
                };
                match mode {
                    2 | 3 => [edge * amount, square],
                    4 | 5 => [Vec2::ZERO, edge * amount],
                    _ => [Vec2::ZERO, square],
                }
            };
            for index in 0..steps {
                let [a, b] = profile(index);
                let [c, l] = profile(index + 1);
                let make = |scene: &Scene, q: Vec2, z: f32, n: V| {
                    let mut p = axis(k, sign * (distance - z));
                    p[i] = q.x * d[i];
                    p[j] = q.y * d[j];
                    let mut normal = n;
                    normal[i] += q.x * scene.smooth;
                    normal[j] += q.y * scene.smooth;
                    let span = vec2(d[i], d[j]);
                    let uv = if scene.stretch {
                        q
                    } else {
                        q * span / span.min_elem()
                    };
                    scene.vertex(p, unit(normal), MID + uv * 0.5)
                };
                for z in [0., thickness] {
                    self.quad([a, b, l, c].map(|q| make(self, q, z, axis(k, sign))));
                }
                for (u, v) in [(a, c), (b, l)] {
                    let t = v - u;
                    let mut n = [0.; 3];
                    n[i] = t.y * d[j];
                    n[j] = -t.x * d[i];
                    self.quad(
                        [(u, 0.), (v, 0.), (v, thickness), (u, thickness)]
                            .map(|(q, z)| make(self, q, z, unit(n))),
                    );
                }
            }
        }
    }

    // Front and back keep the original alpha. Generate walls only along
    // occupied / vacant boundaries, including holes inside the silhouette.
    fn extrude(&mut self, e: &Effect, f: f32) {
        let val = |k, d| fx::value(e, k, f, d);
        let size = self.texture.span / self.texture.span.max_elem()
            * 2.
            * vec2(val("widthRatio", 1.), val("heightRatio", 1.));
        let h = val("depth", 0.1);
        let pos = |uv: Vec2, z: f32| {
            let xy = (uv - MID) * size * 2.;
            [xy.x, xy.y, z]
        };
        for z in [-h, h] {
            self.quad(
                [Vec2::ZERO, Vec2::X, Vec2::splat(1.), Vec2::Y]
                    .map(|uv| self.vertex(pos(uv, z), axis(2, z.signum()), uv)),
            );
        }
        self.side = Some([
            (
                fx::tint(e, "interiorColor", f, 0xff3366aa),
                val("interiorBlend", 0.),
            ),
            (
                fx::tint(e, "fadeColor", f, 0xffaa3366),
                val("fadeBlend", 0.),
            ),
        ]);
        let grid = self
            .texture
            .span
            .min(Vec2::splat(self.precision as f32))
            .ceil()
            .max(Vec2::splat(1.));
        let (w, hgt) = (grid.x as usize, grid.y as usize);
        let threshold = 255. * val("strength", 0.1);
        let mut solid = vec![false; (w + 2) * (hgt + 2)];
        for y in 0..hgt {
            for x in 0..w {
                let uv = (vec2(x as f32, y as f32) + MID) / grid;
                let a = self.texture.lookup(uv)[3];
                solid[(y + 1) * (w + 2) + x + 1] = a > 0. && a >= threshold;
            }
        }
        for y in 0..hgt {
            for x in 0..w {
                let index = (y + 1) * (w + 2) + x + 1;
                if !solid[index] {
                    continue;
                }
                let uv = (vec2(x as f32, y as f32) + MID) / grid;
                for (neighbor, dir) in [
                    (index - 1, -Vec2::X),
                    (index + 1, Vec2::X),
                    (index - w - 2, -Vec2::Y),
                    (index + w + 2, Vec2::Y),
                ] {
                    if solid[neighbor] {
                        continue;
                    }
                    let a = uv + (dir + dir.rot90()) * 0.5 / grid;
                    let b = uv + (dir - dir.rot90()) * 0.5 / grid;
                    let normal = [dir.x, dir.y, 0.];
                    self.quad(
                        [(a, -h), (b, -h), (b, h), (a, h)]
                            .map(|(q, z)| self.vertex(pos(q, z), normal, uv)),
                    );
                }
            }
        }
        self.side = None;
    }
}
