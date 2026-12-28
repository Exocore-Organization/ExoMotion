//! Fragments are generated in layer sample coordinates so a pixel of
//! unprojected source maps to one pixel at the initial depth.
use super::*;

struct Seed(u32);
impl Seed {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    fn signed(&mut self) -> f32 {
        2. * self.next() - 1.
    }
    fn direction(&mut self) -> V {
        let z = self.signed();
        let (s, c) = (self.next() * TAU).sin_cos();
        let r = (1. - z * z).sqrt();
        [r * c, r * s, z]
    }
}
fn spin(axis: V, angle: f32) -> impl Fn(V) -> V {
    let (s, c) = angle.sin_cos();
    move |p: V| {
        let t = cross(axis, p);
        let d = dot(axis, p) * (1. - c);
        [0, 1, 2].map(|k| p[k] * c + t[k] * s + axis[k] * d)
    }
}
fn add(a: V, b: V) -> V {
    [0, 1, 2].map(|i| a[i] + b[i])
}

impl Scene<'_> {
    pub(super) fn fragments(&mut self, e: &Effect, f: f32, g: Grid) {
        let v = |k, d| fx::value(e, k, f, d);
        let mut random = Seed((v("seed", 0.).round() as u32) ^ 0x93c28e15);
        let span = self.texture.span;
        self.focal = span.max_elem() * 1.35;
        self.pos = [0., 0., self.focal];
        let (s, c) = v("light", 135.).to_radians().sin_cos();
        let shade = v("shading", 0.6);
        self.lighting.mode = 2;
        self.lighting.direction = [c, -s, -v("lightHeight", 1.)];
        self.lighting.shine = 0.;
        self.lighting.intensity = shade * v("intensity", 1.);
        self.lighting.ambient = 1. - shade;

        if fx::key(e) == "fracture3d" {
            self.fracture(e, f, g.unit, &mut random);
            return;
        }
        let shape = v("shape", 0.) as u8;
        let depth = v("depth", 1.).round().clamp(1., 16.) as usize;
        let size = v("size", 0.8);
        if size <= 0. {
            return;
        }
        // At sub-pixel spacing, merge neighboring cells before constructing
        // geometry. The work limit scales with the complexity of each piece.
        let budget = match shape {
            1 => 18000.,
            2 => 400000.,
            _ => 100000.,
        };
        let spacing = (v("spacing", 24.) * g.unit)
            .max(1.)
            .max((span.x * span.y * depth as f32 / budget).sqrt());
        let step_z = v("depthSpacing", 24.) * g.unit;
        let radius = 0.5 * size * spacing;
        let scatter = v("scatter", 0.) * g.unit;
        let tumble = v("spin", 0.).to_radians();
        let twist = v("twist", 0.).to_radians();
        let axis = (v("axis", 1.) as usize).min(2);
        let mut direction = [0.; 3];
        direction[axis] = 1.;
        let lengths = [span.x, span.y, (step_z * depth as f32).max(1.)];
        let count = (span / spacing).ceil();
        let half = (count - Vec2::splat(1.)) * 0.5;
        for z in 0..depth {
            for y in 0..count.y as u32 {
                for x in 0..count.x as u32 {
                    let xy = (vec2(x as f32, y as f32) - half) * spacing;
                    let mut center = [xy.x, xy.y, z as f32 * step_z];
                    let twist = spin(direction, twist * center[axis] / lengths[axis]);
                    let offset = random.direction().map(|x| x * scatter);
                    center = add(twist(center), offset);
                    let rot = spin(random.direction(), tumble * random.signed());
                    let turn = |d| twist(rot(d));
                    let point = |scene: &Scene, p: V, n: V, uv: Vec2| {
                        let pos = add(center, turn(p.map(|a| a * radius)));
                        scene.vertex(
                            pos,
                            turn(n),
                            Vec2::splat(0.5) + (xy + uv * (spacing * 0.5)) / span,
                        )
                    };
                    if shape == 0 || shape == 2 {
                        for k in if shape == 0 { 0..3 } else { 2..3 } {
                            let (i, j) = match k {
                                0 => (2, 1),
                                1 => (0, 2),
                                _ => (0, 1),
                            };
                            for sign in [-1., 1.] {
                                let face =
                                    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(u, v)| {
                                        let mut n = [0.; 3];
                                        n[k] = sign;
                                        let mut p = n;
                                        if shape == 2 {
                                            p[k] = 0.;
                                        }
                                        p[i] = u;
                                        p[j] = v;
                                        point(self, p, n, vec2(u, v))
                                    });
                                self.quad(face);
                                if shape == 2 {
                                    break;
                                }
                            }
                        }
                    } else {
                        let sides = (radius.sqrt() * 4.).round().clamp(8., 32.) as usize;
                        let bands = if shape == 1 { sides / 2 } else { 1 };
                        for j in 0..bands {
                            for i in 0..sides {
                                let face = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(
                                    |(u, v)| {
                                        let (s, c) = (TAU * u as f32 / sides as f32).sin_cos();
                                        let (d, r) = if shape == 1 {
                                            (PI * (v as f32 / bands as f32 - 0.5)).sin_cos()
                                        } else {
                                            (0., v as f32)
                                        };
                                        let p = [c * r, s * r, d];
                                        let n = if shape == 1 { p } else { [0., 0., -1.] };
                                        point(self, p, n, vec2(p[0], p[1]))
                                    },
                                );
                                self.quad(face);
                            }
                        }
                    }
                }
            }
        }
    }

    fn fracture(&mut self, e: &Effect, f: f32, unit: f32, rng: &mut Seed) {
        let v = |k, d| fx::value(e, k, f, d);
        let span = self.texture.span;
        let t = v("progress", 0.).clamp(0., 1.);
        let count = v("pieces", 40.).round().clamp(1., 128.) as usize;
        let impact = Vec2::from(fx::pair(e, "impact", f, [0.; 2])) * unit;
        let force = v("force", 300.) * unit * t;
        let spread = v("spread", 1.);
        let direction = v("direction", 0.).to_radians();
        let gravity = v("gravity", 100.) * unit * t * t;
        let depth = v("depthPush", 150.) * unit * t;
        let angle = v("spin", 180.).to_radians() * t;
        let thickness = v("thickness", 4.) * unit;
        let points: Vec<_> = (0..count)
            .map(|_| vec2(rng.signed(), rng.signed()) * span * 0.5)
            .collect();
        for &site in &points {
            // Clip the layer rectangle against every bisecting half-plane.
            // Adjacent cells share the same edge even when the seed changes.
            let mut polygon = vec![vec2(-1., -1.), vec2(1., -1.), vec2(1., 1.), vec2(-1., 1.)];
            for p in &mut polygon {
                *p = *p * span * 0.5;
            }
            for &other in &points {
                if other == site {
                    continue;
                }
                let mid = (site + other) * 0.5;
                let d = other - site;
                let mut prev = *polygon.last().unwrap();
                let mut dist = (prev - mid).dot(d);
                let mut clipped = Vec::with_capacity(polygon.len() + 1);
                for p in polygon {
                    let k = (p - mid).dot(d);
                    if (k > 0.) != (dist > 0.) {
                        clipped.push(prev + (p - prev) * (dist / (dist - k)));
                    }
                    if k <= 0. {
                        clipped.push(p);
                    }
                    dist = k;
                    prev = p;
                }
                polygon = clipped;
            }
            let pivot =
                polygon.iter().copied().fold(Vec2::ZERO, |a, b| a + b) / polygon.len() as f32;
            let radial = (pivot - impact).angle();
            let drift = direction + (radial + rng.signed() * 0.4) * spread;
            let movement =
                Vec2::angled(drift) * (force * (0.6 + 0.8 * rng.next())) + vec2(0., gravity);
            let shift = pivot + movement;
            let z = -depth * (0.3 + rng.next());
            let rotate = spin(rng.direction(), angle * rng.signed());
            let make = |scene: &Scene, p: Vec2, offset: f32, n: V| {
                let q = p - pivot;
                let pos = add([shift.x, shift.y, z], rotate([q.x, q.y, offset]));
                scene.vertex(pos, rotate(n), Vec2::splat(0.5) + p / span)
            };
            for i in 0..polygon.len() {
                let a = polygon[i];
                let b = polygon[(i + 1) % polygon.len()];
                for h in [0., thickness] {
                    self.triangle([pivot, a, b].map(|p| make(self, p, h, [0., 0., -1.])));
                }
                let tangent = (a - b).normalized();
                let n = [tangent.y, -tangent.x, 0.];
                self.quad(
                    [(a, 0.), (b, 0.), (b, thickness), (a, thickness)]
                        .map(|(p, d)| make(self, p, d, n)),
                );
            }
        }
        let opacity = 1. - v("fade", 1.) * t;
        if opacity < 1. {
            for b in self.out.iter_mut() {
                *b = (*b as f32 * opacity).round() as u8;
            }
        }
    }
}
