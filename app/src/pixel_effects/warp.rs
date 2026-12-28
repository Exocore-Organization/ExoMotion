//! Inverse sample maps. All compositing below uses premultiplied RGBA.
use super::{
    fx,
    kernels::{bytes, mix, ramp, sample},
    Effect, Grid, RgbaImage,
};
use eframe::egui::{pos2, vec2, Vec2};
use std::f32::consts::TAU;

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let v = |id, d| fx::value(e, id, f, d);
    let flag = |id| v(id, 0.) >= 0.5;
    let pair = |id, d| Vec2::from(fx::pair(e, id, f, [d; 2]));
    let (w, h) = src.dimensions();
    let size = g.content.size();
    let side = g.canvas.min_elem();
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let anchor = if flag("screenSpace") {
        g.canvas * 0.5 - g.origin - Vec2::splat(0.5)
    } else {
        center
    };
    let axis = Vec2::angled(v("angle", 0.).to_radians());
    let strength = v("strength", 0.);
    let phase = v("phase", 0.);
    let radius = (v("radius", 0.3) * side).max(0.001);
    let feather = v("feather", 0.1);
    let pivot = center + pair("centerPoint", 0.) * g.unit;
    let frequency = v("frequency", 20.);
    let gaussian = flag("gaussian");
    let stretch = v("stretch", 10.) * g.unit * 0.5;
    let smooth = v("smooth", 0.);
    let offset = v("offset", 0.);
    let tile = key == "tileshift" || key == "tilerotate";
    let spacing = if tile {
        side / v("amount", 10.).max(0.5)
    } else {
        g.unit * v("size", 20.)
    };
    let cell = (pair("stretch", 1.) * spacing).max(Vec2::splat(0.01));
    let origin = anchor + pair(if tile { "position" } else { "offset" }, 0.) * g.unit;
    let vignette = v("vignette", 0.);
    let threshold = v("threshold", 0.);
    let saturation = v("saturation", 0.);
    let rotation = v("rotation", 45.).to_radians();
    let seed = v("seed", 0.).to_bits();
    let normal = Vec2::angled(v("a1d", 0.).to_radians());
    let travel = Vec2::angled((v("a2d", 90.) + v("a1d", 0.)).to_radians());
    let wavelength = (v("m1", 20.) * g.unit).max(0.001);
    let amplitude = v("m2", 4.) * g.unit;
    let damp = v("damping", 0.);
    let decay = v("dampingSpace", 0.);
    let pin = v("dampingOrigin", 0.5);
    let vertical = flag("type");
    let mode = v("blendMode", 0.) as usize;
    let alpha = v("alpha", 1.);
    let split = v("mode", 2.) as u8;
    let channel = (v("centerChannel", 1.) as usize).min(2);
    RgbaImage::from_fn(w, h, |x, y| {
        let p = vec2(x as f32, y as f32);
        let q = match key {
            "pixelate" | "tileshift" | "tilerotate" => {
                let d = p - origin;
                let position = vec2(d.dot(axis), d.dot(axis.rot90())) / cell;
                let index = position.round();
                let local = position - index;
                let hub = origin + axis * (index.x * cell.x) + axis.rot90() * (index.y * cell.y);
                let random = |n| fx::noise(index.x as i32, index.y as i32, seed ^ n) * 2. - 1.;
                if key == "pixelate" {
                    let c = sample(src, hub);
                    if c[3] <= threshold * 255. {
                        return image::Rgba([0; 4]);
                    }
                    let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                    let dark = 1. - vignette * (local.length_sq() * 2.).min(1.);
                    return bytes(std::array::from_fn(|i| {
                        if i == 3 {
                            c[3]
                        } else {
                            (c[i] + (c[i] - l) * saturation) * dark
                        }
                    }));
                }
                if key == "tileshift" {
                    p + vec2(random(0), random(0xdd66)) * strength * side
                } else {
                    hub + super::kernels::rotate(p - hub, -rotation - random(0) * strength * TAU)
                }
            }
            "mirror" => {
                let axis = if vertical { Vec2::Y } else { Vec2::X };
                let other = sample(
                    src,
                    p - axis * ((p - center).dot(axis) * 2. - offset * size.dot(axis)),
                );
                let base = src[(x, y)].0.map(f32::from);
                let (a, b) = (base[3] / 255., other[3] / 255.);
                return bytes(std::array::from_fn(|i| {
                    let (u, v) = (base[i], other[i]);
                    let result = match mode {
                        1 => u * (1. - b) + v * (1. - a) + u * v / 255.,
                        2 => u + v - u * v / 255.,
                        3 => v + u * (1. - b),
                        4 => u + v * (1. - a),
                        _ => v,
                    };
                    mix(u, result, alpha)
                }));
            }
            "stretch" => {
                let t = (p - center).dot(axis) - offset * g.unit;
                let gap = stretch * (1. - smooth);
                let shift = if t.abs() <= gap {
                    t
                } else if smooth > 0. && t.abs() < stretch * (1. + smooth) {
                    let u = (t.abs() - gap) / (2. * stretch * smooth);
                    t.signum() * (gap + stretch * smooth * (2. * u - u * u))
                } else {
                    t.signum() * stretch
                };
                p - axis * shift
            }
            "wavewarp" => {
                let d = (p - anchor).dot(normal);
                let t = d / side + 0.5 - pin;
                let wave = d / wavelength / (1. + decay * t).max(0.05);
                p + travel
                    * ((phase + wave) * TAU).sin()
                    * amplitude
                    * (1. - damp * t).clamp(0., 2.)
            }
            "innerbulge" | "circularripple" => {
                let d = p - pivot;
                let r = d.length();
                let u = r / radius;
                if u >= 1. || r == 0. {
                    return src[(x, y)];
                }
                let envelope = ramp(1. - u - feather * 0.5, feather);
                if key == "innerbulge" {
                    let profile = if gaussian {
                        (-4.5 * u * u).exp()
                    } else {
                        (1. - u).powi(2)
                    };
                    p - d * strength * profile * envelope
                } else {
                    p + d
                        * (strength
                            * side
                            * (TAU * (frequency * r / side - phase)).sin()
                            * envelope
                            / r)
                }
            }
            "rgbsplit" => {
                let mut rgb = [0.; 4];
                let mut a = [0.; 3];
                for i in 0..3 {
                    let direction = ((i + 4 - channel) % 3) as f32 - 1.;
                    let c = sample(src, p - axis * direction * (strength * side * 0.1));
                    rgb[i] = c[i];
                    a[i] = c[3];
                }
                rgb[3] = match split {
                    0 => a.into_iter().fold(255., f32::min),
                    1 => (0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2])
                        .max(a[0].min(a[1]).min(a[2])),
                    3 => a[channel],
                    _ => a.into_iter().fold(0., f32::max),
                };
                return bytes(rgb);
            }
            _ => unreachable!("unsupported inverse sample operation"),
        };
        bytes(sample(src, q))
    })
}

