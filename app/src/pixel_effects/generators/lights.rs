use super::*;

pub(super) fn star(l: &Layer) -> RgbaImage {
    let flare = fx::key(l.e) == "lensflare";
    let position = if flare {
        l.uv("center", [0.75, 0.25])
    } else {
        l.uv("position", [0.5, 0.5])
    };
    let radius = l.v("radius", if flare { 1. } else { 0.3 }) * l.side;
    let power = l.v("brightness", 3.);
    let shine = l.v("shine", if flare { -0.8 } else { -0.1 });
    let color = l.tint("color", 0xff2d1ef6);
    let points = l.v("points", if flare { 6. } else { 5. }).round();
    let alpha = l.v("alpha", 1.);
    let mode = l.v(if flare { "blendMode" } else { "blend" }, 2.) as i32;
    let standard = if flare {
        l.v("style", 1.) >= 0.5
    } else {
        l.yes("edgeStyle")
    };
    let ghost_scale = if l.yes("importProfile") { 0.7 } else { 1. };
    l.draw(false, |p, c| {
        if radius == 0. || power == 0. {
            return c;
        }
        let d = (p - position) / radius;
        let r = d.length();
        let sharp = if standard { 12. } else { 6. };
        let angle = (d.angle() + TAU * 0.25) * points;
        let spoke = if points > 0. {
            (-sharp * (1. - angle.cos()) * r * 4.).exp()
        } else {
            0.
        };
        let scale = (shine * 0.65).exp() * if flare { 0.6 } else { 1. };
        let light = power * ((-r * 12. / scale).exp() + 0.28 * spoke * (-r * 3. / scale).exp());
        let mut ink = map_rgb(color, |v, _| v * light + (light - 0.65).max(0.) * 0.75);
        if flare {
            let halo = 0.15 * power * (-(r - 0.26).abs() * 48.).exp();
            for (i, (place, size)) in [(0.7, 0.045), (-0.23, 0.085), (-0.55, 0.036), (-1.2, 0.15)]
                .into_iter()
                .enumerate()
            {
                let q = (p - position * place * ghost_scale).length() / (radius.abs() * size);
                let weight =
                    power * (0.09 * (-(q - 1.).abs() * 12.).exp() + 0.045 * ramp(1. - q, 0.25));
                ink = map_rgb(ink, |v, k| {
                    v + weight * color[(k + i) % 3] + halo * 0.25 * color[k]
                });
            }
        }
        let intensity = ink[0].max(ink[1]).max(ink[2]).max(1e-6);
        paint(
            c,
            map_rgb(ink, |x, _| x / intensity.min(1.)),
            alpha * intensity.min(1.),
            mode,
        )
    })
}

pub(super) fn beam(l: &Layer) -> RgbaImage {
    let start = l.pair("from", [-150., 100.]) * l.g.unit;
    let end = l.pair("to", [150., -100.]) * l.g.unit;
    let axis = end - start;
    let length = axis.length().max(0.001);
    let tangent = axis / length;
    let normal = tangent.rot90();
    let width = l.v("width", 6.) * l.g.unit * 0.5;
    let spread = l.v("spread", 40.) * l.g.unit;
    let halo_width = l.v("haloWidth", 40.) * l.g.unit;
    let progress = l.v("progress", 1.);
    let span = l.v("span", 1.);
    let from = (progress - span * if l.yes("style") { 0.5 } else { 1. }).max(0.);
    let to = (progress + span * if l.yes("style") { 0.5 } else { 0. }).min(1.);
    let blur = l.v("blur", 0.);
    let wiggle = l.v("wiggle", 0.3);
    let waves = l.v("frequency", 6.);
    let time = l.v("evolution", 0.);
    let dim = l.v("dim", 0.4);
    let opacity = l.v("opacity", 1.);
    let glow = l.v("glow", 1.2);
    let halo = l.v("halo", 0.5);
    let core_ink = l.tint("color1", 0xffff77ff);
    let glow_ink = l.tint("color", 0xff4da6ff);
    let halo_ink = l.tint("haloColor", 0xff2b5cff);
    let flicker = l.v("fstr", 0.02);
    let frequency = l.v("freq", 15.);
    let variation = l.v("vstr", 0.02);
    let freq = l.v("vfreq", 30.);
    let phase = l.v("vphase", 0.);
    let random = l.v("randness", 0.);
    let mode = match l.v("blend", 0.) as i32 {
        0 => 6,
        1 => 2,
        3 => 1,
        _ => 0,
    };
    if to <= from || opacity <= 0. {
        return l.src.clone();
    }
    l.draw(false, |p, c| {
        let u = (p - start).dot(tangent) / length;
        let t = u.clamp(from, to);
        let offset = width * wiggle * (TAU * (t * waves + time)).sin() * 4. * t * (1. - t);
        let dist = if axis.length_sq() == 0. {
            (p - start).length()
        } else {
            ((p - start).dot(normal) - offset).hypot((u - t) * length)
        };
        let pulse = 1. + flicker * (2. * smooth_noise3(t * frequency, time * 3., 0., 93) - 1.);
        let pattern = mix(
            (TAU * (t * freq + phase + time)).sin(),
            2. * smooth_noise3(t * freq, time, 0., 35) - 1.,
            random,
        );
        let w = width * (1. + variation * pattern) * pulse;
        let distance = (dist - w).max(0.);
        let body = ramp(w - dist, 1. + blur * width * 2.);
        let around = glow * pulse * (-4. * distance / spread.max(0.01)).exp();
        let fringe = halo * pulse * (-distance / halo_width.max(0.01)).exp();
        let base = map_rgb(c, |x, _| x * (1. - dim));
        let mist = paint(base, halo_ink, fringe, mode);
        let rim = paint(mist, glow_ink, around, mode);
        gradient(c, paint(rim, core_ink, body, mode), opacity)
    })
}

