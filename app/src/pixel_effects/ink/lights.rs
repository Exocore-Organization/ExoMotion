use super::*;

pub(super) fn bevel(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let r = v("blur", 44.) * g.unit;
    if r <= 0. {
        return src.clone();
    }
    let classic = v("style", 1.) < 0.5;
    let dir = |degrees: f32| Vec2::angled(-degrees.to_radians());
    let diffuse = dir(if classic {
        v("angle", 135.)
    } else {
        v("angle_d", 45.)
    });
    let specular = dir(v("angle_s", 45.));
    let tint = |k, d| fx::tint(e, k, f, d);
    let highlight = tint(if classic { "highlight" } else { "color_d" }, 0xffffffff);
    let shadow = tint("shadow", 0xff000000);
    let shine = tint("color_s", 0xffffffff);
    let spec = v("spec", 35.);
    let power = if classic {
        v("intensity", 0.6) * v("depth", 1.)
    } else {
        v("intensity_d", 0.5)
    };
    let elevation = v("elevation_d", 0.);
    let sheen = if classic { 0. } else { v("intensity_s", 1.) };
    let h = v("elevation_s", 2.2);
    let field = distance(src, true, false);
    let (w, height) = src.dimensions();
    let sample = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w as i32 || y >= height as i32 {
            0.
        } else {
            field[y as usize * w as usize + x as usize]
        }
    };
    RgbaImage::from_fn(w, height, |x, y| {
        let pixel = src[(x, y)];
        let (x, y) = (x as i32, y as i32);
        let d = sample(x, y);
        if pixel[3] == 0 || d >= r {
            return pixel;
        }
        let n = vec2(
            sample(x - 1, y) - sample(x + 1, y),
            sample(x, y - 1) - sample(x, y + 1),
        )
        .normalized();
        let slope = 1. - d / r;
        let z = (1. - slope * slope).sqrt();
        let light =
            (n.dot(diffuse) * slope + elevation * (z - 1.)) / (1. + elevation * elevation).sqrt();
        let tint = if light < 0. { shadow } else { highlight };
        let glossy = ((n.dot(specular) * slope + h * z) / (1. + h * h).sqrt())
            .max(0.)
            .powf(spec)
            * sheen
            * slope.sqrt();
        color(map_rgb(straight(pixel), |a, i| {
            let lit = mix(a, tint[i], unit_range(light.abs() * power * tint[3]));
            mix(lit, shine[i], glossy * shine[3])
        }))
    })
}

pub(in crate::pixel_effects) fn sweep(src: &mut RgbaImage, e: &Effect, f: f32, g: Grid) {
    let v = |k, d| fx::value(e, k, f, d);
    let axis = Vec2::angled(v("angle", 25.).to_radians());
    let offset = (v("position", 0.5) - 0.5) * axis.abs().dot(g.content.size());
    let width = v("width", 120.) * g.unit * 0.5;
    let soft = v("softness", 90.) * g.unit;
    let intensity = v("intensity", 1.);
    exomotion_raster::filters::sweep(
        src,
        g.content.center().to_vec2(),
        axis,
        offset,
        width,
        soft,
        intensity,
    );
}
pub(super) fn support(e: &Effect, f: f32) -> f32 {
    let v = |k, d| fx::value(e, k, f, d);
    let classic = v("style", 1.) < 0.5;
    if fx::key(e) == "glowscan" {
        if classic {
            v("blur", 20.)
        } else {
            v("smoothing", 0.05) * 100.
        }
    } else if classic {
        v("blur", 12.) * v("spread", 1.5)
    } else {
        v("smoothing", 5.) * v("spread", 1.5) * 2.
    }
}
pub(super) fn radiance(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let scan = fx::key(e) == "glowscan";
    let v = |k, d| fx::value(e, k, f, d);
    let classic = v("style", 1.) < 0.5;
    let threshold = if classic && scan {
        v("position", 0.5)
    } else {
        v("threshold", if scan { 0.5 } else { 0.1 })
    };
    let radius = if classic {
        v("width", 0.2) * 0.5
    } else {
        v("radius", 0.1)
    };
    let power = v("feather", 2.);
    let softness = v("softness", 0.1);
    let gain = match (scan, classic) {
        (true, true) => v("intensity", 1.),
        (true, false) => v("alpha", 1.),
        (false, true) => v("edges", 1.),
        _ => 10. * v("strength", 0.1),
    };
    let ink = if scan && !classic {
        fx::tint(e, "tint", f, 0xff0088ff)
    } else {
        fx::tint(e, "color", f, if scan { 0xff7fd4ff } else { 0xffff3cf0 })
    };
    let original = v("blend", 0.);
    let fill = if scan {
        if classic && v("show", 0.) > 0. {
            0.
        } else {
            v("fill", 1.)
        }
    } else {
        unit_range(original)
    };
    let tint = fx::tint(e, "tintColor", f, 0xffffffff);
    let tint_amount = if scan { 0. } else { v("tint", 0.) };
    let gamma = v("gamma", 1.).max(0.01).recip();
    let bright = v("brightness", 0.);
    let mask = classic && v("mask", 0.) > 0.;
    let inverse = v("invert", 0.) > 0.;
    let own = if scan {
        original
    } else if classic {
        v("own", 0.)
    } else {
        unit_range(original - 1.)
    };
    let sharp = if scan || classic {
        0.
    } else {
        v("hardEdges", 0.)
    };
    let (w, h) = src.dimensions();
    let luma = |x, y| {
        let p = straight(src[(x, y)]);
        [luminance(p) * p[3], p[3]]
    };
    let delta = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    let field = RgbaImage::from_fn(w, h, |x, y| {
        let c = straight(src[(x, y)]);
        let a = if scan {
            let dist = (luminance(c) - threshold).abs();
            c[3] * if classic {
                ramp(radius - dist, softness)
            } else {
                unit_range(1. - dist / radius.max(1. / 255.)).powf(power.max(0.01))
            }
        } else {
            let dx = delta(luma(x.saturating_sub(1), y), luma((x + 1).min(w - 1), y));
            let dy = delta(luma(x, y.saturating_sub(1)), luma(x, (y + 1).min(h - 1)));
            let m = unit_range((dx * dx + dy * dy).sqrt());
            m * ramp(m - threshold, 0.05)
        };
        color([c[0], c[1], c[2], a])
    });
    let blurred = gaussian(&field, support(e, f) * g.unit / 3.);
    RgbaImage::from_fn(w, h, |x, y| {
        let c = straight(src[(x, y)]);
        let peak = straight(field[(x, y)]);
        let soft = straight(blurred[(x, y)]);
        let hot = if scan {
            mix(peak[3], soft[3], 0.6)
        } else {
            unit_range(soft[3] * 2. + peak[3] * (0.5 + sharp))
        };
        let weight = unit_range(hot * gain);
        let paint = map_rgb(ink, |a, k| mix(a, soft[k], own));
        if scan {
            return color(over(scaled(paint, weight), scaled(c, fill)));
        }
        let mut bg = map_rgb(c, |a, k| mix(a, tint[k], tint_amount * tint[3]) * fill);
        if !mask {
            bg[3] = bg[3].max(weight * paint[3]);
        }
        let out = map_rgb(bg, |a, k| {
            let light = paint[k] * paint[3] * weight / bg[3].max(1e-6);
            let value = unit_range(blend(a, light, 2) + bright).powf(gamma);
            if inverse {
                1. - value
            } else {
                value
            }
        });
        color(out)
    })
}
