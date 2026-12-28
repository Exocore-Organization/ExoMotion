//! Pixel coordinates refer to sample centers. The compositor stores premultiplied
//! sRGB. Unassociate for color decisions and premultiply exactly once on output.
use super::*;
use egui::{vec2, Vec2};
type C = [f32; 4];
pub(super) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub(super) fn ramp(x: f32, width: f32) -> f32 {
    if width <= 0. {
        return if x >= 0. { 1. } else { 0. };
    }
    let t = (0.5 + x / width).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub(super) fn luminance(c: C) -> f32 {
    c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
}
pub(super) fn color(c: C) -> Rgba<u8> {
    let a = c[3].clamp(0., 1.);
    Rgba([c[0], c[1], c[2], 1.].map(|v| (v.clamp(0., 1.) * a * 255.).round() as u8))
}
pub(super) fn straight(p: Rgba<u8>) -> C {
    let [r, g, b, a] = p.0.map(f32::from);
    if a == 0. {
        [0.; 4]
    } else {
        [r / a, g / a, b / a, a / 255.]
    }
}
pub(super) fn shade_all(src: &mut RgbaImage, op: impl Fn(C) -> C) {
    for pixel in src.pixels_mut() {
        if pixel[3] != 0 {
            *pixel = color(op(straight(*pixel)));
        }
    }
}
// Remapping alpha can make transparent input visible. The transparent
// sample guard must not turn that into a rectangle around the padded image.
pub(super) fn shade_content(src: &mut RgbaImage, grid: Grid, op: impl Fn(C) -> C) {
    for (x, y, pixel) in src.enumerate_pixels_mut() {
        if pixel[3] != 0
            || grid
                .content
                .contains(egui::pos2(x as f32 + 0.5, y as f32 + 0.5))
        {
            *pixel = color(op(straight(*pixel)));
        }
    }
}
pub(super) fn map_rgb(mut c: C, op: impl Fn(f32, usize) -> f32) -> C {
    for (i, v) in c[..3].iter_mut().enumerate() {
        *v = op(*v, i);
    }
    c
}
pub(super) fn blend(x: f32, y: f32, mode: i32) -> f32 {
    match mode {
        1 => x * y,
        2 => 1. - (1. - x) * (1. - y),
        _ => y,
    }
}
fn kelvin(t: f32) -> V {
    let t = t.clamp(1., 40.) * 10.;
    let r = if t <= 66. {
        255.
    } else {
        329.69873 * (t - 60.).powf(-0.133205)
    };
    let g = if t <= 66. {
        99.4708 * t.ln() - 161.11957
    } else {
        288.12216 * (t - 60.).powf(-0.075515)
    };
    let b = if t >= 66. {
        255.
    } else if t <= 19. {
        0.
    } else {
        138.51773 * (t - 10.).ln() - 305.0448
    };
    [r, g, b].map(|v| v.clamp(0., 255.) / 255.)
}
pub(super) fn in_place(src: &mut RgbaImage, e: &Effect, frame: f32, g: Grid) -> bool {
    let k = fx::key(e);
    let v = |id, d| fx::value(e, id, frame, d);
    let flag = |id| v(id, 0.) >= 0.5;
    let pair = |id, d| Vec2::from(fx::pair(e, id, frame, [d; 2]));
    let tint = |id, d| fx::tint(e, id, frame, d);
    match k {
        "vignette" | "lumastamp" | "advancedchromakey" | "solidmatte" | "mattechoker"
        | "spillclean" => super::matte::apply(src, e, frame, g),
        "gradientoverlay" | "fourcolor" | "colorbalance" | "spectralmap" | "palettemap"
        | "colorize" | "colorwheels" | "splittone" | "channelremaphsv" => {
            super::grading::apply(src, e, frame, g)
        }
        "exposure" | "rgbgamma" => {
            let gain = v("exposure", v("stops", 0.)).clamp(-4., 4.).exp2();
            let gamma = ["redGamma", "greenGamma", "blueGamma"]
                .map(|id| 1. / v(id, v("gamma", 1.)).clamp(0.01, 10.));
            let offset = v("offset", 0.);
            if gain == 1. && offset == 0. && gamma == [1.; 3] {
                return true;
            }
            let lut = gamma.map(|p| {
                std::array::from_fn::<_, 256, _>(|i| {
                    ((i as f32 / 255. + offset).max(0.).powf(p) * gain * 255.).round() as u8
                })
            });
            for pix in src.pixels_mut() {
                if pix[3] == 255 {
                    for i in 0..3 {
                        pix[i] = lut[i][pix[i] as usize];
                    }
                } else if pix[3] != 0 {
                    *pix = color(map_rgb(straight(*pix), |v, i| {
                        (v + offset).max(0.).powf(gamma[i]) * gain
                    }));
                }
            }
        }
        "brightnesscontrast" => {
            let b = v("brightness", 0.1);
            let contrast = v("contrast", 0.3);
            let keep = flag("style");
            exomotion_raster::filters::contrast(src, b, contrast, keep);
        }
        "invert" => {
            let amount = v("amount", 1.);
            let channels = ["red", "green", "blue"].map(|id| v(id, 1.) * amount);
            let alpha = flag("invert_alpha");
            shade_content(src, g, |mut c| {
                if alpha {
                    c[3] = 1. - c[3];
                }
                map_rgb(c, |x, i| mix(x, 1. - x, channels[i]))
            });
        }
        "threshold" => {
            let cut = v("threshold", 0.4);
            let width = v("feather", 0.);
            let invert = flag("invert");
            let mode = v("blendMode", 0.) as i32;
            shade_all(src, |c| {
                let y = ramp(luminance(c) - cut, width);
                map_rgb(c, |x, _| blend(x, if invert { 1. - y } else { y }, mode))
            });
        }
        "posterize" => {
            let n = v("levels", 10.).max(1.);
            let off = v("offset", 0.)
                + if flag("style") {
                    0.0075 * n + 0.057
                } else {
                    0.
                };
            shade_all(src, |c| {
                map_rgb(c, |x, _| ((x * n + off).floor() - off) / n)
            });
        }
        "saturationvibrance" => {
            let sat = v("saturation", 0.) + 1.;
            let vib = v("vibrance", 1.) - 1.;
            shade_all(src, |c| {
                let l = luminance(c);
                let chroma = (c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])).clamp(0., 1.);
                map_rgb(c, |x, _| l + (x - l) * sat * (1. + vib * (1. - chroma)))
            });
        }
        "hueshift" => {
            let (s, b) = (-v("hue", 0.)).to_radians().sin_cos();
            shade_all(src, |c| {
                let y = luminance(c);
                let u = (c[2] - y) / 2.03211;
                let w = (c[0] - y) / 1.13983;
                let red = y + 1.13983 * (s * u + b * w);
                let blue = y + 2.03211 * (b * u - s * w);
                [red, (y - 0.299 * red - 0.114 * blue) / 0.587, blue, c[3]]
            });
        }
        "highlightshadow" => {
            let hi = v("highlights", 1.) - 1.;
            let lo = v("shadows", 1.) - 1.;
            shade_all(src, |c| {
                let gain = mix(lo, hi, luminance(c));
                map_rgb(c, |x, _| x + gain * x * (1. - x))
            });
        }
        "temperature" => {
            let white = kelvin(6.5);
            let target = kelvin(v("temperature", 6.5));
            let t = v("strength", 1.);
            shade_all(src, |c| {
                map_rgb(c, |x, i| x * mix(1., target[i] / white[i], t))
            });
        }
        "gradientmap" => {
            let a = tint("color1", 0xffee5533);
            let b = tint("color2", 0xffffee88);
            shade_all(src, |c| {
                let y = luminance(c);
                map_rgb(c, |_, i| mix(a[i], b[i], y))
            });
        }
        "solid" => {
            let a = tint("color", 0xff2d1ef6);
            let t = v("alpha", 1.) * a[3];
            let mode = v("blendMode", 0.) as i32;
            shade_all(src, |c| map_rgb(c, |x, i| mix(x, blend(x, a[i], mode), t)));
        }
        "channelremap" => {
            let mut route = [0; 4];
            for (i, id) in ["red", "green", "blue", "alpha"].iter().enumerate() {
                route[i] = v(id, i as f32).clamp(0., 6.) as usize;
            }
            shade_content(src, g, |c| {
                let values = [c[0], c[1], c[2], c[3], luminance(c), 0., 1.];
                route.map(|i| values[i])
            });
        }
        "lumakey" | "chromakey" => {
            let lo = v("lowThreshold", 0.);
            let hi = v("highThreshold", 1.);
            let width = v("feather", 0.05);
            let invert = flag("invert");
            let weighted = v("weighted", 1.) > 0.;
            let key = tint("keyColor", 0xff00ff00);
            let cut = v("threshold", 0.1);
            let clean = flag("defringe");
            shade_all(src, |mut c| {
                let mask = if k == "lumakey" {
                    let y = if weighted {
                        luminance(c)
                    } else {
                        (c[0] + c[1] + c[2]) / 3.
                    };
                    ramp(y - lo + width * 0.5, width) * ramp(hi - y + width * 0.5, width)
                } else {
                    let d = (0..3).map(|i| (c[i] - key[i]).powi(2)).sum::<f32>().sqrt();
                    let m = ramp(d - cut - width * 0.5, width);
                    if clean && m > 0. && m < 1. {
                        c = map_rgb(c, |x, i| (x - (1. - m) * key[i]) / m);
                    }
                    m
                };
                c[3] *= if invert { 1. - mask } else { mask };
                c
            });
        }
        "checker" | "wipe" | "radialwipe" | "dissolve" | "blockdissolve" => {
            let (sn, cs) = v("angle", 0.).to_radians().sin_cos();
            let start = v("start", 0.);
            let end = v("end", 1.);
            let fade = v("fade", 0.);
            let feather = v("feather", 0.) * g.unit;
            let alpha = v("amount", 0.75);
            let seed = v("seed", 0.).to_bits();
            let stretch = pair("stretch", 1.).max(Vec2::splat(0.01));
            let offset = pair("offset", 0.) * g.unit;
            let tile = stretch * (v("size", 10.) * g.unit).max(0.01);
            let center = g.content.center().to_vec2() + pair("centerPoint", 0.) * g.unit;
            let angle = v("offset", 0.).to_radians();
            let sweep = v("progress", 45.) / 360.;
            let count = v("repeatCount", 1.).round();
            let direction = v("direction", 0.) as i32;
            let shape = if flag("screenSpace") {
                egui::Rect::from_min_size((-g.origin).to_pos2(), g.canvas)
            } else {
                g.content
            };
            let pattern_origin = shape.center().to_vec2() + pair("position", 0.) * g.unit;
            let cell = stretch * (shape.width() / alpha.max(0.5));
            let ink = tint("color", 0xff2d1ef6);
            let punch = flag("punchout");
            let axis = vec2(cs, sn);
            let extent = g.content.size().dot(axis.abs()).max(1.);
            for (x, y, p) in src.enumerate_pixels_mut() {
                if p[3] == 0 {
                    continue;
                }
                let at = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let mask = match k {
                    "checker" => {
                        let d = at - pattern_origin;
                        let a = (d.dot(axis) / cell.x).floor() as i32;
                        let b = (d.dot(axis.rot90()) / cell.y).floor() as i32;
                        if (a ^ b) & 1 == 0 {
                            continue;
                        }
                        if !punch {
                            *p = color(map_rgb(straight(*p), |x, i| mix(x, ink[i], ink[3])));
                            continue;
                        }
                        0.
                    }
                    "wipe" => {
                        let t = (at - center).dot(axis) / extent + 0.5;
                        ramp(t - start, feather / extent) * ramp(end - t, feather / extent)
                    }
                    "radialwipe" => {
                        let d = at - center;
                        let turn = (d.x.atan2(-d.y) - angle) * count / std::f32::consts::TAU;
                        let t = match direction {
                            1 => (-turn).rem_euclid(1.),
                            2 => 2. * (turn - turn.round()).abs(),
                            _ => turn.rem_euclid(1.),
                        };
                        if sweep <= 0. {
                            0.
                        } else if sweep >= 1. {
                            1.
                        } else {
                            ramp(
                                sweep - t,
                                feather * count / (d.length().max(1.) * std::f32::consts::TAU),
                            )
                        }
                    }
                    _ => {
                        let q = if k == "dissolve" {
                            (g.origin + at) / g.unit
                        } else {
                            (at - center - offset) / tile
                        };
                        let r = fx::noise(q.x.floor() as i32, q.y.floor() as i32, seed);
                        if alpha <= 0. {
                            1.
                        } else if alpha >= 1. {
                            0.
                        } else {
                            ramp(r - alpha, fade)
                        }
                    }
                };
                p.0 = p.0.map(|x| (x as f32 * mask).round() as u8);
            }
        }
        _ => return super::patterns::apply(src, e, frame, g),
    }
    true
}