pub(super) fn lightning(l: &Layer) -> RgbaImage {
    let start = l.uv("from", [0.5, 0.05]);
    let end = l.uv("to", [0.5, 0.95]);
    let length = (end - start).length().max(0.001);
    let tangent = (end - start) / length;
    let width = (l.v("width", 4.) * l.g.unit * 0.5).max(0.05);
    let roughness = l.v("jag", 0.15) * length;
    let seed = l.seed();
    let time = l.v("evolution", 0.);
    let count = l.v("count", 6.).round().clamp(1., 9.) as usize;
    let octaves = l.v("octaves", 3.).round().clamp(1., 5.) as usize;
    let smooth = l.yes("smooth");
    let color = l.tint("color", 0xff80a0ff);
    let glow_color = l.tint("color2", 0xffff0000);
    let branch_color = l.tint("color3", 0xff00ff00);
    let limit = l.v("limit", 0.5);
    let intensity = l.v("intensity", 1.);
    let core = l.v("core", 1.);
    let glow = l.v("glow", 1.);
    let alpha = l.v("alpha", 1.);
    let mode = l.v("blendMode", 2.) as i32;
    // Displace on a shared grid so every fork attaches to a vertex on the bolt.
    const SEGMENTS: usize = 128;
    let mut bolts = Vec::<[f32; SEGMENTS + 1]>::new();
    for b in 0..count {
        let offset = std::array::from_fn(|i| {
            let t = i as f32 / SEGMENTS as f32;
            let mut noise = 0.;
            for k in 0..octaves {
                let freq = (1 << k) as f32;
                noise += (2.
                    * smooth_noise3(t * freq * 7., time * 1.5, b as f32 + 0.41, seed ^ k as u32)
                    - 1.)
                    / freq;
            }
            let height = roughness * noise * 4. * t * (1. - t);
            if b == 0 {
                height
            } else {
                let join = 0.12 + 0.48 * fx::noise(b as i32, 12, seed);
                mix(bolts[0][i], height, ((t - join) * 9.).clamp(0., 1.))
            }
        });
        bolts.push(offset);
    }
    l.draw(false, |p, c| {
        let u = (p - start).dot(tangent);
        let t = (u / length).clamp(0., 1.);
        let j = t * SEGMENTS as f32;
        let idx = (j as usize).min(SEGMENTS - 1);
        let v = (p - start).dot(tangent.rot90());
        let mut best = 0f32;
        let mut aura = 0f32;
        let mut branch = false;
        for (b, path) in bolts.iter().enumerate() {
            let fraction = j - idx as f32;
            let pos = mix(
                path[idx],
                path[idx + 1],
                if smooth {
                    ramp(fraction - 0.5, 1.)
                } else {
                    fraction
                },
            );
            let dist = if start == end {
                (p - start).length()
            } else {
                (v - pos).hypot(u - t * length)
            };
            let r = dist / width;
            let power = if b == 0 {
                1.
            } else {
                0.6 * ramp(smooth_noise3(t * 5., time, b as f32, seed) - limit, 0.45)
            };
            let line = power * ramp(core - r, if smooth { 1.7 } else { 0.6 });
            if line > best {
                best = line;
                branch = b > 0;
            }
            aura = aura.max(power * (-r * 0.32).exp() * glow);
        }
        let amount = (intensity * (best + 0.65 * aura)).clamp(0., 1.);
        let ink = gradient(
            if branch { branch_color } else { color },
            glow_color,
            0.3 * aura,
        );
        let bright = map_rgb(ink, |x, _| mix(x, 1., best * 0.86));
        match mode {
            4 => paint(c, bright, alpha * amount, 12),
            5 => gradient(
                c,
                [bright[0], bright[1], bright[2], bright[3] * amount * c[3]],
                alpha,
            ),
            _ => paint(c, bright, alpha * amount, mode),
        }
    })
}
