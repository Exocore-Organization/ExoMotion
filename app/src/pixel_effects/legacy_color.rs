//! ExoMotion's local image adjustments and timed effects. Every temporal
//! query is relative to the start of this layer, including shutter samples.
use super::kernels::{
    blend, bytes, color, gaussian, luminance, map_rgb, mix, ramp, rectangular, rotate, sample,
    shade_all, straight,
};
use super::{fx, stage, Effect, Grid, Layer, Rgba, RgbaImage, Stage};
use eframe::egui::{vec2, Vec2};
type C = [f32; 4];

pub(super) fn padding(e: &Effect, f: f32, unit: f32, canvas: Vec2) -> Vec2 {
    let v = |k, d| fx::value(e, k, f, d);
    let axis = || Vec2::angled(v("angle", 0.).to_radians()).abs();
    match fx::key(e) {
        "blur" => Vec2::splat(
            v("strength", 10.)
                * unit
                * if v("shape", 0.) == 2. {
                    v("iterations", 3.).sqrt()
                } else {
                    1.
                },
        ),
        "smear" => axis() * v("length", 40.) * unit,
        "deepglow" => Vec2::splat(v("blur", 60.) * unit),
        "beatglow" => Vec2::splat(v("blur", 24.) * unit),
        "dropshadow" => (vec2(v("x", 12.), v("y", 12.)).abs() + Vec2::splat(v("blur", 12.))) * unit,
        "beatrgbsplit" => axis() * v("strength", 0.03) * canvas.min_elem(),
        "beatblur" => canvas * v("strength", 0.12) * 0.5,
        _ => Vec2::ZERO,
    }
}
pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    if src.width() == 0 || src.height() == 0 {
        return src.clone();
    }
    let key = fx::key(e);
    let v = |k, d| fx::value(e, k, f, d);
    let ink = |k, d| fx::tint(e, k, f, d);
    let mut out = match key {
        "retrodither" => return dither(src, e, f, g),
        "crop" | "warmglow" => return masked(src, e, f, g),
        "dropshadow" => return shadow(src, e, f, g),
        "deepglow" | "beatglow" => return glow(src, e, f, g),
        "denoise" => return denoise(src, e, f, g),
        "blur" => return blur(src, e, f, g),
        "smear" | "beatblur" | "beatrgbsplit" => return trails(src, e, f, g),
        _ => src.clone(),
    };
    match key {
        "huesaturation" => {
            let (h, s, vib, l, style) = (
                v("hue", 60.),
                v("saturation", 1.4),
                v("vibrance", 0.),
                v("lightness", 0.),
                v("style", 0.) as u8,
            );
            shade_all(&mut out, |c| adjust(c, h, s, vib, l, style));
        }
        "hsl" => {
            // Range selects the group of controls shown in the inspector. All
            // nonzero corrections are applied together in the original hue space.
            let centers = [0., 30., 60., 120., 180., 240., 270., 300., 360.];
            let corrections = [
                "red", "orange", "yellow", "green", "cyan", "blue", "purple", "magenta",
            ]
            .map(|name| {
                ["Hue", "Saturation", "Lightness"]
                    .map(|suffix| fx::value(e, &format!("{name}{suffix}"), f, 0.) * 0.01)
            });
            let gain = v("brightness", 1.);
            let opacity = v("opacity", 1.);
            let mode = v("blend", 0.) as i32;
            shade_all(&mut out, |c| {
                let [h, s, l] = hsl(c);
                let j = centers.partition_point(|&x| x <= h).clamp(1, 8);
                let t = ramp(
                    (h - centers[j - 1]) / (centers[j] - centers[j - 1]) - 0.5,
                    1.,
                );
                let [dh, ds, dl] =
                    [0, 1, 2].map(|k| mix(corrections[j - 1][k], corrections[j % 8][k], t));
                let rgb = if s == 0. {
                    c
                } else {
                    from_hsl(c, h + dh * 60., s * (1. + ds), lightness(l, dl))
                };
                map_rgb(c, |a, i| mix(a, blend(a, rgb[i] * gain, mode), opacity))
            });
        }
        "coloradjust" => {
            let b = v("brightness", 0.);
            let k = 1. + v("contrast", 0.);
            let sat = v("saturation", 1.);
            let vib = v("vibrance", 0.);
            shade_all(&mut out, |c| {
                let lum = luminance(c);
                let s = sat + vib * (1. - hsl(c)[1]);
                map_rgb(c, |a, _| (mix(lum, a, s) - 0.5) * k + 0.5 + b)
            });
        }
        "tint" | "duotone" => {
            let duo = key == "duotone";
            let lo = ink(if duo { "color1" } else { "shadowColor" }, 0xff000000);
            let hi = ink(if duo { "color2" } else { "highlightColor" }, 0xffffffff);
            let contrast = v("contrast", 1.);
            let amount = v("amount", 1.);
            shade_all(&mut out, |c| {
                let t = ((luminance(c) - 0.5) * contrast + 0.5).clamp(0., 1.);
                map_rgb(c, |a, i| {
                    mix(a, mix(lo[i], hi[i], t), amount * mix(lo[3], hi[3], t))
                })
            });
        }
        "levels" => {
            let a = v("inBlack", 0.1);
            let span = v("inWhite", 0.85) - a;
            let lo = v("outBlack", 0.);
            let hi = v("outWhite", 1.);
            let exponent = v("gamma", 1.).max(0.01).recip();
            shade_all(&mut out, |c| {
                map_rgb(c, |x, _| {
                    let y = if span.abs() < 1e-6 {
                        ramp(x - a, 0.)
                    } else {
                        ((x - a) / span).clamp(0., 1.)
                    };
                    mix(lo, hi, y.powf(exponent))
                })
            });
        }
        "sepia" => {
            let amount = v("amount", 1.);
            let matrix = [
                [0.393, 0.769, 0.189],
                [0.349, 0.686, 0.168],
                [0.272, 0.534, 0.131],
            ];
            shade_all(&mut out, |c| {
                map_rgb(c, |a, i| {
                    mix(a, super::dot(matrix[i], [c[0], c[1], c[2]]).min(1.), amount)
                })
            });
        }
        "beatflash" | "beatpulse" => {
            let flash = key == "beatflash";
            let t = beat(e, f, g.fps) * v("strength", if flash { 0.8 } else { 1. });
            let paint = ink("color", 0xffffffff);
            let gain = t.exp2();
            shade_all(&mut out, |c| {
                map_rgb(c, |a, i| {
                    if flash {
                        mix(a, paint[i], t * paint[3])
                    } else {
                        a * gain
                    }
                })
            });
        }
        _ => unreachable!(),
    }
    out
}

