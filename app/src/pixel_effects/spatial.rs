//! Raster-space filters consume the preceding pass, including its alpha.
use super::{
    fx,
    kernels::{bytes, color, gaussian, mix, ramp, sample},
    Effect, Grid, RgbaImage,
};
use eframe::egui::{vec2, Vec2};
use std::f32::consts::TAU;

pub(super) fn transform(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let delta = Vec2::from(fx::pair(e, "offset", f, [0.; 2])) * g.unit;
    let inv = Vec2::angled(-v("angle", 0.).to_radians()) / v("scale", 1.).max(0.01);
    let keep = v("mask", 0.) >= 0.5;
    let linear = v("sampling", 1.) >= 0.5;
    let alpha = v("alpha", 1.);
    let fill = v("fill", 0.);
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let local = vec2(x as f32, y as f32) - delta - center;
        let uv = center + inv * local.x - inv.rot90() * local.y;
        let texel = sample(src, if linear { uv } else { uv.round() });
        let base = src[(x, y)].0.map(f32::from);
        let behind = fill * (1. - texel[3] * alpha / 255.);
        let mask = if keep { base[3] / 255. } else { 1. };
        bytes(std::array::from_fn(|i| {
            (texel[i] * alpha + base[i] * behind) * mask
        }))
    })
}

pub(super) fn tiles(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let mode = v("sizing", 0.) as u8;
    let mirror = v("mirror", 0.) >= 0.5;
    let vertical = v("vertical", 0.) >= 0.5;
    let shift = v("offset", 0.);
    let crop = v("zoom", 1.).clamp(0.005, 20.);
    let inverse = Vec2::angled(-v("angle", 0.).to_radians());
    let turn = |p: Vec2| inverse * p.x - inverse.rot90() * p.y;
    let size = g.content.size().max(Vec2::splat(1.));
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let inset = if mode == 2 {
        v("sampleInset", 0.) * g.unit
    } else {
        0.
    };
    let half = (size * 0.5 - Vec2::splat(0.5 + inset)).max(Vec2::ZERO);
    let wrap = |t: f32| {
        if mirror {
            0.5 - ((t + 0.5).rem_euclid(2.) - 1.).abs()
        } else {
            (t + 0.5).rem_euclid(1.) - 0.5
        }
    };
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = vec2(x as f32, y as f32) - center;
        let mut tile = match mode {
            2 => p / size,
            1 => turn(p) / size / crop,
            _ => turn(p) / size * crop,
        };
        if vertical {
            tile.y -= (tile.x + 0.5).floor() * shift;
        } else {
            tile.x -= (tile.y + 0.5).floor() * shift;
        }
        let mut uv = vec2(wrap(tile.x), wrap(tile.y)) * size;
        if mode == 2 {
            uv = turn(uv) / crop;
            if (uv.abs() - size * 0.5).max_elem() > 0. {
                return image::Rgba([0; 4]);
            }
        }
        bytes(sample(src, center + uv.clamp(-half, half)))
    })
}

// Use the filtered coverage to round silhouettes. Keep the original
// unassociated color at every covered texel. Outside the shape only,
// the normalized neighboring colors supply the new edge.
pub(super) fn smooth_edges(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let sigma = fx::value(e, "strength", f, 0.02) * g.canvas.min_elem() * 0.1;
    let mask = fx::value(e, "mask", f, 0.) >= 0.5;
    let mut output = gaussian(src, sigma);
    for (blur, p) in output.pixels_mut().zip(src.pixels()) {
        let coverage = blur[3] as f32;
        let alpha = if mask {
            coverage.min(p[3] as f32)
        } else {
            coverage
        };
        let ink = if p[3] > 0 { p } else { &*blur };
        let gain = alpha / ink[3].max(1) as f32;
        *blur = bytes(ink.0.map(|t| t as f32 * gain));
    }
    output
}

#[derive(Clone, Copy, Default)]
struct Site {
    pos: Vec2,
    tone: f32,
}

// One orbiting point per lattice square. Each coordinate stays within
// 0.24 of the center. Even in a corner a site's distance is at most
// sqrt(2)*0.74, less than the 1.26 minimum outside the 3x3 neighborhood.
pub(super) fn cells(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let spacing = (g.canvas.min_elem() * v("cellScale", 1.) / 8.).max(1.);
    let seed = v("seed", 0.).to_bits();
    let phase = v("phase", 0.);
    let width = v("lineWidth", 0.);
    let a = fx::tint(e, "color1", f, 0xffffffff);
    let b = fx::tint(e, "color2", f, 0xff000000);
    let line = fx::tint(e, "lineColor", f, 0xff0000ff);
    let center = g.content.center().to_vec2() - Vec2::splat(0.5);
    let site = |x: i32, y: i32| {
        let tone = fx::noise(x, y, seed);
        let theta = TAU * (fx::noise(x, y, seed ^ 0xd89409) + phase);
        let radius = 0.08 + 0.16 * fx::noise(x, y, seed ^ 0x5523);
        Site {
            pos: vec2(x as f32, y as f32) + Vec2::angled(theta) * radius,
            tone,
        }
    };
    let mut cache = [Site::default(); 9];
    let mut last = (i32::MIN, i32::MIN);
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let alpha = src[(x, y)][3];
        if alpha == 0 {
            return image::Rgba([0; 4]);
        }
        let p = (vec2(x as f32, y as f32) - center) / spacing;
        let block = (p.x.round() as i32, p.y.round() as i32);
        if block != last {
            for (n, entry) in cache.iter_mut().enumerate() {
                *entry = site(block.0 + n as i32 % 3 - 1, block.1 + n as i32 / 3 - 1);
            }
            last = block;
        }
        let (mut d1, mut d2) = (f32::INFINITY, f32::INFINITY);
        let mut value = 0.;
        for s in &cache {
            let d = (p - s.pos).length_sq();
            if d < d1 {
                d2 = d1;
                d1 = d;
                value = s.tone;
            } else {
                d2 = d2.min(d);
            }
        }
        let edge = if width > 0. {
            ramp(width - (d2.sqrt() - d1.sqrt()), 1. / spacing)
        } else {
            0.
        };
        let mut ink = std::array::from_fn(|i| mix(mix(a[i], b[i], value), line[i], edge));
        ink[3] *= alpha as f32 / 255.;
        color(ink)
    })
}
