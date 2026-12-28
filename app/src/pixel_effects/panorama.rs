//! Inverse panorama projection. Rays point along +Z, with +X right and +Y down.
//! Wrapping happens inside the layer, never across the compositing scratch guard.
use super::{
    dot, fx,
    kernels::{bytes, mix},
    Effect, Grid, RgbaImage, V,
};
use image::Rgba;
use std::f32::consts::{PI, TAU};

fn basis(e: &Effect, frame: f32) -> [V; 3] {
    let mut angles = fx::wheel(e, "rotate", frame, [0.; 3]);
    for (v, legacy) in angles.iter_mut().zip(["pitch", "yaw", "roll"]) {
        *v = (*v + fx::value(e, legacy, frame, 0.)) % 360.;
    }
    let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(|deg| deg.to_radians().sin_cos());
    let [i, j, k, w] = fx::orientation(e, "orient", frame);
    let orient = [
        [
            1. - 2. * (j * j + k * k),
            2. * (i * j - k * w),
            2. * (i * k + j * w),
        ],
        [
            2. * (i * j + k * w),
            1. - 2. * (i * i + k * k),
            2. * (j * k - i * w),
        ],
        [
            2. * (i * k - j * w),
            2. * (j * k + i * w),
            1. - 2. * (i * i + j * j),
        ],
    ];
    // Compose local roll, pitch and yaw, then apply the base orientation.
    let cols = [
        [cy * cz + sy * sx * sz, cx * sz, -sy * cz + cy * sx * sz],
        [-cy * sz + sy * sx * cz, cx * cz, sy * sz + cy * sx * cz],
        [sy * cx, -sx, cy * cx],
    ];
    orient.map(|row| cols.map(|c| dot(row, c)))
}

struct Panorama<'a> {
    src: &'a RgbaImage,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
}

impl Panorama<'_> {
    fn lookup(&self, u: f32, v: f32) -> Rgba<u8> {
        // Bilinear neighbors across the antimeridian are the last and first
        // columns. At a pole, clamp both vertical taps to the same row.
        let x = u * self.width as f32 - 0.5;
        let y = (v * self.height as f32 - 0.5).clamp(0., (self.height - 1) as f32);
        let start = (x.floor() as i32).rem_euclid(self.width as i32) as u32;
        let x0 = self.left + start;
        let x1 = if start + 1 == self.width {
            self.left
        } else {
            x0 + 1
        };
        let y0 = self.top + y as u32;
        let y1 = (y0 + 1).min(self.top + self.height - 1);
        let (a, b, c, d) = (
            self.src[(x0, y0)],
            self.src[(x1, y0)],
            self.src[(x0, y1)],
            self.src[(x1, y1)],
        );
        let (tx, ty) = (x - x.floor(), y - y.floor());
        bytes(std::array::from_fn(|n| {
            mix(
                mix(a[n] as f32, b[n] as f32, tx),
                mix(c[n] as f32, d[n] as f32, tx),
                ty,
            )
        }))
    }
}

pub(super) fn render(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let key = fx::key(e);
    let val = |id, def| fx::value(e, id, f, def);
    let flat = match key {
        "viewer360" => val("projection", 0.) < 0.5,
        "vrcombined" => val("flatten", 0.) >= 0.5,
        _ => false,
    };
    let m = basis(e, f);
    let yaw_only = m[1] == [0., 1., 0.];
    if !flat && yaw_only && m[0] == [1., 0., 0.] {
        return src.clone();
    }
    let yaw = m[0][2].atan2(m[2][2]) / TAU;
    // Match raster's half-open coverage at pixel centers. Rounding a right
    // edge of 130.5 up would wrap transparent guard texel 130 into the image.
    let edge = |x: f32, limit| (((x - 0.5).ceil()) as u32).min(limit);
    let left = edge(g.content.left(), src.width());
    let top = edge(g.content.top(), src.height());
    let width = edge(g.content.right(), src.width()).saturating_sub(left);
    let height = edge(g.content.bottom(), src.height()).saturating_sub(top);
    if width == 0 || height == 0 {
        return src.clone();
    }
    let pano = Panorama {
        src,
        left,
        top,
        width,
        height,
    };
    let (w, h) = (width as f32, height as f32);
    let aspect = if key == "vrcombined" {
        val("w", 16.).clamp(1., 32.) / val("h", 9.).clamp(1., 32.)
    } else if val("frame", 0.) > 0. {
        val("frame", 0.).clamp(0.01, 10.)
    } else {
        match val("aspectRatio", 0.) as u8 {
            1 => 4. / 3.,
            2 => 1.,
            3 => 4. / 5.,
            4 => 9. / 16.,
            _ => 16. / 9.,
        }
    };
    let frame_w = w.min(h * aspect) * val("scale", 1.).clamp(0.1, 2.);
    let frame_h = frame_w / aspect;
    let focal = (val("dist", 1.).clamp(0.2, 2.) + val("eyeDistance", 0.).max(0.))
        / (0.5 * val("fov", 90.).clamp(1., 179.).to_radians()).tan();
    // One longitude pair per column, only for panorama pitch/roll.
    let columns: Vec<_> = if flat || yaw_only {
        Vec::new()
    } else {
        (0..width)
            .map(|x| (((x as f32 + 0.5) / w - 0.5) * TAU).sin_cos())
            .collect()
    };
    let mut dst = src.clone();
    for y in 0..height {
        let v = (y as f32 + 0.5) / h;
        let sy = (2. * y as f32 + 1. - h) / frame_h;
        let (lat, ring) = if flat || yaw_only {
            (0., 1.)
        } else {
            ((v - 0.5) * PI).sin_cos()
        };
        for x in 0..width {
            let out = &mut dst[(x + left, y + top)];
            if !flat && yaw_only {
                *out = pano.lookup((x as f32 + 0.5) / w + yaw, v);
                continue;
            }
            let ray = if flat {
                let sx = (2. * x as f32 + 1. - w) / frame_w;
                if sx.abs() > 1. || sy.abs() > 1. {
                    *out = Rgba([0; 4]);
                    continue;
                }
                [sx, sy / aspect, focal]
            } else {
                let (s, c) = columns[x as usize];
                [s * ring, lat, c * ring]
            };
            let [rx, ry, rz] = m.map(|row| dot(row, ray));
            let horizontal = (rx * rx + rz * rz).sqrt();
            let longitude = if horizontal < 1e-6 { 0. } else { rx.atan2(rz) };
            *out = pano.lookup(0.5 + longitude / TAU, 0.5 + ry.atan2(horizontal) / PI);
        }
    }
    dst
}
