//! Color operations for a premultiplied source. The working RGB basis here
//! matches the compositor. Spatial controls are relative to the unpadded box.
use super::kernels::{
    blend, bytes, color, gaussian, luminance, map_rgb, mix, ramp, sample, shade_all, shade_content,
    straight,
};
use super::{fx, matte, Effect, Grid, RgbaImage};
use eframe::egui::{vec2, Vec2};
type C = [f32; 4];

fn hue(h: f32) -> C {
    let t = h.rem_euclid(1.) * 6.;
    let y = 1. - (t.rem_euclid(2.) - 1.).abs();
    match t as u32 {
        0 => [1., y, 0., 1.],
        1 => [y, 1., 0., 1.],
        2 => [0., 1., y, 1.],
        3 => [0., y, 1., 1.],
        4 => [y, 0., 1., 1.],
        _ => [1., 0., y, 1.],
    }
}
fn hsv([r, g, b, a]: C) -> [f32; 7] {
    let v = r.max(g).max(b);
    let delta = v - r.min(g).min(b);
    let (h, s) = if delta <= 0. {
        (0., 0.)
    } else {
        let sector = if r == v {
            (g - b) / delta
        } else if g == v {
            2. + (b - r) / delta
        } else {
            4. + (r - g) / delta
        };
        ((sector / 6.).rem_euclid(1.), delta / v)
    };
    [h, s, v, a, luminance([r, g, b, a]), 0., 1.]
}
fn overlay(c: C, ink: C, a: f32, mode: i32) -> C {
    map_rgb(c, |v, i| mix(v, blend(v, ink[i], mode), a * ink[3]))
}
fn lerp(a: C, b: C, t: f32) -> C {
    std::array::from_fn(|i| mix(a[i], b[i], t))
}
fn palette(e: &Effect, f: f32) -> Vec<C> {
    let index = fx::value(e, "palette", f, 1.) as usize;
    let codes: &[u32] = match index {
        0 => &[0, 0x55ff55, 0xff5555, 0xffff55],
        1 => &[0, 0x55ffff, 0xff55ff, 0xffffff],
        2 => &[
            0, 0x0000aa, 0x00aa00, 0x00aaaa, 0xaa0000, 0xaa00aa, 0xaa5500, 0xaaaaaa, 0x555555,
            0x5555ff, 0x55ff55, 0x55ffff, 0xff5555, 0xff55ff, 0xffff55, 0xffffff,
        ],
        3 => &[
            0, 0x0000aa, 0x00aa00, 0x00aaaa, 0xaa0000, 0xaa00aa, 0xaaaa00, 0xaaaaaa, 0x555555,
            0x0000ff, 0x00ff00, 0x00ffff, 0xff0000, 0xff00ff, 0xffff00, 0xffffff,
        ],
        4 => &[
            0, 0x0000ff, 0x00ff00, 0x00ffff, 0xff0000, 0xff00ff, 0xffff00, 0xffffff,
        ],
        5 => &[0, 0x555555, 0xaaaaaa, 0xffffff],
        10 => &[0x0000aa, 0x55ffff, 0xff55ff, 0xffffff],
        _ => &[],
    };
    let mut ink: Vec<_> = codes
        .iter()
        .map(|code| {
            let [_, r, g, b] = code.to_be_bytes();
            [r, g, b, 255].map(|v| v as f32 / 255.)
        })
        .collect();
    if (6..=9).contains(&index) {
        for n in 1..=[3, 4, 6, 8][index - 6] {
            ink.push(fx::tint(e, &format!("color{n}"), f, 0xff000000));
        }
    }
    if fx::value(e, "shades", f, 0.) >= 0.5 {
        for n in 0..ink.len() {
            for t in [0.25, 0.5, 0.75] {
                ink.push(map_rgb(ink[n], |v, _| v * t));
            }
        }
    }
    ink
}
pub(super) fn apply(src: &mut RgbaImage, e: &Effect, f: f32, g: Grid) {
    let val = |k, d| fx::value(e, k, f, d);
    let tint = |k, d| fx::tint(e, k, f, d);
    let vec = |k| Vec2::from(fx::pair(e, k, f, [0.; 2])) * g.unit;
    let key = fx::key(e);
    let alpha = val("alpha", 1.);
    match key {
        "channelremaphsv" => {
            let [h, s, v, a] = [("hue", 0.), ("sat", 1.), ("val", 2.), ("alpha", 3.)]
                .map(|(k, d)| (val(k, d) as usize).min(6));
            shade_content(src, g, |c| {
                let values = hsv(c);
                let mut rgb = map_rgb(hue(values[h]), |x, _| mix(1., x, values[s]) * values[v]);
                rgb[3] = values[a];
                rgb
            });
        }
        "gradientoverlay" | "fourcolor" => {
            let mode = val("blendMode", 0.) as i32;
            let inks = ["color1", "color2", "color3", "color4"].map(|k| tint(k, 0xffffffff));
            let anchors = ["offset1", "offset2", "offset3", "offset4"].map(vec);
            let power = -val("blend", 1.).clamp(0.25, 2.).recip();
            let pivot = g.content.center().to_vec2() + vec("offset");
            let (s, c) = val("angle", 0.).to_radians().sin_cos();
            let axis = vec2(c, s);
            let scale = val("scale", 1.).max(0.1);
            let linear = g.content.size().dot(axis.abs()).max(1.) * scale;
            let radius = g.content.size().min_elem().max(1.) * scale * 0.5;
            let gradient = val("gradType", 0.) as u8;
            for (x, y, p) in src.enumerate_pixels_mut() {
                if p[3] == 0 {
                    continue;
                }
                let at = vec2(x as f32 + 0.5, y as f32 + 0.5) - pivot;
                let ink = if key == "fourcolor" {
                    let mut sum = 0.;
                    let mut result = [0.; 4];
                    for (pos, rgba) in anchors.iter().zip(inks) {
                        let weight = (at - *pos).length_sq().max(0.001).powf(power);
                        sum += weight;
                        for i in 0..4 {
                            result[i] += weight * rgba[i];
                        }
                    }
                    result.map(|v| v / sum.max(f32::MIN_POSITIVE))
                } else {
                    let t = match gradient {
                        1 => at.length() / radius,
                        2 => {
                            ((at.y.atan2(at.x) - s.atan2(c)) / std::f32::consts::TAU).rem_euclid(1.)
                                / scale
                        }
                        _ => 0.5 + at.dot(axis) / linear,
                    };
                    lerp(inks[0], inks[1], t.clamp(0., 1.))
                };
                *p = color(overlay(straight(*p), ink, alpha, mode));
            }
        }
        "palettemap" => {
            let colors = palette(e, f);
            shade_all(src, |c| {
                let (mut closest, mut min) = (c, f32::MAX);
                for &ink in &colors {
                    let d =
                        (c[0] - ink[0]).powi(2) + (c[1] - ink[1]).powi(2) + (c[2] - ink[2]).powi(2);
                    if d < min {
                        min = d;
                        closest = ink;
                    }
                }
                overlay(c, closest, alpha, 0)
            });
        }
        "spectralmap" => {
            let phase = val("phase", 0.);
            let sign = if val("reverse", 0.) >= 0.5 { -1. } else { 1. };
            let repeats = val("repeat", 1.) * sign;
            let width = (1. - val("squeeze", 0.)).max(0.0001);
            let adjust = 1. + val("saturation", 0.);
            let scale = val("scaleBrightness", 0.) >= 0.5;
            let anchors = ["redColor", "greenColor", "blueColor"].map(|s| tint(s, 0xffffffff));
            shade_all(src, |c| {
                let y = luminance(c);
                let u = (y * repeats + phase).rem_euclid(1.) * 3.;
                let i = (u as usize) % 3;
                let ink = lerp(
                    anchors[i],
                    anchors[(i + 1) % 3],
                    ((u.fract() - 0.5) / width + 0.5).clamp(0., 1.),
                );
                let lum = luminance(ink);
                overlay(
                    c,
                    map_rgb(ink, |v, _| mix(lum, v, adjust) * if scale { y } else { 1. }),
                    alpha,
                    0,
                )
            });
        }
        "colorbalance" => {
            let ranges = ["Low", "Mid", "High"].map(|tone| {
                ["cr", "mg", "yb"].map(|id| fx::value(e, &format!("{id}{tone}"), f, 0.) / 100.)
            });
            let preserve = val("fixLum", 1.) >= 0.5;
            shade_all(src, |c| {
                let u = luminance(c) * 2.;
                let weights = [(1. - u).max(0.), 1. - (u - 1.).abs(), (u - 1.).max(0.)];
                let next = map_rgb(c, |v, i| {
                    v + ranges[0][i] * weights[0]
                        + ranges[1][i] * weights[1]
                        + ranges[2][i] * weights[2]
                });
                if preserve {
                    matte::transfer(c, next, 1.)
                } else {
                    next
                }
            });
        }
        "colorize" | "splittone" => {
            let disc = |id, d| {
                let [h, s, v] = fx::wheel(e, id, f, d);
                (hue(h / 360.), s.clamp(0., 1.), v)
            };
            let a = disc("color", [0., 1., 0.]);
            let b = disc(
                "tint",
                if key == "colorize" {
                    [0.; 3]
                } else {
                    [60., 1., 0.]
                },
            );
            shade_all(src, |c| {
                let y = luminance(c);
                if key == "colorize" {
                    let toned = map_rgb(c, |v, _| (v + b.2).clamp(0., 1.));
                    matte::transfer(toned, b.0, b.1)
                } else {
                    let level = y.powf((-a.2).exp2());
                    let mid = (0.5 + b.2 * 0.49).clamp(0.01, 0.99);
                    let ink = lerp(a.0, b.0, (level / mid - 0.5).clamp(0., 1.));
                    let sat = mix(a.1, b.1, level);
                    matte::transfer([level, level, level, c[3]], ink, sat)
                }
            });
        }
        "colorwheels" => {
            let [lift, gamma, gain, offset] = ["lift", "gamma", "gain", "offset"].map(|k| {
                let [h, s, level] = fx::wheel(e, k, f, [0.; 3]);
                let ink = hue(h / 360.);
                let y = luminance(ink);
                ink.map(|v| (v - y) * s + level)
            });
            shade_all(src, |c| {
                map_rgb(c, |v, i| {
                    let linear = v * (1. + gain[i]) + (1. - v) * lift[i] + offset[i];
                    linear.max(0.).powf((-gamma[i]).exp2())
                })
            });
        }
        _ => unreachable!("unregistered color function"),
    }
}