/// Maps a layer between cartesian and polar coordinates. Angle is stored on
/// the horizontal texture axis and radius on the vertical axis. Coordinates
/// stay inside the layer content so expanded scratch padding cannot become a
/// wrap period. The mapping is evaluated per destination sample, so animated
/// controls use the same clip-relative frame as the rest of the raster stack.
pub(super) fn polar(src: &RgbaImage, e: &Effect, frame: f32, g: Grid) -> RgbaImage {
    let val = |id, d| fx::value(e, id, frame, d);
    let point = Vec2::from(fx::pair(e, "position", frame, [0.; 2]));
    let (w, h) = src.dimensions();
    let size = g.content.size().max(Vec2::splat(1.));
    let min = g.content.min.to_vec2();
    let turns = val("angle", 0.).rem_euclid(360.) / 360.;
    let repeats = val("repeat", 1.).clamp(1., 16.);
    let scale = val("scale", 1.).clamp(0.01, 8.);
    let width = val("width", 1.).max(0.);
    let radius = val("radius", 0.);
    let span = size - Vec2::splat(1.);
    let crop = (val("crop", 2.) * g.unit / size.x).clamp(0., 1.);
    let feather = (val("feather", 0.) * g.unit / size.x).clamp(0., 1.);
    let mirror = val("mirror", 0.) >= 0.5;
    let amount = val("amount", 1.).clamp(0., 1.);
    let inverse = val("direction", 0.) >= 0.5;
    let bottom = val("middle", 0.) >= 0.5;
    let aspect = if val("stretch", 0.) >= 0.5 {
        Vec2::ONE
    } else {
        vec2(size.x / size.y, 1.)
    };
    let shift = vec2(point.x, -point.y) / 1000.;
    let axis = |t: f32| if bottom { 1. - t } else { t };
    // Crop contracts the horizontal sample interval. Crossfade both ends
    // within a symmetric seam band, without sampling the scratch margins.
    let inset = |t: f32| 0.5 + (t - 0.5) * (1. - crop);
    RgbaImage::from_fn(w, h, |x, y| {
        let at = vec2(x as f32 + 0.5, y as f32 + 0.5);
        if !g.content.contains(pos2(at.x, at.y)) || amount == 0. {
            return src[(x, y)];
        }
        let uv = (at - min) / size;
        let warped = if inverse {
            let mut u = (inset(uv.x) * repeats).rem_euclid(1.);
            if mirror {
                u = (2. * u - 1.).abs();
            }
            let radial = (axis(uv.y) * width + radius) * 0.5;
            let ray = Vec2::angled((u - 0.5 - turns) * TAU);
            let q = (ray * radial + shift) * scale / aspect;
            let fade = if feather > 0. {
                ramp(uv.x.min(1. - uv.x) - feather * 0.25, feather * 0.5)
            } else {
                1.
            };
            sample(src, min + span * 0.5 + q * size).map(|c| c * fade)
        } else if width == 0. {
            [0.; 4]
        } else {
            let p = (uv - Vec2::splat(0.5)) * aspect / scale - shift;
            let r = axis(((2. * p.length() - radius) / width).clamp(0., 1.));
            let u = ((p.y.atan2(p.x) / TAU + 0.5 + turns) * repeats).rem_euclid(1.);
            let read = |u: f32| sample(src, min + vec2(inset(u), r) * span);
            if mirror {
                read((2. * u - 1.).abs())
            } else if feather > 0. && u.min(1. - u) < feather * 0.5 {
                let t = ramp(u.min(1. - u), feather);
                let (a, b) = (read(u), read(1. - u));
                std::array::from_fn(|i| mix(b[i], a[i], t))
            } else {
                read(u)
            }
        };
        let original = src[(x, y)];
        bytes(std::array::from_fn(|i| {
            mix(original[i] as f32, warped[i], amount)
        }))
    })
}

