//! Inverse maps on the content rectangle. Every lookup uses texel centers.
use super::{
    fx,
    kernels::{bytes, luminance, mix, rectangular, rotate, sample, straight},
    patterns::smooth_noise3,
    Effect, Grid, RgbaImage,
};
use eframe::egui::{vec2, Vec2};
use std::f32::consts::TAU;

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let val = |id, d| fx::value(e, id, f, d);
    let pt = |id| Vec2::from(fx::pair(e, id, f, [0.; 2])) * g.unit;
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let size = g.content.size().max(Vec2::splat(1.));
    if key == "fractalwarp" {
        let seed = val("seed", 0.).to_bits();
        let mut offset = pt("offset");
        if val("screenSpace", 0.) > 0.5 {
            offset += g.canvas * 0.5 - g.origin - center - Vec2::splat(0.5);
        }
        let side = if val("screenSize", 0.) > 0.5 {
            g.canvas
        } else {
            size
        };
        let mag = val("strength", 0.2) * side.min_elem();
        if mag == 0. {
            return src.clone();
        }
        let base = 3. * val("scale", 1.) / side.min_elem().max(1.);
        let parallax = pt("parallax") * base;
        let amp = val("intensity", 0.5);
        let octaves = (val("complexity", 6.).round() as usize).clamp(1, 9);
        let z = val("evolution", 0.);
        return RgbaImage::from_fn(src.width(), src.height(), |x, y| {
            let p = vec2(x as f32, y as f32);
            let mut uv = (p - center - offset) * base;
            let mut total = Vec2::ZERO;
            let mut a = 1.;
            let mut norm = 0.;
            for i in 0..octaves {
                let s = seed.wrapping_add(i as u32);
                total += vec2(
                    smooth_noise3(uv.x, uv.y, z, s) - 0.5,
                    smooth_noise3(uv.x, uv.y, z, s ^ 0x3cc35623) - 0.5,
                ) * a;
                norm += a;
                a *= amp;
                uv = uv * 2. + parallax;
            }
            bytes(sample(src, p + total * (mag / norm)))
        });
    }
    let curl = key == "curl";
    let side = if curl {
        1. - val("curlFrom", 1.)
    } else {
        val("origin", 3.)
    };
    let axis = match side as i32 {
        0 => Vec2::X,
        1 => -Vec2::X,
        2 => Vec2::Y,
        _ => -Vec2::Y,
    };
    let perp = vec2(axis.y, -axis.x);
    let len = size.dot(axis.abs());
    let half = size.dot(perp.abs()) * 0.5;
    let pivot = len
        * (if curl {
            val("offset", 0.5)
        } else {
            val("start", 0.)
        } - 0.5);
    let angle = val("amount", 0.).to_radians();
    if !curl && angle.abs() < 1e-5 {
        return src.clone();
    }
    let stretch = val("stretch", 1.).max(0.01);
    let before = val("before", 0.) as i32;
    let tuned = |t: f32| 0.5 + 2. * (t - 0.25);
    let radius = if curl {
        let dir = if val("direction", 0.) < 0.5 {
            axis.x
        } else {
            -axis.x
        };
        let factor = if val("edgeStyle", 0.) > 0.5 {
            size.y
        } else {
            len / TAU
        };
        dir * (val("radius", 1.) * factor).max(0.5)
    } else {
        len / angle
    };
    let head = if curl {
        1.
    } else {
        (1. + val("tuneHead", 0.75) - 0.75).max(0.1)
    };
    let tail = tuned(val("tuneTail", 0.25)) * 2.;
    let anchor = center + axis * pivot;
    // Invert the signed radius of each cross-section around its circle center.
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32);
        let local = p - anchor;
        let u = local.dot(axis);
        let v = local.dot(perp);
        let mut result = [0.; 4];
        if u < 0. && (before == 0 || curl) {
            result = sample(src, p)
        }
        for back in [false, true] {
            if back && (before == 0 || curl || tail <= 0.) {
                continue;
            }
            let r = if back {
                radius / if before == 2 { -tail } else { tail }
            } else {
                radius / head
            };
            let h = vec2(u, r - v);
            let mut theta = (u * r.signum()).atan2((r - v) * r.signum());
            if curl && theta * r < 0. {
                theta += TAU * r.signum()
            }
            let s = theta * r / stretch;
            if (s < 0.) != back || (s + pivot).abs() > len * 0.5 {
                continue;
            }
            let t = r - h.length() * r.signum();
            if t.abs() <= half {
                result = sample(src, anchor + axis * s + perp * t);
                break;
            }
        }
        bytes(result)
    })
}

fn address(x: f32, len: f32, mode: u8) -> f32 {
    let last = len - 1.;
    match mode {
        0 => x.clamp(0., last),
        1 => last - ((x + 0.5).rem_euclid(len * 2.) - len).abs() + 0.5,
        3 => x.rem_euclid(len),
        _ => x,
    }
}