pub(super) fn bloom(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let soft = key == "softglow";
    let dark = key == "darkglow";
    let v = |k, d| fx::value(e, k, f, d);
    let threshold = v("threshold", if dark { 0.3 } else { 0.7 });
    let brightness = v("brightness", 1.);
    let contrast = v("contrast", 0.2);
    let highlights = v("highlights", 0.5);
    let intensity = v("intensity", 1.);
    let ink = fx::tint(e, "color", f, 0xffff5566);
    let tint = v("blend", 0.25) * ink[3];
    let alpha = v("alpha", 0.75);
    let outside = v("outsideAlpha", 0.);
    let sigma = v("strength", 0.25).clamp(0., 2.) * g.canvas.min_elem() * 0.06;
    let halo = v("halo", 0.);
    let mut bright = src.clone();
    shade_all(&mut bright, |mut c| {
        let lum = luminance(c);
        let weight = if soft {
            mix(1., lum, highlights)
        } else if dark {
            ((threshold - lum) / threshold.max(0.001)).clamp(0., 1.)
        } else {
            ((lum - threshold) / (1. - threshold).max(0.001)).clamp(0., 1.)
        };
        c[3] *= weight;
        map_rgb(c, |x, i| {
            let base = if soft {
                ((x - 0.5) * (1. + contrast) + 0.5) * brightness
            } else {
                x
            };
            mix(base, ink[i], tint)
        })
    });
    let mut light = gaussian(&bright, sigma);
    drop(bright);
    let spread = if halo > 0. {
        Some(gaussian(&light, sigma * 2.5))
    } else {
        None
    };
    for (idx, (p, b)) in src.pixels().zip(light.pixels_mut()).enumerate() {
        if b[3] == 0 && spread.is_none() {
            *b = *p;
            continue;
        }
        let c = straight(*p);
        let blurred = straight(*b);
        let mut result = map_rgb(c, |x, i| {
            let ring = spread.as_ref().map_or(0., |s| {
                let inner = b[i] as f32;
                ((s.as_raw()[idx * 4 + i] as f32 - inner).max(0.) / 255.) * halo
            });
            if dark {
                x * (1. - (1. - blurred[i]) * blurred[3] * alpha)
            } else {
                1. - (1. - x)
                    * (1. - ((blurred[i] * blurred[3] + ring) * intensity * alpha).min(1.))
            }
        });
        if soft && outside > 0. {
            let fringe = (1. - c[3]) * blurred[3] * outside;
            let a = c[3] + fringe;
            result = map_rgb(result, |x, i| {
                (x * c[3] + blurred[i] * fringe) / a.max(1e-6)
            });
            result[3] = a;
        }
        *b = color(result);
    }
    light
}

