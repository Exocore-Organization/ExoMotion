//! Patterns are evaluated at pixel centers in the original layer or composition.
//! Padding introduced by another effect must not move the grid or noise field.
use super::kernels::{color, luminance, map_rgb, mix, ramp, shade_all, straight};
use super::{fx, Effect, Grid, RgbaImage};
use eframe::egui::{vec2, Vec2};

pub(super) fn apply(src: &mut RgbaImage, e: &Effect, f: f32, g: Grid) -> bool {
    let key = fx::key(e);
    let val = |k, d| fx::value(e, k, f, d);
    let flag = |k| val(k, 0.) >= 0.5;
    let pair = |id, d| Vec2::from(fx::pair(e, id, f, [d; 2]));
    let tint = |id, d| fx::tint(e, id, f, d);
    match key {
        "channelmixer" => {
            let rows = [
                tint("rmix", 0xffff0000),
                tint("gmix", 0xff00ff00),
                tint("bmix", 0xff0000ff),
            ];
            let gamma = val("gamma", 1.).max(0.01).recip();
            let offset = val("offset", 0.);
            shade_all(src, |c| {
                map_rgb(c, |_, i| {
                    let row = rows[i];
                    (row[0] * c[0] + row[1] * c[1] + row[2] * c[2] + offset)
                        .max(0.)
                        .powf(gamma)
                })
            });
        }
        "replacecolor" | "spotcolor" => {
            let spot = key == "spotcolor";
            let target = tint(if spot { "color" } else { "oldcolor" }, 0xffff0000);
            let new = tint("newcolor", 0xff0000ff);
            let threshold = val("threshold", 0.25);
            let feather = val("feather", 0.25);
            let saturation = val("saturation", 0.);
            let choke = val("choke", 5.);
            let alpha = val("alpha", 1.) * new[3];
            let lock = flag("lockLuminance");
            shade_all(src, |c| {
                let y = luminance(c);
                let distance = ((c[0] - target[0]).powi(2)
                    + (c[1] - target[1]).powi(2)
                    + (c[2] - target[2]).powi(2))
                .sqrt();
                let weight = ramp(threshold + feather * 0.5 - distance, feather);
                if spot {
                    let sat = mix(saturation, 1., weight.powf(choke));
                    map_rgb(c, |x, _| mix(y, x, sat))
                } else {
                    let shift = if lock { y - luminance(new) } else { 0. };
                    // Preserve luminance without hard-clipping saturated colors.
                    let chroma = if lock {
                        new[..3].iter().fold(1f32, |s, &v| {
                            let d = v + shift - y;
                            s.min(if d > 0. {
                                (1. - y) / d
                            } else if d < 0. {
                                -y / d
                            } else {
                                1.
                            })
                        })
                    } else {
                        1.
                    };
                    map_rgb(c, |x, i| {
                        mix(x, mix(y, new[i] + shift, chroma), weight * alpha)
                    })
                }
            });
        }
        "grid" | "stripes" => {
            let grid = key == "grid";
            let anchor = if flag("screenSpace") {
                g.canvas * 0.5 - g.origin
            } else {
                g.content.center().to_vec2()
            };
            let anchor = anchor + pair("position", 0.) * g.unit;
            let side = g.canvas.min_elem();
            let pitch = if grid {
                side * val("spacing", 0.1)
            } else {
                side / val("amount", 10.).max(0.5)
            };
            let width = if grid {
                side * val("width", 0.005)
            } else {
                pitch * val("width", 0.5)
            };
            let smoothing = pitch * val("smoothing", 0.05);
            let axis = Vec2::angled(val("angle", 45.).to_radians());
            let phase = val("phase", 0.) * pitch;
            let paint = tint("color", 0xff2d1ef6);
            let clear = flag("punchout");
            let distance = |v: f32| (v - (v / pitch).round() * pitch).abs();
            for (x, y, pixel) in src.enumerate_pixels_mut().filter(|(_, _, p)| p[3] != 0) {
                let d = vec2(x as f32 + 0.5, y as f32 + 0.5) - anchor;
                let dist = if grid {
                    distance(d.x).min(distance(d.y))
                } else {
                    distance(d.dot(axis) + phase)
                };
                let amount = if width >= pitch {
                    1.
                } else {
                    ramp(width * 0.5 - dist, smoothing)
                };
                if clear {
                    pixel.0 = pixel.0.map(|x| (x as f32 * (1. - amount)).round() as u8);
                } else {
                    *pixel = color(map_rgb(straight(*pixel), |x, i| {
                        mix(x, paint[i], amount * paint[3])
                    }));
                }
            }
        }
        "noise" | "blocknoise" => {
            let block = key == "blocknoise";
            let amount = val("amount", 0.25);
            let size = if block {
                val("size", 20.) * pair("stretch", 1.)
            } else {
                Vec2::splat(1.)
            };
            let pitch = (size * g.unit).max(Vec2::splat(0.001));
            let anchor = g.content.min.to_vec2() + pair("position", 0.) * g.unit;
            let mono = flag("mono");
            let extreme = flag("extremes");
            let seed = val("seed", 0.).to_bits()
                ^ if flag("freeze") {
                    0
                } else {
                    (f.floor() as u32).wrapping_mul(0x9e3779b9)
                };
            let overshoot = val("overshoot", 2.);
            for (x, y, pix) in src.enumerate_pixels_mut().filter(|(_, _, p)| p[3] != 0) {
                let q = ((vec2(x as f32 + 0.5, y as f32 + 0.5) - anchor) / pitch).floor();
                *pix = color(map_rgb(straight(*pix), |base, i| {
                    let channel = if mono { 0 } else { i as u32 };
                    let value = fx::noise(
                        q.x as i32,
                        q.y as i32,
                        seed ^ channel.wrapping_mul(0x632be5ab),
                    );
                    let t = if extreme { value.round() } else { value };
                    mix(
                        base,
                        if block {
                            base * t * overshoot
                        } else {
                            0.5 + (t - 0.5) * overshoot
                        },
                        amount,
                    )
                }));
            }
        }
        "fractalridges" => {
            // A deterministic, continuous 3D value-noise field. Time occupies
            // the third axis so Evolution remains smooth while scrubbing.
            // The octave stack is a ridged multifractal rather than ordinary
            // FBM: each octave folds noise around zero and weights the sharper
            // crests more strongly.
            let scale = val("scale", 1.).clamp(0.01, 50.);
            let stretch = pair("stretch", 1.);
            let stretch = [stretch.x.clamp(0.01, 10.), stretch.y.clamp(0.01, 10.)];
            let intensity = val("intensity", 1.).clamp(0.1, 1.5);
            let evolution = val("evolution", 0.);
            let seed = (val("seed", 0.).clamp(0., 5.) * 100_000.).round() as u32;
            let octaves = val("octaves", 6.).round().clamp(1., 9.) as usize;
            let offset = pair("offset", 0.) / 500.;
            let parallax = pair("parallax", 0.) / 100.;
            let first = tint("color1", 0xff000000);
            let second = tint("color2", 0xffffffff);
            let alpha = val("alpha", 1.).clamp(0., 1.);
            let standard = val("style", 0.) >= 0.5;
            let min_side = g.content.size().min_elem().max(1.);

            for (x, y, pixel) in src.enumerate_pixels_mut().filter(|(_, _, p)| p[3] != 0) {
                let at = vec2(x as f32 + 0.5, y as f32 + 0.5);
                // Keep the field attached to the layer, independently of
                // intermediate texture padding from preceding effects.
                let local = (at - g.content.center().to_vec2()) / min_side;
                let mut p = vec2(local.x * stretch[0], local.y * stretch[1]) * scale * 3.0
                    + vec2(offset[0], offset[1]);
                let mut frequency = 1.0;
                let mut amplitude = 0.5;
                let mut previous = 1.0;
                let mut total = 0.0;
                let mut weight = 0.0;
                for octave in 0..octaves {
                    let n = smooth_noise3(
                        p.x * frequency,
                        p.y * frequency,
                        evolution * 0.12,
                        seed.wrapping_add((octave as u32).wrapping_mul(0x9e37_79b9)),
                    );
                    let ridge = (0.9 - (n * 2.0 - 1.0).abs()).max(0.0).powi(2);
                    let contribution = if standard {
                        ridge * amplitude * (1.0 + previous)
                    } else {
                        ridge * amplitude
                    };
                    total += contribution;
                    weight += amplitude * if standard { 2.0 } else { 1.0 };
                    previous = ridge;
                    p += vec2(parallax[0], parallax[1]);
                    frequency *= 2.0;
                    amplitude *= 0.5;
                }
                let ridge = (total / weight.max(1e-6))
                    .clamp(0.0, 1.0)
                    .powf(1.0 / intensity);
                let ink = [0, 1, 2].map(|i| mix(first[i], second[i], ridge));
                let base = straight(*pixel);
                let mix_amount = alpha * mix(first[3], second[3], ridge);
                *pixel = color([
                    mix(base[0], ink[0], mix_amount),
                    mix(base[1], ink[1], mix_amount),
                    mix(base[2], ink[2], mix_amount),
                    base[3],
                ]);
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn smooth_noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let smooth = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        v * v * (3.0 - 2.0 * v)
    };
    let (tx, ty, tz) = (
        smooth(x - ix as f32),
        smooth(y - iy as f32),
        smooth(z - iz as f32),
    );
    let mut plane = [0.0; 2];
    for dz in 0..2 {
        let row = |dy| {
            let a = fx::noise(
                ix,
                iy + dy,
                seed ^ ((iz + dz) as u32).wrapping_mul(0x85eb_ca6b),
            );
            let b = fx::noise(
                ix + 1,
                iy + dy,
                seed ^ ((iz + dz) as u32).wrapping_mul(0x85eb_ca6b),
            );
            a + (b - a) * tx
        };
        plane[dz as usize] = row(0) + (row(1) - row(0)) * ty;
    }
    plane[0] + (plane[1] - plane[0]) * tz
}
