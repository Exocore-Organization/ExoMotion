//! Point-up hexagons. One unit separates horizontal neighbors. The second
//! lattice is displaced by half the rectangular period along both axes.
use super::{
    fx,
    kernels::{bytes, mix, ramp, rotate, sample, straight},
    Effect, Grid, RgbaImage,
};
use eframe::egui::{vec2, Vec2};
use std::f32::consts::TAU;

const ROW: f32 = 0.866_025_4;

fn nearest(p: Vec2) -> (Vec2, i32, i32) {
    let period = vec2(1., 2. * ROW);
    let a = (p / period).round() * period;
    let b = ((p / period).floor() + Vec2::splat(0.5)) * period;
    let hub = if (p - a).length_sq() <= (p - b).length_sq() {
        a
    } else {
        b
    };
    let row = (hub.y / ROW).round();
    (p - hub, (hub.x - 0.5 * row).round() as i32, row as i32)
}

fn paint(base: f32, ink: f32, mode: u8) -> f32 {
    match mode {
        1 => base * ink,
        2 => base + ink - base * ink,
        3 => (base + ink).min(1.),
        5 if base < 0.5 => 2. * base * ink,
        5 => 1. - 2. * (1. - base) * (1. - ink),
        _ => ink,
    }
}

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let v = |id, d| fx::value(e, id, f, d);
    let flag = |id| v(id, 0.) >= 0.5;
    let array = key == "hexgrid";
    let tile = key == "hexagontiling";
    let screen = flag("screenSpace");
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let size = g.content.size().max(Vec2::splat(1.));
    let anchor = if screen {
        g.canvas * 0.5 - g.origin - Vec2::splat(0.5)
    } else {
        center
    };
    let origin = anchor + Vec2::from(fx::pair(e, "position", f, [0.; 2])) * g.unit;
    let side = if screen { g.canvas } else { size }.min_elem().max(1.);
    let stretch = if array || tile {
        vec2(v("stretch", 1.), 1.)
    } else {
        Vec2::from(fx::pair(e, "stretch", f, [1.; 2]))
    };
    let pitch =
        (stretch * (side * 0.01 * v("size", if tile { 30. } else { 10. }))).max(Vec2::splat(0.01));
    let axis = Vec2::angled(v("angle", 0.).to_radians());
    let normal = vec2(-axis.y, axis.x);
    let gap = v("lineWidth", if tile { 0.05 } else { 0.1 });
    let feather = v("feather", 0.05);
    let mask = flag("maskToLayer");
    let seed = v("seed", 0.).to_bits();
    let shift = v("strength", 0.1) * side;
    let rotation = v("rotate", 45.).to_radians();
    let swirl = v("warpAngle", 0.).to_radians();
    let random = v("twirl", 0.).to_radians();
    let crop = v("texCrop", 1.).max(0.005);
    let twirl = v("texTwirl", 0.).to_radians();
    let wrap = v("edgeMode", 1.) >= 0.5;
    let colors = [
        fx::tint(e, "color1", f, 0xff0000ff),
        fx::tint(e, "color2", f, 0xffff0000),
        fx::tint(e, "color3", f, 0xff00ff00),
    ];
    let coloring = v("colorMode", 1.) as u8;
    let opacity = v("alpha", 1.);
    let blend = v("blendMode", 0.) as u8;
    let shrink = flag("alphaScale");
    let copy = flag("copyAlpha");
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let base = src[(x, y)];
        if (array || mask) && base[3] == 0 {
            return base;
        }
        let p = vec2(x as f32, y as f32);
        let d = p - origin;
        let (local, q, r) = nearest(vec2(d.dot(axis), d.dot(normal)) / pitch);
        let offset = axis * (local.x * pitch.x) + normal * (local.y * pitch.y);
        let hub = p - offset;
        let hash = || fx::noise(q, r, seed ^ 0xa25f49b1);
        let coverage = |factor: f32| {
            let a = local.abs();
            let extent = (2. * a.x).max(a.x + 2. * ROW * a.y);
            if gap >= 1. || factor <= 0. {
                0.
            } else {
                ramp((1. - gap) * factor - extent, feather)
            }
        };
        let mut c = match key {
            "hexagontilerotate" => {
                let theta = rotation + swirl * local.length() * 2. + random * (2. * hash() - 1.);
                sample(src, hub + rotate(offset, -theta))
            }
            "hexagontileshift" => sample(src, p - Vec2::angled(hash() * TAU) * shift),
            "hexagontiling" => {
                let mut uv = rotate(local, -twirl * local.length() * 2.) * crop;
                if wrap {
                    uv -= (uv + Vec2::splat(0.5)).floor();
                } else if uv.abs().max_elem() > 0.5 {
                    return image::Rgba([0; 4]);
                }
                let alpha = coverage(1.);
                sample(src, center + uv * (size - Vec2::ONE)).map(|v| v * alpha)
            }
            "hexgrid" => {
                let source = straight(base);
                let cell = if coloring == 0 || shrink || copy {
                    sample(src, hub)
                } else {
                    [255.; 4]
                };
                let a = cell[3] / 255.;
                let sector =
                    |n: f32| ((local.y.atan2(local.x) / TAU).rem_euclid(1.) * n).floor() as usize;
                let ink = match coloring {
                    0 => [
                        cell[0] / cell[3].max(1.),
                        cell[1] / cell[3].max(1.),
                        cell[2] / cell[3].max(1.),
                        1.,
                    ],
                    2 => colors[r.rem_euclid(2) as usize],
                    3 => colors[(q - r).rem_euclid(3) as usize],
                    4 => colors[sector(3.) % 3],
                    5 => colors[sector(6.) % 3],
                    6 => colors[(sector(5.) + (q + r).rem_euclid(3) as usize) % 3],
                    _ => colors[0],
                };
                let amount = opacity
                    * ink[3]
                    * coverage(if shrink { a } else { 1. })
                    * if copy { a } else { 1. };
                if blend == 4 {
                    return bytes(base.0.map(|v| v as f32 * (1. - amount)));
                }
                let mut out = base;
                for i in 0..3 {
                    out[i] = (mix(source[i], paint(source[i], ink[i], blend), amount)
                        * base[3] as f32)
                        .round() as u8;
                }
                return out;
            }
            _ => unreachable!(),
        };
        if mask {
            c = c.map(|v| v * (base[3] as f32 / 255.));
        }
        bytes(c)
    })
}