// Rolling sums with fractional outer taps. Missing samples have zero RGBA,
// including at the padded surface boundary. Transpose between passes.
fn axis(src: &RgbaImage, dst: &mut RgbaImage, radius: f32) {
    let radius = radius.clamp(0., src.width() as f32);
    let r = radius.floor() as i32;
    let frac = radius.fract();
    let denom = (2. * radius + 1.).recip();
    for y in 0..src.height() {
        let at = |x: i32| {
            if (0..src.width() as i32).contains(&x) {
                src[(x as u32, y)].0.map(i32::from)
            } else {
                [0; 4]
            }
        };
        let mut sum = [0; 4];
        for x in -r..src.width() as i32 {
            let add = at(x + r);
            let sub = at(x - r - 1);
            for j in 0..4 {
                sum[j] += add[j] - sub[j];
            }
            if x >= 0 {
                let extra = at(x + r + 1);
                dst[(y, x as u32)] = Rgba(std::array::from_fn(|i| {
                    ((sum[i] as f32 + frac * (sub[i] + extra[i]) as f32) * denom).round() as u8
                }));
            }
        }
    }
}
pub(super) fn rectangular(src: &RgbaImage, radius: Vec2) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut tmp = RgbaImage::new(h, w);
    let mut out = RgbaImage::new(w, h);
    axis(src, &mut tmp, radius.x);
    axis(&tmp, &mut out, radius.y);
    out
}
pub(super) fn gaussian(src: &RgbaImage, sigma: f32) -> RgbaImage {
    use image::imageops::{blur, resize, FilterType::Triangle};
    if sigma < 0.15 {
        return src.clone();
    }
    if sigma <= 4. {
        return blur(src, sigma);
    }
    let (w, h) = src.dimensions();
    let factor = (sigma / 4.).ceil() as u32;
    let small = resize(src, w.div_ceil(factor), h.div_ceil(factor), Triangle);
    resize(&blur(&small, sigma / factor as f32), w, h, Triangle)
}
fn mosaic(src: &RgbaImage, step: f32, offset: Vec2) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut out = RgbaImage::new(w, h);
    let block = step.max(1.);
    let mut y = offset.y.rem_euclid(block) - block;
    while y < h as f32 {
        let rows = (y.round() as u32)..((y + block).round() as u32).min(h);
        let mut x = offset.x.rem_euclid(block) - block;
        while x < w as f32 {
            let cols = (x.round() as u32)..((x + block).round() as u32).min(w);
            let mut sum = [0u64; 4];
            let n = (rows.len() * cols.len()).max(1) as u64;
            for j in rows.clone() {
                for i in cols.clone() {
                    for (s, b) in sum.iter_mut().zip(src[(i, j)].0) {
                        *s += u64::from(b);
                    }
                }
            }
            let pixel = Rgba(sum.map(|s| ((s + n / 2) / n) as u8));
            for j in rows.clone() {
                for i in cols.clone() {
                    out[(i, j)] = pixel;
                }
            }
            x += block;
        }
        y += block;
    }
    out
}
pub(super) fn sample(src: &RgbaImage, p: Vec2) -> C {
    if p.x <= -1. || p.y <= -1. || p.x >= src.width() as f32 || p.y >= src.height() as f32 {
        return [0.; 4];
    }
    let x = p.x.floor() as i32;
    let y = p.y.floor() as i32;
    let get = |x: i32, y: i32| {
        src.get_pixel_checked(x as u32, y as u32)
            .map_or([0.; 4], |p| p.0.map(f32::from))
    };
    let (a, b, c, d) = (get(x, y), get(x + 1, y), get(x, y + 1), get(x + 1, y + 1));
    let (u, v) = (p.x - x as f32, p.y - y as f32);
    std::array::from_fn(|i| mix(mix(a[i], b[i], u), mix(c[i], d[i], u), v))
}
pub(super) fn bytes(c: C) -> Rgba<u8> {
    Rgba(c.map(|x| x.min(c[3]).round() as u8))
}
pub(super) fn rotate(v: Vec2, theta: f32) -> Vec2 {
    let (s, c) = theta.sin_cos();
    vec2(v.x * c - v.y * s, v.y * c + v.x * s)
}