fn read(src: &RgbaImage, p: Vec2, mode: u8) -> [f32; 4] {
    let (w, h) = src.dimensions();
    if mode == 2 {
        return sample(src, p);
    }
    if mode != 3 {
        return sample(
            src,
            vec2(
                address(p.x, w as f32, mode).clamp(0., (w - 1) as f32),
                address(p.y, h as f32, mode).clamp(0., (h - 1) as f32),
            ),
        );
    }
    let u = p.x.rem_euclid(w as f32);
    let v = p.y.rem_euclid(h as f32);
    let (x, y) = (u as u32 % w, v as u32 % h);
    let px = |i, j| src[(i, j)].0.map(f32::from);
    let (a, b, c, d) = (
        px(x, y),
        px((x + 1) % w, y),
        px(x, (y + 1) % h),
        px((x + 1) % w, (y + 1) % h),
    );
    std::array::from_fn(|i| {
        mix(
            mix(a[i], b[i], u.fract()),
            mix(c[i], d[i], u.fract()),
            v.fract(),
        )
    })
}

pub(super) fn backdrop(mask: &mut RgbaImage, scene: &RgbaImage, e: &Effect, f: f32, g: Grid) {
    let val = |id, d| fx::value(e, id, f, d);
    let pt = |id| Vec2::from(fx::pair(e, id, f, [0.; 2]));
    let key = fx::key(e);
    let gain = e.strength.clamp(0., 1.);
    if matches!(key, "displacementmap" | "polardisplacement") {
        let polar = key == "polardisplacement";
        let center = g.canvas * 0.5 - Vec2::splat(0.5) + pt("center") * g.unit;
        let delta = if polar {
            vec2(val("angle", 0.).to_radians(), val("reach", 0.) * g.unit)
        } else {
            pt("offset") * g.unit
        };
        let channels = if polar {
            [val("phi", 1.), val("rho", 2.)]
        } else {
            [val("xchannel", 0.), val("ychannel", 1.)]
        };
        let invert = val("invert", 0.) > 0.5;
        let centering = val("fromCenter", 0.) > 0.5;
        let mode = val("edges", 1.) as u8;
        let reverse = val("map", 0.) > 0.5;
        let snapshot = reverse.then(|| mask.clone());
        let src = snapshot.as_ref().unwrap_or(scene);
        for (x, y, m) in mask.enumerate_pixels_mut() {
            let p = vec2(x as f32, y as f32);
            let c = straight(if reverse { scene[(x, y)] } else { *m });
            if c[3] == 0. && !reverse {
                continue;
            }
            let d = Vec2::from(channels.map(|index| {
                let idx = index as usize;
                let v = if polar {
                    match idx {
                        0 => luminance(c),
                        _ => c[(idx - 1).min(3)],
                    }
                } else if idx == 3 {
                    luminance(c)
                } else {
                    c[idx.min(2)]
                };
                let v = if invert { 1. - v } else { v };
                if centering {
                    2. * v - 1.
                } else {
                    v
                }
            })) * delta;
            let q = if polar {
                let a = p - center;
                center + rotate(a - a.normalized() * d.y, -d.x)
            } else {
                p - d
            };
            let c2 = read(src, q, mode);
            let m0 = m.0;
            *m = bytes(std::array::from_fn(|i| {
                mix(m0[i] as f32, c2[i] * if reverse { 1. } else { c[3] }, gain)
            }));
        }
        return;
    }
    // Estimate the optical normal from a filtered height map, then integrate
    // separated wavelengths through that tilted surface.
    let spectral = key == "ominoglass";
    let luma = spectral && val("useLuma", 1.) > 0.5;
    let radius = if spectral {
        val("feature", 100.) * val("bevel", 0.1)
    } else {
        val("radius", 50.) * val("blur", 24.) / 24.
    };
    let height = RgbaImage::from_fn(mask.width(), mask.height(), |x, y| {
        let c = mask[(x, y)];
        image::Rgba(
            [if luma {
                luminance(c.0.map(f32::from)).round() as u8
            } else {
                c[3]
            }; 4],
        )
    });
    let rad = (radius * g.unit).clamp(0., g.canvas.min_elem().max(1.));
    let blurred = if rad > 0. {
        rectangular(&height, Vec2::splat(rad * 0.5))
    } else {
        height
    };
    let h = |x: i32, y: i32| {
        blurred
            .get_pixel_checked(x as u32, y as u32)
            .map_or(0., |p| p[0] as f32 / 255.)
    };
    let refract = if spectral {
        val("refraction", 5.) * val("bevel", 0.1) * 10.
    } else {
        val("refract", 0.25) * val("refraction", 30.) * 2.
    };
    let dispersion = val("aberration", 0.);
    let samples = if spectral {
        (val("samples", 2.) as usize).clamp(1, 20)
    } else {
        1
    };
    let shading = if spectral {
        val("shading", 1.) as i32
    } else {
        2
    };
    let light = if spectral {
        Vec2::from(fx::pair(e, "direction", f, [75., -75.]))
    } else {
        Vec2::angled(-val("angle", 45.).to_radians())
    };
    let depth = if spectral {
        val("elevation", 100.)
    } else {
        val("elevation", 2.5) * 0.4
    };
    let diffuse = fx::tint(e, if spectral { "light" } else { "color_d" }, f, 0xffffffff);
    let specular = if spectral {
        diffuse
    } else {
        fx::tint(e, "color_s", f, 0xffffffff)
    };
    let tint = fx::tint(
        e,
        "color",
        f,
        if spectral { 0xffff5566 } else { 0xffbfe6ff },
    );
    let blend = if spectral {
        val("blend", 0.)
    } else {
        val("tint", 0.15)
    };
    let intensity = val("intensity", 1.);
    let gloss = val("shine", 0.8) * val("highlight", 0.6) / 0.6;
    let ambient = val("ambient", 0.1);
    let exp = val(if spectral { "specularity" } else { "spec" }, 30.);
    let roughness = val("amount", 0.);
    let seed = val("seed", 0.).to_bits();
    let tick = val("evolution", 0.);
    let freq = 0.08 * val("scale", 1.) / g.unit.max(0.001);
    let soft = val("light", 0.) > 0.5;
    let fill = val("fill", 0.);
    let colors = [
        [0.35, 0., 1.],
        [0., 0.3, 1.],
        [0., 1., 1.],
        [0., 1., 0.],
        [1., 1., 0.],
        [1., 0.4, 0.],
        [1., 0., 0.],
    ];
    for (x, y, pixel) in mask.enumerate_pixels_mut() {
        let c = straight(*pixel);
        if c[3] == 0. {
            continue;
        }
        let p = vec2(x as f32, y as f32);
        let (i, j) = (x as i32, y as i32);
        let mut n = vec2(h(i - 1, j) - h(i + 1, j), h(i, j - 1) - h(i, j + 1)) * ((1. + rad) * 0.5);
        if roughness != 0. {
            n += vec2(
                smooth_noise3(p.x * freq, p.y * freq, tick, seed) - 0.5,
                smooth_noise3(p.x * freq, p.y * freq, tick, !seed) - 0.5,
            ) * roughness
        }
        let normal = super::unit([n.x, n.y, 1.]);
        let slope = vec2(normal[0], normal[1]);
        let mut rgb = [0.; 3];
        let mut weights = [0f32; 3];
        for s in 0..samples {
            let t = (s as f32 + 0.5) / samples as f32;
            let off = slope * (refract + (t - 0.5) * dispersion) * g.unit;
            let color = read(scene, p - off, 0);
            let w = if samples == 1 {
                [1.; 3]
            } else {
                colors[(t * 7.) as usize]
            };
            for k in 0..3 {
                rgb[k] += color[k] * w[k] / color[3].max(1.);
                weights[k] += w[k];
            }
        }
        let dir = if shading == 1 {
            light - (p - g.canvas * 0.5) / g.unit.max(0.001)
        } else {
            light
        };
        let l = super::unit([dir.x, dir.y, depth]);
        let shine = super::dot(normal, super::unit([l[0], l[1], l[2] + 1.]))
            .max(0.)
            .powf(exp);
        let d = super::dot(l, normal).max(0.);
        for k in 0..3 {
            let base = mix(
                mix(rgb[k] / weights[k].max(0.001), tint[k], blend * tint[3]),
                c[k],
                fill,
            );
            let lit = if shading == 0 {
                base
            } else if spectral {
                (ambient + intensity * d * diffuse[k]) * base
                    + intensity * gloss * shine * specular[k]
            } else {
                base + intensity
                    * slope.length()
                    * (0.3 * d * diffuse[k] + gloss * specular[k] * if soft { d } else { shine })
            };
            pixel[k] = (mix(c[k], lit, gain).clamp(0., 1.) * pixel[3] as f32).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use serde_json::json;
    fn chart() -> RgbaImage {
        RgbaImage::from_fn(65, 65, |x, y| Rgba([x as u8 * 3, y as u8 * 3, 32, 255]))
    }
    fn grid() -> Grid {
        let canvas = Vec2::splat(65.);
        Grid {
            canvas,
            origin: Vec2::ZERO,
            unit: 1.,
            fps: 24.,
            content: eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, canvas),
        }
    }
    fn effect(key: &str, parameters: serde_json::Value) -> Effect {
        Effect {
            id: "test".into(),
            effect_type: key.to_owned(),
            enabled: true,
            strength: 1.,
            parameters: serde_json::from_value(parameters).unwrap(),
            keyframes: Default::default(),
        }
    }
    #[test]
    fn optics_displacementmap() {
        let bg = chart();
        let mut mask = RgbaImage::from_pixel(65, 65, Rgba([255, 0, 0, 255]));
        mask[(6, 12)] = Rgba([0, 255, 0, 255]);
        let e = effect("displacementmap", json!({"offset":[5,3],"edges":3}));
        backdrop(&mut mask, &bg, &e, 0., grid());
        assert_eq!(mask[(6, 12)], bg[(6, 9)]);
        assert_eq!(mask[(1, 12)], bg[(61, 12)]);
        assert_eq!(mask[(17, 12)], bg[(12, 12)]);
    }
    #[test]
    fn optics_polardisplacement() {
        let bg = chart();
        let mut mask = RgbaImage::from_pixel(65, 65, Rgba([255, 0, 0, 255]));
        mask[(32, 42)] = Rgba([0, 255, 0, 255]);
        let e = effect("polardisplacement", json!({"angle":90,"reach":4}));
        backdrop(&mut mask, &bg, &e, 0., grid());
        assert_eq!(mask[(42, 32)], bg[(32, 22)]);
        assert_eq!(mask[(32, 42)], bg[(32, 38)]);
        assert_eq!(mask[(32, 32)], bg[(32, 32)]);
    }
    #[test]
    fn optics_glass() {
        let bg = chart();
        let red = Rgba([255, 0, 0, 255]);
        let mut mask = RgbaImage::from_fn(65, 65, |x, _| if x >= 20 { red } else { Rgba([0; 4]) });
        let mut e = effect("glass", json!({"radius":0,"tint":0,"intensity":0}));
        let mut refracted = mask.clone();
        backdrop(&mut refracted, &bg, &e, 0., grid());
        assert_eq!(refracted[(19, 32)], Rgba([0; 4]));
        assert_eq!(refracted[(28, 32)], bg[(28, 32)]);
        assert!(refracted[(20, 32)][0] > bg[(20, 32)][0]);
        e.parameters.insert("fill".into(), 1.into());
        backdrop(&mut mask, &bg, &e, 0., grid());
        assert_eq!(mask[(20, 32)], red);
    }
    #[test]
    fn optics_ominoglass() {
        let bg = chart();
        let mut mask = RgbaImage::from_pixel(65, 65, Rgba([0, 128, 0, 128]));
        let mut e = effect("ominoglass", json!({"shading":0,"samples":7,"bevel":0}));
        backdrop(&mut mask, &bg, &e, 0., grid());
        assert_eq!(mask[(32, 32)], Rgba([48, 48, 16, 128]));
        e.parameters.insert("blend".into(), 1.into());
        e.parameters.insert("color".into(), json!("#ff0000ff"));
        backdrop(&mut mask, &bg, &e, 0., grid());
        assert_eq!(mask[(32, 32)], Rgba([0, 0, 128, 128]));
    }
    #[test]
    fn optics_fractalwarp() {
        let src = chart();
        let mut e = effect("fractalwarp", json!({"strength":0}));
        assert_eq!(render(&src, &e, 0., grid()), src);
        e.parameters.insert("strength".into(), json!(0.35));
        let a = render(&src, &e, 0., grid());
        assert_eq!(a, render(&src, &e, 24., grid()));
        e.parameters.insert("strength".into(), json!(-0.35));
        let b = render(&src, &e, 0., grid());
        assert!((a[(32, 32)][0] as i32 - b[(32, 32)][0] as i32).abs() > 1);
        for c in 0..2 {
            assert_eq!(a[(32, 32)][c] as u16 + b[(32, 32)][c] as u16, 192);
        }
    }
    #[test]
    fn optics_bend() {
        let src = chart();
        let e = effect("bend", json!({"origin":0,"amount":90,"start":0.5}));
        let dst = render(&src, &e, 0., grid());
        assert_eq!(dst[(16, 32)], src[(16, 32)]);
        // The centerline 20 px past the hinge curves towards negative Y.
        let mapped = dst[(51, 27)];
        assert!(
            mapped[0].abs_diff(156) < 3 && mapped[1].abs_diff(96) < 3,
            "{mapped:?}"
        );
    }
    #[test]
    fn optics_curl() {
        let src = chart();
        let e = effect("curl", json!({"radius":1,"offset":0.5}));
        let dst = render(&src, &e, 0., grid());
        assert_eq!(dst[(20, 44)], src[(20, 44)]);
        // A quarter revolution uses a quarter of the 65-pixel strip.
        let mapped = dst[(42, 22)];
        assert!(
            mapped[0].abs_diff(145) < 3 && mapped[1].abs_diff(96) < 3,
            "{mapped:?}"
        );
        assert_eq!(dst[(62, 62)][3], 0);
    }
}