fn hsl([r, g, b, _]: C) -> [f32; 3] {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let l = (hi + lo) * 0.5;
    let d = hi - lo;
    if d == 0. {
        return [0., 0., l];
    }
    let h = if hi == r {
        (g - b) / d
    } else if hi == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    [
        (60. * h).rem_euclid(360.),
        d / (1. - (2. * l - 1.).abs()).max(1e-6),
        l,
    ]
}
fn from_hsl(c: C, h: f32, s: f32, l: f32) -> C {
    let chroma = (1. - (2. * l - 1.).abs()) * s.clamp(0., 1.);
    map_rgb(c, |_, i| {
        let u = (h / 60. + [0., 4., 2.][i]).rem_euclid(6.);
        l + chroma * ((u - 3.).abs() - 1.).clamp(0., 1.) - chroma * 0.5
    })
}
fn lightness(l: f32, delta: f32) -> f32 {
    mix(l, if delta > 0. { 1. } else { 0. }, delta.abs())
}
fn adjust(c: C, angle: f32, gain: f32, vibrance: f32, light: f32, style: u8) -> C {
    let [h, s, l] = hsl(c);
    let sat = gain + vibrance * (1. - s);
    if style == 2 {
        // Video style rotates the two YIQ chrominance components at fixed Y.
        let iq = vec2(
            0.596 * c[0] - 0.274 * c[1] - 0.322 * c[2],
            0.211 * c[0] - 0.523 * c[1] + 0.312 * c[2],
        );
        let delta = rotate(iq, -angle.to_radians()) * sat - iq;
        return map_rgb(c, |v, i| {
            lightness(
                v + [
                    vec2(0.956, 0.621),
                    vec2(-0.272, -0.647),
                    vec2(-1.106, 1.703),
                ][i]
                    .dot(delta),
                light,
            )
        });
    }
    let rgb = from_hsl(c, h + angle, s * sat, lightness(l, light));
    if style != 1 {
        return rgb;
    }
    let y = lightness(luminance(c), light);
    let old = luminance(rgb);
    let scale = rgb[..3].iter().fold(1f32, |scale, &a| {
        scale.min(if a > old {
            (1. - y) / (a - old)
        } else if a < old {
            y / (old - a)
        } else {
            1.
        })
    });
    map_rgb(rgb, |a, _| y + (a - old) * scale)
}

pub(super) fn beat(e: &Effect, f: f32, fps: f32) -> f32 {
    let v = |k, d| fx::value(e, k, f, d);
    let t = f / fps.max(1.) - v("offset", 0.);
    let stride = 1usize << (v("beats", 0.).round().clamp(0., 2.) as usize);
    let age = if let Some(times) = e
        .parameters
        .get("beatMarks")
        .and_then(|p| p.as_array())
        .filter(|m| !m.is_empty())
    {
        times
            .iter()
            .step_by(stride)
            .filter_map(|x| x.as_f64())
            .map(|s| t - s as f32)
            .filter(|&a| a >= -1e-6)
            .fold(f32::INFINITY, f32::min)
    } else {
        if t < 0. {
            return 0.;
        }
        let period = 60. * stride as f32 / v("bpm", 120.).max(1.);
        (t + 1e-6).rem_euclid(period) - 1e-6
    };
    ramp(0.5 - age / v("decay", 0.4).max(0.001), 1.)
}

pub(super) fn backdrop(src: &mut RgbaImage, scene: &RgbaImage, e: &Effect, f: f32) {
    let matte = fx::key(e) == "differencematte";
    let amount = fx::value(e, "amount", f, 1.) * e.strength;
    let threshold = fx::value(e, "threshold", f, 0.1);
    let feather = fx::value(e, "feather", f, 0.05);
    for (p, q) in src.pixels_mut().zip(scene.pixels()) {
        if p[3] == 0 || q[3] == 0 {
            continue;
        }
        let (base, plate) = (straight(*p), straight(*q));
        let delta = map_rgb(base, |a, i| (plate[i] - a).abs());
        let mut next = base;
        if matte {
            let d = ((delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]) / 3.).sqrt();
            next[3] *= 1. - plate[3] * e.strength * (1. - ramp(d - threshold, feather));
        } else {
            next = map_rgb(base, |a, i| mix(a, delta[i], amount * plate[3]));
        }
        *p = color(next);
    }
}

