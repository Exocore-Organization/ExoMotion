use super::*;

pub(super) fn tunnel(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let phase = v("phase", 0.);
    let depth = v("depth", 0.3);
    let fog = v("fog", 1.);
    let color = fx::tint(e, "fogColor", f, 0xff000000);
    let twirl = v("twirl", 0.) / 360.;
    let wrap = v("wrap", 2.);
    let mut tex = Texture::new(src, e, f, g);
    tex.crop = v("crop", 0.995);
    let mid = g.content.center().to_vec2();
    let radius = g.content.size().min_elem() * 0.5;
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32 + 0.5, y as f32 + 0.5) - mid;
        let z = depth * radius / p.length().max(0.25);
        let angle = p.y.atan2(p.x) / TAU + 0.5;
        let mut c = tex.lookup(vec2(angle * wrap + twirl * z, z - phase));
        let fade = (1. - (-fog * z).exp()) * color[3];
        for i in 0..3 {
            c[i] = mix(c[i], color[i] * c[3], fade);
        }
        bytes(c)
    })
}
struct Paint(Pixel, f32, i32);
impl Paint {
    fn apply(&self, p: &mut Pixel, k: f32) {
        let t = (k * self.0[3] * self.1).clamp(0., 1.);
        let a = p[3];
        if a < 0.001 {
            return;
        }
        for (i, c) in p[..3].iter_mut().enumerate() {
            *c = mix(*c, a * blend(*c / a, self.0[i], self.2), t);
        }
    }
}

// A flat sheet, a half-cylinder and a reversed flat sheet meet with
// matching tangents. Both inverse solutions contribute near the fold.
pub(super) fn curl(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k: &str, d| fx::value(e, k, f, d);
    let progress = v("progress", 0.4);
    if progress <= 0. {
        return src.clone();
    }
    let (s, c) = v("angle", 38.).to_radians().sin_cos();
    let dir = vec2(c, s);
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut extend = |p: Vec2| {
        let q = p.dot(dir);
        lo = lo.min(q);
        hi = hi.max(q);
    };
    if v("follow", 1.) >= 0.5 {
        for (x, y, pix) in src.enumerate_pixels() {
            if pix[3] > 0 {
                extend(vec2(x as f32, y as f32));
            }
        }
    } else {
        let rect = g.content;
        for p in [
            rect.left_top(),
            rect.left_bottom(),
            rect.right_top(),
            rect.right_bottom(),
        ] {
            extend(p.to_vec2() - Vec2::splat(0.5));
        }
    }
    if !lo.is_finite() {
        return src.clone();
    }
    let radius = (g.content.size().min_elem() * v("radius", 0.1)).max(0.1);
    let crease = hi - progress * ((hi - lo) + PI * radius) * 0.5;
    let paint = |name: &str, tint, opacity, mode| {
        Paint(
            fx::tint(e, &format!("{name}Color"), f, tint),
            v(&format!("{name}Alpha"), opacity),
            v(&format!("{name}BlendMode"), mode) as i32,
        )
    };
    let back = paint("back", 0xff888888, 1., 1.);
    let shine = paint("shine", 0xffffffff, 1., 2.);
    let shadow = paint("dropShadow", 0xff000000, 0.8, 0.);
    let front = paint("frontShadow", 0xffffffff, 1., 2.);
    let alpha = v("alpha", 1.);
    let gloss = v("shineSpec", 30.);
    let soft = v("softDropShadow", 1.) >= 0.5;
    let blur = v("strength", 0.1) * radius;
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32);
        let d = p.dot(dir) - crease;
        if d > radius {
            return Rgba([0; 4]);
        }
        let theta = (d / radius).clamp(0., 1.).asin();
        let mut base = if d <= 0. {
            src[(x, y)].0.map(f32::from)
        } else {
            let mut pixel = sample(src, p + dir * (radius * theta - d));
            front.apply(&mut pixel, 0.55 * (1. - theta.cos()));
            shine.apply(&mut pixel, (theta - PI * 0.25).cos().max(0.).powf(gloss));
            pixel
        };
        let reverse = radius * (PI - theta) - d.min(0.);
        let q = p + dir * (reverse - d);
        let mut top = sample(src, q);
        let shadow_pos = q - dir * (radius * 0.4);
        let mask = if soft {
            [Vec2::ZERO, dir, -dir, dir.rot90(), -dir.rot90()]
                .iter()
                .map(|&off| sample(src, shadow_pos + off * blur)[3])
                .sum::<f32>()
                / 5.
        } else {
            sample(src, shadow_pos)[3]
        };
        shadow.apply(&mut base, mask / 255.);
        back.apply(&mut top, 1.);
        shine.apply(&mut top, (theta - PI * 0.35).cos().max(0.).powf(gloss));
        let remaining = 1. - alpha * top[3] / 255.;
        bytes(std::array::from_fn(|i| {
            top[i] * alpha + base[i] * remaining
        }))
    })
}