pub(super) fn render(src: &RgbaImage, e: &Effect, frame: f32, g: Grid) -> RgbaImage {
    let k = fx::key(e);
    let v = |id, d| fx::value(e, id, frame, d);
    let (w, h) = src.dimensions();
    let strength = v("strength", 0.15);
    let sigma = (g.canvas.length() * 0.0475 * strength / 2.146).clamp(0., 1024.);
    match k {
        "boxblur" => return rectangular(src, g.canvas * (0.1 * strength.clamp(0., 2.))),
        "gaussianblur" => return gaussian(src, sigma),
        "innerblur" | "feather" => {
            let n = v("iter", 2.).round().clamp(1., 6.) as usize;
            let r = g.canvas * (0.1 * strength.clamp(0., 2.) / (n as f32).sqrt());
            let mut b = rectangular(src, r);
            for _ in 1..n {
                b = rectangular(&b, r);
            }
            for (p, a) in b.pixels_mut().zip(src.pixels()) {
                if k == "innerblur" {
                    let mut t = straight(*p);
                    t[3] = a[3] as f32 / 255.;
                    *p = if p[3] == 0 { *a } else { color(t) };
                } else if a[3] > 0 {
                    let mut t = straight(*a);
                    t[3] = p[3] as f32 / 255.;
                    *p = color(t);
                }
            }
            return b;
        }
        "mosaic" => {
            return mosaic(
                src,
                v("size", 10.) * g.unit,
                g.content.min.to_vec2() + Vec2::from(fx::pair(e, "phase", frame, [0.; 2])) * g.unit,
            )
        }
        "unsharpmask" | "sharpen" => {
            let simple = k == "sharpen";
            let mut b = if simple {
                rectangular(src, Vec2::splat(v("radius", 1.) * g.unit))
            } else {
                gaussian(src, sigma)
            };
            let amount = if simple { strength } else { v("amount", 0.5) };
            let threshold = if simple { 0. } else { v("threshold", 0.5) };
            let show = v("showMask", 0.) > 0.;
            for (q, p) in b.pixels_mut().zip(src.pixels()) {
                let c = straight(*p);
                let soft = straight(*q);
                let mask = (luminance(c) - luminance(soft)).abs();
                let t = if threshold <= 0. {
                    1.
                } else {
                    ramp(mask - threshold / 2., threshold)
                };
                *q = color(map_rgb(c, |x, i| {
                    if show {
                        t
                    } else {
                        x + (x - soft[i]) * amount * t
                    }
                }));
            }
            return b;
        }
        "edgedetect" | "emboss" | "gradientdisplace" => {
            let (sin, cos) = v("angle", 45.).to_radians().sin_cos();
            let smoothed = gaussian(src, (v("smoothing", 1.) - 1.).max(0.) * g.unit);
            let threshold = v("threshold", 0.);
            let invert = v("invert", 0.) > 0.;
            return RgbaImage::from_fn(w, h, |x, y| {
                let lum = |dx: i32, dy: i32| {
                    luminance(straight(
                        smoothed[(
                            (x as i32 + dx).clamp(0, w as i32 - 1) as u32,
                            (y as i32 + dy).clamp(0, h as i32 - 1) as u32,
                        )],
                    ))
                };
                let grad = vec2(
                    lum(1, -1) + 2. * lum(1, 0) + lum(1, 1)
                        - lum(-1, -1)
                        - 2. * lum(-1, 0)
                        - lum(-1, 1),
                    lum(-1, 1) + 2. * lum(0, 1) + lum(1, 1)
                        - lum(-1, -1)
                        - 2. * lum(0, -1)
                        - lum(1, -1),
                ) / 4.;
                if k == "emboss" {
                    let relief = 0.5 + strength * grad.dot(vec2(cos, -sin));
                    return color(map_rgb(straight(src[(x, y)]), |_, _| relief));
                }
                if k == "gradientdisplace" {
                    return bytes(sample(
                        src,
                        vec2(x as f32, y as f32) + grad * strength * g.canvas,
                    ));
                }
                let edge =
                    ((grad.length() - threshold) / (1. - threshold).max(0.001)).clamp(0., 1.);
                color(map_rgb(straight(src[(x, y)]), |_, _| {
                    if invert {
                        1. - edge
                    } else {
                        edge
                    }
                }))
            });
        }
        _ => {}
    }
    let angle = v("angle", 0.).to_radians();
    let axis = vec2(angle.cos(), -angle.sin());
    let center = g.content.center().to_vec2() - Vec2::splat(0.5)
        + Vec2::from(fx::pair(e, "centerPoint", frame, [0.; 2])) * g.unit;
    let radius = (v("radius", 0.3) * g.canvas.min_elem()).max(0.001);
    let step = g.canvas.x / v("amount", 10.).max(0.5);
    let phase = v("phase", 0.).fract();
    let alpha = v("alpha", 1.);
    let mask = v("maskToLayer", 0.) > 0.;
    let mirror = v("mirror", 1.) > 0.;
    let wedge = std::f32::consts::TAU / v("rcount", 6.).max(1.);
    let offset = v("offsetAngle", 0.).to_radians();
    let adaptive = v("adaptive", 1.) > 0.;
    let streak = matches!(k, "linearstreaks" | "spinstreaks" | "zoomstreaks");
    let modes = ["rmode", "gmode", "bmode", "amode"].map(|id| v(id, 1.) as u8);
    let bias = v("bias", 0.);
    let zoom = matches!(k, "radialblur" | "zoomstreaks");
    let line = matches!(k, "directionalblur" | "linearstreaks");
    let turn = std::f32::consts::TAU * strength;
    if !matches!(
        k,
        "twirl"
            | "bulge"
            | "kaleidoscope"
            | "squeeze"
            | "streakstrips"
            | "directionalblur"
            | "linearstreaks"
            | "spinblur"
            | "radialblur"
            | "zoomstreaks"
            | "spinstreaks"
            | "lensblur"
            | "vortexblur"
    ) {
        let mut out = src.clone();
        let applied = in_place(&mut out, e, frame, g);
        debug_assert!(applied, "Missing operation for {k}");
        return out;
    }
    RgbaImage::from_fn(w, h, |x, y| {
        let p = vec2(x as f32, y as f32);
        let base = src[(x, y)].0.map(f32::from);
        let delta = p - center;
        let r = delta.length();
        let falloff = (1. - r / radius).max(0.).powi(2);
        let q = match k {
            "twirl" => center + rotate(delta, turn * falloff),
            "bulge" => center + delta * (1. - strength * falloff),
            "squeeze" => center + delta * vec2(strength.exp2(), (-strength).exp2()),
            "kaleidoscope" => {
                let a = delta.angle() - offset;
                let m = if mirror {
                    ((a + wedge / 2.).rem_euclid(wedge) - wedge / 2.).abs()
                } else {
                    a.rem_euclid(wedge)
                };
                center + Vec2::angled(m + offset) * r
            }
            "streakstrips" => {
                let u = delta.dot(axis) / step - phase;
                let c = sample(src, p + axis * ((u.round() - u) * step));
                return bytes(std::array::from_fn(|i| {
                    mix(
                        base[i],
                        c[i] * if mask { base[3] / 255. } else { 1. },
                        alpha,
                    )
                }));
            }
            _ => {
                let theta = match k {
                    "lensblur" => turn * (1. - radius / r.max(0.001)).max(0.),
                    "vortexblur" => turn * falloff,
                    _ => angle,
                };
                let length = if line {
                    g.canvas.y * strength
                } else if zoom {
                    strength * if adaptive { r } else { g.canvas.y }
                } else {
                    theta.abs() * r
                };
                if length < 0.01 {
                    return src[(x, y)];
                }
                let taps = if zoom && !adaptive {
                    48
                } else {
                    (length.ceil() as usize + 1).clamp(3, 48)
                };
                let mut sum = [0.; 4];
                let mut lo = [255f32; 4];
                let mut hi = [0f32; 4];
                for j in 0..taps {
                    let t = j as f32 / (taps - 1) as f32 - 0.5 + 0.5 * bias;
                    let pos = if line {
                        p + axis * t * length
                    } else if zoom {
                        p + delta * (t * length / r.max(0.001))
                    } else {
                        center + rotate(delta, theta * t)
                    };
                    let c = sample(src, pos);
                    for i in 0..4 {
                        sum[i] += c[i];
                        if streak {
                            lo[i] = lo[i].min(c[i]);
                            hi[i] = hi[i].max(c[i]);
                        }
                    }
                }
                return bytes(std::array::from_fn(|i| {
                    let mean = sum[i] / taps as f32;
                    if !streak {
                        return mean;
                    }
                    mix(
                        base[i],
                        match modes[i] {
                            0 => lo[i],
                            1 => hi[i],
                            2 => mean,
                            _ => base[i],
                        },
                        alpha,
                    )
                }));
            }
        };
        bytes(sample(src, q))
    })
}