pub(super) fn cartoon(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let ink = fx::tint(e, "outline_color", f, 0xffff0000);
    let cutoff = (101. - fx::value(e, "strength", f, 20.)) / 100.;
    let r = g.unit.round().max(1.) as i32;
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src[(x, y)];
        if p[3] == 0 {
            return p;
        }
        let c = straight(p);
        let lum = |dx: i32, dy: i32| {
            let x = (x as i32 + dx * r).clamp(0, src.width() as i32 - 1);
            let y = (y as i32 + dy * r).clamp(0, src.height() as i32 - 1);
            let neighbor = src[(x as u32, y as u32)];
            luminance(straight(neighbor)) * f32::from(neighbor[3]) / 255.
        };
        let gradient = (lum(1, 0) - lum(-1, 0)).hypot(lum(0, 1) - lum(0, -1));
        let cell = map_rgb(c, |x, _| (x * 5.).round() / 5.);
        color(overlay(cell, ink, ramp(gradient - cutoff, 0.04), 0))
    })
}

pub(super) fn fill(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let ink = fx::tint(e, "tintColor", f, 0xffff5566);
    let edge = fx::tint(e, "edgeColor", f, 0xff000000);
    let tint = v("tintStrength", 0.);
    let edge_strength = v("edgeStrength", 0.);
    let sat = 1. + v("saturation", 0.);
    let gamma = v("gamma", 1.).max(0.01).recip();
    let alpha = v("alpha", 1.);
    let fg_alpha = v("fgAlpha", 1.);
    let lift = v("brightness", 0.);
    let lines = v("scanLines", 0.);
    let count = v("scanLineCount", 720.);
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let half = g.content.size() * 0.5;
    let pivot = g.canvas * 0.5 - g.origin - Vec2::splat(0.5);
    let fg = Vec2::from(fx::pair(e, "fgOffset", f, [0.; 2])) * g.unit;
    let bg = Vec2::from(fx::pair(e, "bgOffset", f, [0.; 2])) * g.unit;
    let front_scale = v("fgScale", 1.).max(0.01);
    let back_scale =
        (g.canvas / g.content.size().max(Vec2::splat(1.))).max_elem() * v("bgScale", 1.).max(0.01);
    let backdrop = RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let q = (vec2(x as f32, y as f32) - pivot - bg) / back_scale;
        bytes(sample(src, center + q))
    });
    let mut out = gaussian(&backdrop, v("strength", 0.3) * g.canvas.min_elem() * 0.06);
    drop(backdrop);
    let feather = v("feather", 0.05) * half.min_elem();
    for (x, y, b) in out.enumerate_pixels_mut() {
        let p = vec2(x as f32, y as f32);
        let q = (p - center - fg) / front_scale;
        let mut front = sample(src, center + q);
        let dist = (half - q.abs()).min_elem();
        let weight = fg_alpha * ramp(dist - feather * 0.5, feather);
        front = front.map(|x| x * weight);
        let screen = (p + g.origin + Vec2::splat(0.5)) / g.canvas;
        let mut back = straight(*b);
        let y = luminance(back);
        let scan = 1. - lines * (0.5 + 0.5 * (screen.y * count * std::f32::consts::TAU).cos());
        back = map_rgb(back, |x, _| {
            (mix(y, x, sat) + lift).max(0.).powf(gamma) * scan
        });
        back = overlay(back, ink, tint, 0);
        back = overlay(
            back,
            edge,
            edge_strength * (2. * screen - Vec2::splat(1.)).length_sq().min(1.),
            0,
        );
        back[3] *= alpha;
        let rgb = color(back);
        *b = bytes(std::array::from_fn(|j| {
            front[j] + rgb[j] as f32 * (1. - front[3] / 255.)
        }));
    }
    out
}