fn masked(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let crop = fx::key(e) == "crop";
    let kind = if crop { 1 } else { v("mask", 0.) as u8 };
    let size = g.content.size();
    let (center, half) = if crop {
        let lo = vec2(v("left", 0.), v("top", 0.));
        let hi = Vec2::splat(1.) - vec2(v("right", 0.), v("bottom", 0.));
        (
            g.content.min.to_vec2() + size * (lo + hi) * 0.5,
            size * (hi - lo) * 0.5,
        )
    } else {
        (
            g.content.min.to_vec2() + size * Vec2::from(fx::pair(e, "maskCenter", f, [0.5; 2])),
            size * vec2(v("maskWidth", 0.5), v("maskHeight", 0.5)) * 0.5,
        )
    };
    let short = half.min_elem();
    if short <= 0. && kind != 0 {
        return if crop {
            RgbaImage::new(src.width(), src.height())
        } else {
            src.clone()
        };
    }
    let feather = if crop {
        v("feather", 0.) * g.unit
    } else {
        v("feather", 0.1) * short
    };
    let radius = v("radius", 0.) * short;
    let period = std::f32::consts::TAU / v("sides", 6.).round().clamp(3., 12.);
    let blurred = (!crop).then(|| gaussian(src, v("blur", 50.) * g.unit / 3.));
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let c = straight(src[(x, y)]);
        if c[3] == 0. {
            return src[(x, y)];
        }
        let p = vec2(x as f32 + 0.5, y as f32 + 0.5) - center;
        let d = match kind {
            1 => {
                let q = p.abs() - half + Vec2::splat(radius);
                radius - q.max(Vec2::ZERO).length() - q.max_elem().min(0.)
            }
            2 => (1. - (p / half).length()) * short,
            3 => {
                let q = p / half;
                let sector = (q.angle() + period * 0.5).rem_euclid(period) - period * 0.5;
                ((period * 0.5).cos() - q.length() * sector.cos()) * short
            }
            _ => f32::INFINITY,
        };
        let t = ramp(d, feather.max(1.));
        if let Some(ref blur) = blurred {
            let b = straight(blur[(x, y)]);
            color(map_rgb(c, |a, i| mix(a, a.min(b[i]), t * b[3])))
        } else {
            color([c[0], c[1], c[2], c[3] * t])
        }
    })
}

// A monotonic deque computes the maximum alpha across each row in linear
// time. Transposing at output permits the second pass to reuse the first.
fn expand(src: &RgbaImage, r: u32) -> RgbaImage {
    let mut out = RgbaImage::new(src.height(), src.width());
    let mut queue = std::collections::VecDeque::<(u32, u8)>::new();
    for y in 0..src.height() {
        queue.clear();
        let mut end = 0;
        for x in 0..src.width() {
            while queue.front().is_some_and(|&(i, _)| i < x.saturating_sub(r)) {
                queue.pop_front();
            }
            while end <= x.saturating_add(r) && end < src.width() {
                let a = src[(end, y)][3];
                while queue.back().is_some_and(|&(_, v)| v <= a) {
                    queue.pop_back();
                }
                queue.push_back((end, a));
                end += 1;
            }
            out[(y, x)] = Rgba([0, 0, 0, queue[0].1]);
        }
    }
    out
}
fn shadow(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let offset = vec2(v("x", 12.), v("y", 12.)) * g.unit;
    let radius = v("blur", 12.) * g.unit;
    let spread = (v("spread", 0.) * radius).round() as u32;
    let grown = (spread > 0).then(|| expand(&expand(src, spread), spread));
    let blur = gaussian(grown.as_ref().unwrap_or(src), (radius - spread as f32) / 3.);
    let ink = fx::tint(e, "color", f, 0xff000000);
    let opacity = v("opacity", 0.6) * ink[3];
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src[(x, y)];
        if p[3] == 255 {
            return p;
        }
        let coverage = sample(&blur, vec2(x as f32, y as f32) - offset)[3]
            * (1. - p[3] as f32 / 255.)
            * opacity;
        bytes(std::array::from_fn(|i| {
            p[i] as f32 + coverage * if i == 3 { 1. } else { ink[i] }
        }))
    })
}

fn glow(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let music = fx::key(e) == "beatglow";
    let v = |k, d| fx::value(e, k, f, d);
    let classic = !music && v("style", 1.) < 0.5;
    let gain = if music {
        beat(e, f, g.fps) * v("strength", 1.5)
    } else if classic {
        v("intensity", 1.)
    } else {
        v("exposure", 0.).exp2()
    };
    if music && gain <= 0. {
        return src.clone();
    }
    let threshold = v("threshold", 0.4);
    let knee = if music { 0. } else { v("knee", 0.3) };
    let radius = v("blur", if music { 24. } else { 60. }) * g.unit;
    let limit = v("limit", 0.) >= 0.5;
    let low = v("low", 0.5);
    let high = v("high", 1.);
    let softness = v("softness", 0.1);
    let tint = fx::tint(e, if music { "color" } else { "tint" }, f, 0xffff8a3d);
    let amount = if music {
        1.
    } else {
        v("tintAmount", 0.) * tint[3]
    };
    let angle = v("hue", 0.);
    let sat = v("saturation", 0.) + 1.;
    let vib = v("vibrance", 0.);
    let opacity = v("opacity", 1.) * gain;
    let original = v("original", 1.);
    let outside = v("outside", 1.);
    let falloff = v("falloff", 0.5);
    let emit = RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src[(x, y)];
        if p[3] == 0 {
            return p;
        }
        let c = straight(p);
        let lum = luminance(c);
        let mask = if classic {
            if limit {
                ramp(lum - low, softness) * ramp(high - lum, softness)
            } else {
                1.
            }
        } else {
            ramp(lum - threshold, knee)
        };
        let mut paint = if music {
            tint
        } else {
            adjust(c, angle, sat, vib, 0., 0)
        };
        paint[3] *= mask * if music { lum * c[3] } else { 1. };
        color(map_rgb(paint, |a, i| mix(a, tint[i], amount)))
    });
    let mut wide = gaussian(&emit, radius / 3.);
    if !music {
        let core = gaussian(&emit, radius / 12.);
        for (a, b) in wide.pixels_mut().zip(core.pixels()) {
            *a = bytes(std::array::from_fn(|i| {
                mix(a[i] as f32, b[i] as f32, falloff)
            }));
        }
    }
    for (p, src) in wide.pixels_mut().zip(src.pixels()) {
        let base = src.0.map(|a| a as f32 * original / 255.);
        let halo = p.0.map(|a| a as f32 * opacity / 255.);
        let alpha = base[3] + (1. - base[3]) * outside * halo[3].min(1.);
        *p = bytes(std::array::from_fn(|i| {
            if i == 3 {
                alpha * 255.
            } else {
                let glow = halo[i] * (base[3] + outside * (1. - base[3]));
                255. * (base[i] + (1. - base[i]) * glow)
            }
        }));
    }
    wide
}

