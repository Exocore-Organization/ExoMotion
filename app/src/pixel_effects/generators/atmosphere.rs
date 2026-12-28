use super::*;

pub(super) fn noise_field(l: &Layer) -> RgbaImage {
    let clouds = fx::key(l.e) == "clouds";
    let stretch = l.pair("stretch", [1., 1.]).max(Vec2::splat(0.01));
    let scale = (l.side * l.v("scale", 1.) / 4.).max(0.01);
    let offset = l.pair("offset", [0.; 2]) * l.g.unit;
    let parallax = l.pair("parallax", [0.; 2]) * l.g.unit;
    let seed = l.seed();
    let a = l.tint("color1", 0xff000000);
    let b = l.tint("color2", 0xffffffff);
    let alpha = l.v("alpha", 1.);
    let mode = l.v("blend", 0.) as i32;
    let octaves = l.v("octaves", 6.).round().clamp(1., 9.) as usize;
    let intensity = l.v("intensity", if clouds { 0.5 } else { 1. });
    let bias = l.v("bias", 0.);
    let contrast = l.v("contrast", 2.6);
    let evolution = l.v("evolution", 0.);
    let standard = l.v("style", 1.) >= 0.5;
    let persistence = if l.yes("alight") { 0.63 } else { 0.5 };
    l.draw(false, |p, c| {
        let mut sum = 0.;
        let mut weight = 0.;
        let mut amp = 1.;
        let mut freq = 1.;
        for k in 0..octaves {
            // Very small scales and high octave counts can exceed the signed
            // integer lattice used by smooth_noise3 on long, narrow textures.
            let q = (((p - offset) * freq - parallax) / (scale * stretch))
                .clamp(Vec2::splat(-1e9), Vec2::splat(1e9));
            let n = smooth_noise3(
                q.x,
                q.y,
                evolution * (1. + k as f32 * 0.25),
                seed ^ ((k + 1) as u32).wrapping_mul(0x2181dc5),
            );
            sum += amp
                * if clouds {
                    n
                } else if standard {
                    (n * 2. - 1.).abs()
                } else {
                    n
                };
            weight += amp;
            freq *= 2.;
            amp *= persistence;
        }
        let level = if clouds {
            ramp(sum / weight + intensity - 1., 1.5 / contrast.max(0.01))
        } else {
            (sum / weight + bias).max(0.).powf(1. / intensity.max(0.01))
        };
        paint(c, gradient(a, b, level), alpha, mode)
    })
}

pub(super) fn iridescence(l: &Layer) -> RgbaImage {
    let scale = l.v("FREQ", 2.) / (l.side * l.v("scale", 1.)).max(0.01);
    let offset = l.pair("POS", [0.; 2]) * l.g.unit;
    let smooth = l.v("SMOOTHNESS", 0.);
    let distance = l.v("LACUNARITY", 5.);
    let strength = l.v("AMP", -0.5);
    let lum = l.v("LUMA", 1.);
    let seed = l.seed();
    let t = l.v("evolution", 0.);
    let shift = l.v("shift", 0.);
    let saturation = l.v("saturation", 0.6);
    let alpha = l.v("alpha", 0.8);
    let mode = l.v("blend", 0.) as i32;
    l.draw(false, |p, c| {
        let q = (p - offset) * scale;
        let field = |q: Vec2, k| smooth_noise3(q.x, q.y, t, seed ^ k) - 0.5;
        let warp = vec2(field(q, 17), field(q, 29)) * strength;
        let film = field(q + warp, 43) + field((q + warp) * distance, 73) * (0.25 - smooth);
        let h = (film * 2. + shift) * TAU;
        let ink = map_rgb([1.; 4], |_, i| {
            lum * (0.56 + 0.44 * saturation * (h - i as f32 * TAU / 3.).cos())
        });
        paint(c, ink, alpha, mode)
    })
}