/// Inverse projection along a single axis, or periodic translation inside
/// the unpadded layer rectangle. The scratch surface can include transparent
/// margins for earlier passes. Those margins are never part of a wrap period.
pub(super) fn local(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let val = |k, d| fx::value(e, k, f, d);
    let stretch = fx::key(e) == "stretchaxis";
    let axis = Vec2::angled(val("angle", 0.).to_radians());
    let correction = val("scale", 1.).max(0.01).recip() - 1.;
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let mask = val(if stretch { "contentOnly" } else { "mask" }, 0.) >= 0.5;
    let delta = Vec2::from(fx::pair(e, "offset", f, [0.; 2])) * g.unit;
    let (w, h) = src.dimensions();
    let lo = g
        .content
        .min
        .to_vec2()
        .round()
        .min(vec2(w as f32, h as f32) - Vec2::splat(1.))
        .max(Vec2::ZERO);
    let extent = (g
        .content
        .max
        .to_vec2()
        .round()
        .min(vec2(w as f32, h as f32))
        - lo)
        .max(Vec2::splat(1.));
    let feather = extent * val("feather", 0.).clamp(0., 1.) * 0.5;
    // Negative sub-pixel values can round up to the period in f32.
    let periodic_axis = |v: f32, period: f32| {
        let x = v.rem_euclid(period);
        if x < period {
            x
        } else {
            0.
        }
    };
    let wrap = |v: Vec2| vec2(periodic_axis(v.x, extent.x), periodic_axis(v.y, extent.y));
    let periodic = |p: Vec2| {
        let a = wrap(p);
        let p0 = a.floor();
        let p1 = wrap(p0 + Vec2::splat(1.));
        let t = a - p0;
        let at = |x: f32, y: f32| src[((lo.x + x) as u32, (lo.y + y) as u32)].0.map(f32::from);
        let (a, b, c, d) = (
            at(p0.x, p0.y),
            at(p1.x, p0.y),
            at(p0.x, p1.y),
            at(p1.x, p1.y),
        );
        std::array::from_fn::<_, 4, _>(|i| mix(mix(a[i], b[i], t.x), mix(c[i], d[i], t.x), t.y))
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let p = vec2(x as f32, y as f32);
        let color = if stretch {
            sample(src, p + axis * ((p - center).dot(axis) * correction))
        } else {
            let rel = p - lo;
            if rel.min_elem() < 0. || rel.x >= extent.x || rel.y >= extent.y {
                return image::Rgba([0; 4]);
            }
            let q = wrap(rel - delta);
            let mut color = periodic(q);
            if feather.x > 0. {
                // Cross-fade opposing sides, including the four corners.
                let edge = (q + Vec2::splat(0.5)).min(extent - q - Vec2::splat(0.5));
                let weights = (Vec2::splat(1.) - edge / feather).max(Vec2::ZERO) * 0.5;
                let blend =
                    |a: [f32; 4], b: [f32; 4], t| std::array::from_fn(|i| mix(a[i], b[i], t));
                let opposite = extent - q - Vec2::splat(1.);
                if weights.x > 0. {
                    color = blend(color, periodic(vec2(opposite.x, q.y)), weights.x);
                }
                if weights.y > 0. {
                    let other = blend(
                        periodic(vec2(q.x, opposite.y)),
                        periodic(opposite),
                        weights.x,
                    );
                    color = blend(color, other, weights.y);
                }
            }
            color
        };
        bytes(if mask {
            color.map(|v| v * (src[(x, y)][3] as f32 / 255.))
        } else {
            color
        })
    })
}