fn blur(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let radius = v("strength", 10.) * g.unit;
    let standard = v("style", 0.) > 0.;
    if radius <= 0. {
        return src.clone();
    }
    let r = radius * if standard { 0.5 } else { 1. };
    match v("shape", 0.) as u8 {
        0 => gaussian(src, r / 3.),
        1 => rectangular(src, Vec2::splat(r)),
        _ => {
            let n = v("iterations", 3.).round().clamp(1., 20.) as usize;
            let mut out = src.clone();
            for _ in 0..n {
                out = rectangular(&out, Vec2::splat(r / (n as f32).sqrt()));
            }
            out
        }
    }
}

fn denoise(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let strength = v("strength", 0.5);
    let sigma = mix(0.35, 0.02, v("detail", 0.5));
    let radius = v("radius", 2.).round().clamp(1., 6.) as i32;
    let mut taps = Vec::new();
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let d = dx * dx + dy * dy;
            if d <= radius * radius {
                taps.push((
                    (dx as f32 * g.unit).round() as i32,
                    (dy as f32 * g.unit).round() as i32,
                    (-2. * d as f32 / (radius * radius) as f32).exp(),
                ));
            }
        }
    }
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let base = straight(src[(x, y)]);
        if base[3] == 0. {
            return Rgba([0; 4]);
        }
        let mut sum = [0.; 3];
        let mut total = 0.;
        for &(dx, dy, spatial) in &taps {
            if let Some(&p) = src.get_pixel_checked((x as i32 + dx) as u32, (y as i32 + dy) as u32)
            {
                let c = straight(p);
                let delta = [0, 1, 2].map(|i| base[i] - c[i]);
                let weight =
                    c[3] * spatial * (-super::dot(delta, delta) / (6. * sigma * sigma)).exp();
                for i in 0..3 {
                    sum[i] += c[i] * weight;
                }
                total += weight;
            }
        }
        color(map_rgb(base, |a, i| {
            mix(a, sum[i] / total.max(1e-8), strength)
        }))
    })
}

fn integrate(src: &RgbaImage, taps: &[(Vec2, Vec2, Vec2)], pivot: Vec2) -> RgbaImage {
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32) - pivot;
        let mut sum = [0.; 4];
        for &(u, v, delta) in taps {
            let pixel = sample(src, pivot + u * p.x + v * p.y + delta);
            for i in 0..4 {
                sum[i] += pixel[i];
            }
        }
        bytes(sum.map(|v| v / taps.len() as f32))
    })
}

fn trails(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let axis = Vec2::angled(v("angle", 0.).to_radians());
    let key = fx::key(e);
    let pulse = beat(e, f, g.fps);
    if key == "beatrgbsplit" {
        let delta = axis * (pulse * v("strength", 0.03) * g.canvas.min_elem());
        if delta == Vec2::ZERO {
            return src.clone();
        }
        return RgbaImage::from_fn(src.width(), src.height(), |x, y| {
            let p = vec2(x as f32, y as f32);
            let red = sample(src, p - delta);
            let green = src[(x, y)];
            let blue = sample(src, p + delta);
            bytes([
                red[0],
                green[1] as f32,
                blue[2],
                red[3].max(green[3] as f32).max(blue[3]),
            ])
        });
    }
    let zoom = key == "beatblur";
    let amount = if zoom {
        pulse * v("strength", 0.12)
    } else {
        v("length", 40.) * g.unit
    };
    if amount <= 0. {
        return src.clone();
    }
    let extent = if zoom {
        amount * g.content.size().max_elem() * 0.5
    } else {
        amount
    };
    let n = (extent.ceil() as usize).clamp(1, 63);
    let taps: Vec<_> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32 * amount;
            if zoom {
                (Vec2::X / (1. + t), Vec2::Y / (1. + t), Vec2::ZERO)
            } else {
                (Vec2::X, Vec2::Y, -axis * t)
            }
        })
        .collect();
    integrate(src, &taps, g.content.center().to_vec2() - Vec2::splat(0.5))
}

// Sample the animated pose independently at each shutter time. The image
// is already at the current pose; map each tap back to that same raster.
pub(super) fn shutter(src: &RgbaImage, layer: &Layer, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let width = fx::value(e, "shutter", f, 180.) / 360.;
    if width <= 0. {
        return src.clone();
    }
    let n = fx::value(e, "samples", f, 8.).round().clamp(2., 32.) as usize;
    let pose = |frame: f32| {
        let t = (frame / g.fps.max(1.)).clamp(0., (layer.end_sec - layer.start_sec).max(0.));
        let p = layer.pose_at(layer.start_sec + t);
        let mut offset = fx::PoseDelta::default();
        for transform in layer.effects.iter().filter(|item| {
            item.enabled && item.strength > 0. && stage(fx::key(item)) == Some(Stage::Transform)
        }) {
            offset.add(transform, t, g.fps, g.canvas / g.unit.max(1e-6));
        }
        let position = (Vec2::from(p.position) + Vec2::from(offset.position)) * g.canvas;
        let scale = (Vec2::from(p.scale) * Vec2::from(offset.scale))
            .abs()
            .max(Vec2::splat(1e-5));
        (position, scale, (p.rotation + offset.rotation).to_radians())
    };
    let (pos, size, angle) = pose(f);
    let taps: Vec<_> = (0..n)
        .map(|i| {
            let (p, s, a) = pose(f + width * ((i as f32 + 0.5) / n as f32 - 0.5));
            let map = |q: Vec2| rotate(rotate(q, -a) * size / s, angle);
            (map(Vec2::X), map(Vec2::Y), map(pos - p))
        })
        .collect();
    integrate(src, &taps, g.content.center().to_vec2() - Vec2::splat(0.5))
}