pub(super) fn volume(l: &Layer) -> RgbaImage {
    let [x, y, z] =
        fx::wheel(l.e, "camera", l.f, [0., 100., -100.]).map(|v| v.clamp(-1e7, 1e7) * 0.01);
    let density = l.v("densityParam", 0.);
    let seed = l.seed();
    let fill = l.v("fill", 0.);
    let shadow = l.tint("shadowColor", 0xff000000);
    let light = l.tint("lightColor", 0xffffffff);
    let mass = |q: Vec2, z: f32| {
        let coarse = smooth_noise3(q.x, q.y, z, seed ^ 0xdd);
        let detail = smooth_noise3(q.x * 2.4, q.y * 2.4, z * 2.4, seed ^ 0x246e);
        (0.7 * coarse + 0.3 * detail - 0.48 + 0.45 * density).max(0.)
    };
    l.draw(false, |p, c| {
        let uv = p / l.side;
        let mut transmittance = 1.;
        let mut radiance = 0.;
        // Front-to-back absorption. A light-facing density sample gives each
        // cloud an illuminated rim and a shaded interior.
        for i in 0..16 {
            let depth = 0.5 + i as f32 * 0.22;
            let q = vec2(x, y) + uv * (1. + depth);
            let fog = mass(q, z + depth);
            if fog <= 0. {
                continue;
            }
            let blocked = mass(q - vec2(0.12, 0.22), z + depth + 0.06);
            let shade = (0.62 + 2.8 * (fog - blocked) - 0.85 * fog).clamp(0., 1.);
            let opacity = 1. - (-fog * 1.7).exp();
            radiance += transmittance * opacity * shade;
            transmittance *= 1. - opacity;
            if transmittance < 0.005 {
                break;
            }
        }
        let coverage = 1. - transmittance * (1. - fill);
        paint(
            c,
            gradient(shadow, light, radiance / coverage.max(1e-6)),
            coverage,
            0,
        )
    })
}

pub(super) fn stars(l: &Layer) -> RgbaImage {
    let simple = fx::key(l.e) == "simplestarfield";
    let offset = l.pair(if simple { "position" } else { "offset" }, [0.; 2]) * l.g.unit;
    let zoom = l.v("scale", if simple { 1. } else { 0.3 });
    let depth = l.v("depth", 0.) / 500.;
    let feather = l.v("feather", 0.) * l.g.unit;
    let amount = l.v("amount", 25.);
    let size = l.v("starSize", 0.5);
    let block = l.yes("style");
    let ink = l.tint("color", 0xffffffff);
    let alpha = l.v("alpha", 1.);
    let power = l.v("brightness", if simple { 1. } else { 0.015 });
    let dark = l.v("darkMatter", 0.3);
    let mode = match l.v("blend", 2.) as i32 {
        1 => 6,
        3 => 1,
        4 => 12,
        m => m,
    };
    l.draw(false, |p, c| {
        let mut light = 0.;
        let layers = if simple { 5 } else { 9 };
        for i in 0..layers {
            let z = (i as f32 / layers as f32 + depth + 0.08).rem_euclid(1.);
            let scale = zoom * (0.42 + 1.8 * z);
            let pitch = (l.side * scale * if simple { 0.13 } else { 0.19 }).max(0.5);
            let q = (p - offset * (0.24 + z * z)) / pitch;
            let at = q.floor();
            let rnd = |k: u32| {
                fx::noise(
                    at.x as i32,
                    at.y as i32,
                    k ^ ((i + 1) as u32).wrapping_mul(0xa81ab33),
                )
            };
            if simple && rnd(321) * 100. >= amount {
                continue;
            }
            let pos = at + vec2(0.16 + 0.68 * rnd(11), 0.16 + 0.68 * rnd(43));
            let delta = (pos - q).abs() * pitch;
            let distance = if block {
                delta.max_elem()
            } else {
                delta.length()
            };
            let intensity = rnd(29);
            if simple {
                let radius = size * (0.6 + intensity) * scale * l.g.unit;
                let shape = ramp(radius - distance, 1. + feather);
                light += shape * (0.3 + 0.7 * intensity) * (1. - (2. * z - 1.).powi(4));
            } else {
                let radius = (0.15 + intensity.powi(4)) * scale * 2.5 * l.g.unit;
                let spot = 1. / (1. + (distance / radius.max(0.01)).powi(2));
                light += spot * (0.2 + 0.8 * intensity);
            }
        }
        if simple {
            let mask = if size > 0. { light * power } else { 0. };
            paint(c, ink, mask * alpha, mode)
        } else {
            let q = (p - offset * 0.1) / (l.side * zoom).max(0.01);
            let dust = smooth_noise3(q.x, q.y, 0.3, 847);
            let cloud = smooth_noise3(q.x * 3., q.y * 3., 0.1, 56);
            let veil = (-dark * 3. * (1. - dust)).exp();
            map_rgb(c, |_, i| {
                let nebula = [0.4 * cloud, 0.2 + 0.1 * dust, 0.45 * dust + 0.1][i];
                power * veil * (light * 80. + nebula * 12.)
            })
        }
    })
}