// Return forward diffusion weights. Each row starts two cells to the left
// of the current cell. Neither the center nor earlier cells receive error.
fn diffusion(pattern: usize) -> Vec<(isize, usize, f32)> {
    let (denom, rows): (f32, &[[u8; 5]]) = match pattern {
        12 => (16., &[[0, 0, 0, 7, 0], [0, 3, 5, 1, 0]]),
        13 => (8., &[[0, 0, 0, 3, 0], [0, 0, 3, 2, 0]]),
        14 => (4., &[[0, 0, 0, 2, 0], [0, 1, 1, 0, 0]]),
        15 => (16., &[[0, 0, 0, 7, 0], [1, 3, 5, 0, 0]]),
        16 => (8., &[[0, 0, 0, 4, 0], [1, 1, 2, 0, 0]]),
        17 => (48., &[[0, 0, 0, 7, 5], [3, 5, 7, 5, 3], [1, 3, 5, 3, 1]]),
        18 => (42., &[[0, 0, 0, 8, 4], [2, 4, 8, 4, 2], [1, 2, 4, 2, 1]]),
        19 => (32., &[[0, 0, 0, 8, 4], [2, 4, 8, 4, 2]]),
        20 => (32., &[[0, 0, 0, 5, 3], [2, 4, 5, 4, 2], [0, 2, 3, 2, 0]]),
        21 => (16., &[[0, 0, 0, 4, 3], [1, 2, 3, 2, 1]]),
        22 => (8., &[[0, 0, 0, 1, 1], [0, 1, 1, 1, 0], [0, 0, 1, 0, 0]]),
        _ => return Vec::new(),
    };
    let mut taps = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, &n) in row.iter().enumerate() {
            if n > 0 {
                taps.push((x as isize - 2, y, n as f32 / denom));
            }
        }
    }
    taps
}

fn screen_rank(id: usize, x: usize, y: usize) -> f32 {
    match id {
        1 => fx::noise(x as i32, y as i32, 0),
        2 => 0.25 + ((x + y) % 2) as f32 * 0.5,
        4 => ([0, 7, 3, 6, 5, 2, 4, 1, 8][(y % 3) * 3 + x % 3] as f32 + 0.5) / 9.,
        3 | 5 | 6 => {
            let bits = match id {
                3 => 1,
                5 => 2,
                _ => 3,
            };
            let mut rank = 0;
            for i in 0..bits {
                let idx = ((x >> i) & 1) + 2 * ((y >> i) & 1);
                rank = rank * 4 + [0, 2, 3, 1][idx];
            }
            (rank as f32 + 0.5) / (1 << (2 * bits)) as f32
        }
        7 | 8 => {
            let side = if id == 7 { 4 } else { 8 };
            let u = (x % side) as f32 / side as f32;
            let v = (y % side) as f32 / side as f32;
            0.5 - 0.25 * ((u * std::f32::consts::TAU).cos() + (v * std::f32::consts::TAU).cos())
        }
        9 => ((y % 4) as f32 + 0.5) / 4.,
        10 => ((x % 4) as f32 + 0.5) / 4.,
        11 => (((x + y) % 4) as f32 + 0.5) / 4.,
        _ => 0.5,
    }
}

fn dither(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let mode = v("pattern", 5.) as usize;
    let strength = v("dither", 1.);
    let alpha = v("alpha", 1.);
    let block = (v("pixel", 2.) * g.unit).round().clamp(1., 8192.) as usize;
    let inks: Vec<_> = e
        .parameters
        .get("palette")
        .and_then(|p| p.as_str())
        .unwrap_or("000000 ffffff")
        .split(|c: char| !c.is_ascii_hexdigit())
        .filter(|token| token.len() == 6)
        .filter_map(|token| u32::from_str_radix(token, 16).ok())
        .take(256)
        .map(|n| {
            let [_, r, g, b] = n.to_be_bytes();
            [r, g, b].map(|x| x as f32 / 255.)
        })
        .collect();
    if inks.is_empty() || alpha <= 0. {
        return src.clone();
    }
    let taps = diffusion(mode);
    let (width, height) = (src.width() as usize, src.height() as usize);
    let shift = |t: f32| (-t.round()).rem_euclid(block as f32) as usize;
    let (left, top) = (shift(g.content.min.x), shift(g.content.min.y));
    let nx = (width + left).div_ceil(block);
    let ny = (height + top).div_ceil(block);
    let mut errors = vec![[0.; 3]; nx * 3];
    let mut out = src.clone();
    let spacing = (inks.len() as f32).cbrt().max(2.) - 1.;
    for y in 0..ny {
        let rows =
            (y * block).saturating_sub(top) as u32..(((y + 1) * block - top).min(height)) as u32;
        for x in 0..nx {
            let cols = (x * block).saturating_sub(left) as u32
                ..(((x + 1) * block - left).min(width)) as u32;
            let mut total = [0.; 4];
            for j in rows.clone() {
                for i in cols.clone() {
                    let p = src[(i, j)];
                    for k in 0..4 {
                        total[k] += p[k] as f32;
                    }
                }
            }
            let error = std::mem::take(&mut errors[y % 3 * nx + x]);
            if total[3] == 0. {
                continue;
            }
            let bias = (screen_rank(mode, x, y) - 0.5) * strength / spacing;
            let target = [0, 1, 2].map(|k| (total[k] / total[3] + bias + error[k]).clamp(0., 1.));
            let mut best = inks[0];
            let mut score = f32::INFINITY;
            for &ink in &inks {
                let d = [0, 1, 2].map(|i| (target[i] - ink[i]).powi(2));
                let cost = super::dot(d, [0.299, 0.587, 0.114]);
                if cost < score {
                    score = cost;
                    best = ink;
                }
            }
            for &(dx, dy, weight) in &taps {
                let tx = x.wrapping_add_signed(dx);
                if tx >= nx {
                    continue;
                }
                let next = &mut errors[(y + dy) % 3 * nx + tx];
                for i in 0..3 {
                    next[i] += strength * weight * (target[i] - best[i]);
                }
            }
            for j in rows.clone() {
                for i in cols.clone() {
                    let p = &mut out[(i, j)];
                    *p = color(map_rgb(straight(*p), |a, k| mix(a, best[k], alpha)));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        export::effect_checks::filter_chart,
        state::{LayerKind, TransformKeyframe},
    };
    use eframe::egui::{Color32, Pos2, Rect};
    use serde_json::{json, Value};

    fn effect(key: &str, parameters: Value) -> Effect {
        serde_json::from_value(json!({
            "id":"test", "effect_type":key, "enabled":true, "parameters":parameters
        }))
        .unwrap()
    }

    fn grid(side: f32) -> Grid {
        let canvas = Vec2::splat(side);
        Grid {
            canvas,
            origin: Vec2::ZERO,
            unit: 1.,
            fps: 24.,
            content: Rect::from_min_size(Pos2::ZERO, canvas),
        }
    }

    fn solid(pixel: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(16, 16, Rgba(pixel))
    }

    #[test]
    fn local_huesaturation() {
        let src = solid([128, 0, 0, 128]);
        let at = |style| {
            filter_chart(
                "huesaturation",
                json!({"hue":120,"saturation":1,"style":style}),
                &src,
                0.,
            )[(0, 0)]
                .0
        };
        assert_eq!(at(0), [0, 128, 0, 128]);
        // Green needs less intensity than red at the same perceived brightness.
        let [r, g, b, a] = at(1);
        assert_eq!([r, b, a], [0, 0, 128]);
        assert_eq!(g, 65);
        let gray = filter_chart("huesaturation", json!({"style":2,"saturation":0}), &src, 0.);
        assert_eq!(gray[(0, 0)].0, [38, 38, 38, 128]);
    }

    #[test]
    fn local_hsl() {
        let mut src = solid([0, 0, 255, 255]);
        src[(0, 0)] = Rgba([255, 0, 0, 255]);
        src[(1, 0)] = Rgba([0, 200, 0, 200]);
        src[(2, 0)] = Rgba([60, 60, 60, 100]);
        let out = filter_chart(
            "hsl",
            json!({"range":3,"redHue":100,"greenSaturation":-100}),
            &src,
            0.,
        );
        assert_eq!(out[(0, 0)].0, [255, 255, 0, 255]);
        assert_eq!(out[(1, 0)].0, [100, 100, 100, 200]);
        assert_eq!(out[(2, 0)], src[(2, 0)]);
        assert_eq!(out[(3, 0)], src[(3, 0)]);
    }

    #[test]
    fn local_coloradjust() {
        let src = solid([100, 0, 0, 100]);
        let gray = filter_chart("coloradjust", json!({"saturation":0}), &src, 0.);
        assert_eq!(gray[(0, 0)].0, [30, 30, 30, 100]);
        let flat = filter_chart(
            "coloradjust",
            json!({"contrast":-1,"brightness":0.25}),
            &src,
            0.,
        );
        assert_eq!(flat[(0, 0)].0, [75, 75, 75, 100]);
    }

    #[test]
    fn local_duotone() {
        let mut src = solid([50, 50, 50, 255]);
        src[(1, 0)] = Rgba([90, 90, 90, 100]);
        let out = filter_chart(
            "duotone",
            json!({"contrast":2,"color1":"#ff0000","color2":"#00ffff"}),
            &src,
            0.,
        );
        assert_eq!(out[(0, 0)].0, [255, 0, 0, 255]);
        assert_eq!(out[(1, 0)].0, [0, 100, 100, 100]);
    }

    #[test]
    fn local_levels() {
        let src = solid([0, 75, 200, 200]);
        // The middle component lies 1/4 of the way through the input interval.
        let out = filter_chart(
            "levels",
            json!({"inBlack":0.25,"inWhite":0.75,"gamma":2,"outBlack":0.1,"outWhite":0.9}),
            &src,
            0.,
        );
        assert_eq!(out[(0, 0)].0, [20, 100, 180, 200]);
    }

    #[test]
    fn local_sepia() {
        let src = solid([0, 200, 0, 200]);
        let out = filter_chart("sepia", json!({"amount":1}), &src, 0.);
        assert_eq!(out[(0, 0)].0, [154, 137, 107, 200]);
        assert_eq!(src, filter_chart("sepia", json!({"amount":0}), &src, 0.));
    }

    #[test]
    fn local_tint() {
        let src = solid([25, 25, 25, 100]);
        let out = filter_chart(
            "tint",
            json!({"shadowColor":"#0000ff","highlightColor":"#ff0000","amount":1}),
            &src,
            0.,
        );
        assert_eq!(out[(0, 0)].0, [25, 0, 75, 100]);
    }

    #[test]
    fn local_retrodither() {
        let src = solid([50, 50, 50, 100]);
        let out = filter_chart(
            "retrodither",
            json!({"palette":"000000 ffffff","pixel":2,"pattern":2}),
            &src,
            0.,
        );
        assert_eq!(out[(0, 0)].0, [0, 0, 0, 100]);
        assert_eq!(out[(1, 1)], out[(0, 0)]);
        assert_eq!(out[(2, 0)].0, [100; 4]);
        assert_eq!(out[(0, 2)], out[(2, 0)]);
        // Floyd-Steinberg gives the next pixel enough error to cross the midpoint.
        let diffused = filter_chart(
            "retrodither",
            json!({"palette":"000000 ffffff","pixel":1,"pattern":12}),
            &solid([40, 40, 40, 100]),
            0.,
        );
        assert_eq!(diffused[(0, 0)].0, [0, 0, 0, 100]);
        assert_eq!(diffused[(1, 0)].0, [100; 4]);
        assert_eq!(diffused[(2, 0)], diffused[(0, 0)]);
    }

    #[test]
    fn local_warmglow() {
        let mut src = solid([255; 4]);
        for x in [2, 8] {
            src[(x, 8)] = Rgba([0, 0, 0, 255]);
        }
        let out = filter_chart("warmglow", json!({"blur":3,"mask":2,"feather":0}), &src, 0.);
        assert_eq!(out[(8, 8)], src[(8, 8)]);
        assert!(out[(9, 8)][0] < 255);
        assert_eq!(out[(1, 8)], src[(1, 8)]);
        assert!(out.pixels().all(|p| p[3] == 255));
    }

    #[test]
    fn local_deepglow() {
        let mut src = solid([0; 4]);
        src[(8, 8)] = Rgba([255; 4]);
        src[(3, 3)] = Rgba([40, 40, 40, 255]);
        let out = filter_chart(
            "deepglow",
            json!({"blur":3,"style":1,"threshold":0.5,"knee":0,"original":0,"falloff":0,"tint":"#ff0000","tintAmount":1}),
            &src,
            0.,
        );
        assert_eq!(out[(3, 3)].0, [0; 4]);
        let [r, g, b, a] = out[(9, 8)].0;
        assert!(a > 0 && a < out[(8, 8)][3]);
        assert_eq!([r, g, b], [a, 0, 0]);
        let inside = filter_chart("deepglow", json!({"blur":3,"outside":0}), &src, 0.);
        assert_eq!(inside[(9, 8)].0, [0; 4]);
    }

    #[test]
    fn local_dropshadow() {
        let mut src = solid([0; 4]);
        src[(4, 7)] = Rgba([0, 128, 0, 128]);
        src[(7, 5)] = Rgba([0, 0, 255, 255]);
        let out = filter_chart(
            "dropshadow",
            json!({"x":3,"y":-2,"blur":0,"opacity":0.5,"color":"#ff0000"}),
            &src,
            0.,
        );
        assert_eq!(out[(7, 5)], src[(7, 5)]);
        assert_eq!(out[(4, 7)], src[(4, 7)]);
        assert_eq!(out[(10, 3)].0, [128, 0, 0, 128]);
        assert_eq!(out[(9, 3)].0, [0; 4]);
    }

    #[test]
    fn local_beatflash() {
        let src = solid([0, 0, 120, 120]);
        let at = |f| {
            filter_chart(
                "beatflash",
                json!({"color":"#ff0000","strength":1,"beats":1,"offset":0.25,"bpm":120,"decay":0.25}),
                &src,
                f,
            )
        };
        assert_eq!(at(5.), src);
        assert_eq!(at(6.)[(0, 0)].0, [120, 0, 0, 120]);
        assert_eq!(at(9.)[(0, 0)].0, [60, 0, 60, 120]);
        assert_eq!(at(18.), src);
        assert_eq!(at(30.), at(6.));
    }

    #[test]
    fn local_beatglow() {
        let mut src = solid([0; 4]);
        src[(8, 8)] = Rgba([255; 4]);
        src[(2, 2)] = Rgba([32, 32, 32, 255]);
        let at = |f| {
            filter_chart(
                "beatglow",
                json!({"threshold":0.5,"blur":3,"color":"#00ff00","decay":0.25}),
                &src,
                f,
            )
        };
        let out = at(0.);
        let [r, g, b, a] = out[(8, 9)].0;
        assert!(a > 0);
        assert_eq!([r, g, b], [0, a, 0]);
        assert_eq!(out[(2, 2)], src[(2, 2)]);
        assert_eq!(at(6.), src);
    }

    #[test]
    fn local_beatrgbsplit() {
        let mut src = solid([0; 4]);
        src[(8, 8)] = Rgba([40, 80, 120, 160]);
        let out = filter_chart(
            "beatrgbsplit",
            json!({"strength":0.25,"angle":90}),
            &src,
            0.,
        );
        assert_eq!(out[(8, 4)].0, [0, 0, 120, 160]);
        assert_eq!(out[(8, 8)].0, [0, 80, 0, 160]);
        assert_eq!(out[(8, 12)].0, [40, 0, 0, 160]);
        assert_eq!(out[(12, 8)].0, [0; 4]);
    }

    #[test]
    fn local_beatpulse() {
        let src = solid([32, 48, 64, 128]);
        let at = |s| filter_chart("beatpulse", json!({"strength":s}), &src, 12.)[(0, 0)].0;
        assert_eq!(at(-1), [16, 24, 32, 128]);
        assert_eq!(at(1), [64, 96, 128, 128]);
        let marked = effect(
            "beatpulse",
            json!({"beatMarks":[0.25,0.75,1.5],"decay":0.1,"beats":1}),
        );
        assert_eq!(beat(&marked, 0., 24.), 0.);
        assert_eq!(beat(&marked, 6., 24.), 1.);
        assert_eq!(beat(&marked, 18., 24.), 0.);
        assert_eq!(beat(&marked, 36., 24.), 1.);
    }

    #[test]
    fn local_blur() {
        let mut src = solid([0; 4]);
        src[(8, 8)] = Rgba([225; 4]);
        let out = filter_chart("blur", json!({"shape":1,"strength":1}), &src, 0.);
        for (x, y, p) in out.enumerate_pixels() {
            let expected = if (7..=9).contains(&x) && (7..=9).contains(&y) {
                25
            } else {
                0
            };
            assert_eq!(p.0, [expected; 4]);
        }
        let smooth = filter_chart("blur", json!({"shape":0,"strength":3}), &src, 0.);
        assert!(smooth[(8, 8)][3] > smooth[(9, 8)][3] && smooth[(9, 8)][3] > smooth[(9, 9)][3]);
    }

    #[test]
    fn local_smear() {
        let mut src = solid([0; 4]);
        src[(4, 8)] = Rgba([240, 0, 0, 240]);
        let out = filter_chart("smear", json!({"length":3,"angle":0}), &src, 0.);
        assert_eq!(out[(3, 8)].0, [0; 4]);
        for x in 4..=7 {
            assert_eq!(out[(x, 8)].0, [60, 0, 0, 60]);
        }
        assert_eq!(out[(8, 8)].0, [0; 4]);
    }

    #[test]
    fn local_denoise() {
        let mut src = solid([40, 40, 40, 200]);
        for (x, _, p) in src.enumerate_pixels_mut() {
            if x >= 8 {
                *p = Rgba([180, 180, 180, 200]);
            }
        }
        src[(6, 8)] = Rgba([50, 50, 50, 200]);
        let out = filter_chart(
            "denoise",
            json!({"strength":1,"radius":2,"detail":0.5}),
            &src,
            0.,
        );
        assert!((40..50).contains(&out[(6, 8)][0]));
        assert_eq!(out[(8, 8)], src[(8, 8)]);
        assert!(out.pixels().all(|p| p[3] == 200));
    }

    #[test]
    fn local_beatblur() {
        let mut src = RgbaImage::new(33, 33);
        src[(16, 16)] = Rgba([255; 4]);
        src[(24, 16)] = Rgba([255; 4]);
        let at = |f| filter_chart("beatblur", json!({"strength":0.5,"decay":0.25}), &src, f);
        let out = at(0.);
        assert_eq!(out[(16, 16)], src[(16, 16)]);
        assert_eq!(out[(23, 16)].0, [0; 4]);
        assert!(out[(27, 16)][3] > 0);
        assert_eq!(out[(24, 18)].0, [0; 4]);
        assert_eq!(at(6.), src);
    }

    #[test]
    fn local_crop() {
        let src = solid([128, 0, 128, 128]);
        let out = filter_chart("crop", json!({"left":0.25,"bottom":0.5}), &src, 0.);
        for (x, y, p) in out.enumerate_pixels() {
            assert_eq!(
                p.0,
                if x >= 4 && y < 8 {
                    src[(x, y)].0
                } else {
                    [0; 4]
                }
            );
        }
        let soft = filter_chart(
            "crop",
            json!({"left":0.25,"feather":4,"radius":0.5}),
            &src,
            0.,
        );
        assert!(soft[(4, 0)][3] < soft[(4, 8)][3]);
        assert!((64..128).contains(&soft[(4, 8)][3]));
        assert_eq!(soft[(9, 8)], src[(9, 8)]);
    }

    #[test]
    fn local_difference() {
        let mut src = solid([100, 50, 0, 100]);
        let mut plate = solid([0, 255, 255, 255]);
        plate[(1, 0)] = Rgba([0; 4]);
        let e = effect("difference", json!({"amount":0.5}));
        super::super::background::filter(&mut src, &plate, &e, 0., grid(16.));
        assert_eq!(src[(0, 0)].0, [100, 50, 50, 100]);
        assert_eq!(src[(1, 0)].0, [100, 50, 0, 100]);
    }

    #[test]
    fn local_differencematte() {
        let mut src = solid([100, 100, 100, 200]);
        let mut plate = solid([50, 50, 50, 100]);
        plate[(0, 0)] = Rgba([128, 128, 128, 255]);
        plate[(1, 0)] = Rgba([0, 0, 0, 255]);
        let e = effect("differencematte", json!({"threshold":0.1,"feather":0.05}));
        super::super::background::filter(&mut src, &plate, &e, 0., grid(16.));
        assert_eq!(src[(0, 0)].0, [0; 4]);
        assert_eq!(src[(1, 0)].0, [100, 100, 100, 200]);
        assert_eq!(src[(2, 0)].0, [61, 61, 61, 122]);
    }

    #[test]
    fn local_shutterblur() {
        let mut layer = Layer::new(
            "moving".into(),
            LayerKind::Media,
            "",
            Color32::WHITE,
            1.,
            3.,
        );
        layer.transform_keyframes = [(1., 0.25), (1.25, 0.75)]
            .map(|(time_sec, x)| TransformKeyframe {
                channel: Default::default(),
                curve: None,
                time_sec,
                shape: String::new(),
                position: [x, 0.5],
                z: 0.,
                scale: layer.scale,
                rotation: 0.,
                orbit: [0.; 3],
                skew_x: 0.,
                skew_y: 0.,
                aspect_lock: true,
            })
            .to_vec();
        layer
            .effects
            .push(effect("shutterblur", json!({"shutter":360,"samples":4})));
        let mut src = RgbaImage::new(96, 96);
        src[(48, 48)] = Rgba([240; 4]);
        let mut out = src.clone();
        super::super::process(&mut out, &layer, 3., grid(96.));
        // A displacement of eight pixels per frame puts the four midpoint
        // samples at -3, -1, 1 and 3 pixels relative to the current pose.
        for x in 44..=52 {
            let expected = if x % 2 == 1 { 60 } else { 0 };
            assert_eq!(out[(x, 48)].0, [expected; 4]);
        }
        layer.transform_keyframes.clear();
        let mut still = src.clone();
        super::super::process(&mut still, &layer, 3., grid(96.));
        assert_eq!(still, src);
    }
}
