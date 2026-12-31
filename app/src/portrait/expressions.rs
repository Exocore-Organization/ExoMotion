//! Bounded, optional source-based alternate closed expressions. Each patch
//! is generated from local skin and line samples; never invents a hidden limb.
use super::{PortraitRig, Pose};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use image::{DynamicImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{
    hash::{Hash, Hasher},
    io::Cursor,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Patch {
    /// source image UV crop [left,top,right,bottom]
    pub bounds: [f32; 4],
    /// 0=left eye, 1=right eye, 2=mouth
    pub feature: u8,
    /// Bounded transparent PNG, no file paths.
    pub png: String,
}
fn soft(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn skin(p: [u8; 4]) -> bool {
    let [r, g, b, a] = p.map(i32::from);
    a > 240
        && r > 75
        && r - g >= 3
        && r - g < 85
        && r - b >= 7
        && r - b < 120
        && g >= b - 8
        && g - b < 54
}
fn med(samples: &[[u8; 4]], ch: usize) -> u8 {
    let mut s = samples.iter().map(|v| v[ch]).collect::<Vec<_>>();
    s.sort_unstable();
    s[s.len() / 2]
}
fn make(img: &RgbaImage, r: &PortraitRig, i: usize) -> Option<Patch> {
    let [w, h] = [img.width() as f32, img.height() as f32];
    let c = r.points[i + 1];
    // Slightly wider than the original eye/mouth. Edge pixels stay feathered.
    let radius = if i == 2 {
        [r.face_size[0] * 0.155, r.face_size[1] * 0.145]
    } else {
        [r.face_size[0] * 0.195, r.face_size[1] * 0.175]
    };
    let rx = radius[0] * w;
    let ry = radius[1] * h;
    let cx = c[0] * w;
    let cy = c[1] * h;
    if rx < 2. || ry < 2. || cx - rx < 0. || cy - ry < 0. || cx + rx >= w || cy + ry >= h {
        return None;
    }
    let x0 = (cx - rx).floor() as u32;
    let y0 = (cy - ry).floor() as u32;
    let x1 = (cx + rx).ceil() as u32;
    let y1 = (cy + ry).ceil() as u32;
    let bw = x1 - x0;
    let bh = y1 - y0;
    // Cap each patch to 160×128. Generate in source space from bounded samples.
    let scale = (160. / bw.max(1) as f32)
        .min(128. / bh.max(1) as f32)
        .min(1.);
    let ow = (bw as f32 * scale).ceil().max(1.) as u32;
    let oh = (bh as f32 * scale).ceil().max(1.) as u32;
    let mut samples = vec![];
    // Prefer cheek/skin around the feature. Exclude hair, iris, lips and shadows.
    for gy in -5..=5 {
        for gx in -6..=6 {
            let nx = gx as f32 / 5.;
            let ny = gy as f32 / 4.;
            let dist = (nx * nx + ny * ny).sqrt();
            if !(0.86..=1.42).contains(&dist) {
                continue;
            }
            let x = (cx + nx * rx).clamp(0., w - 1.);
            let y = (cy + ny * ry).clamp(0., h - 1.);
            let p = img.get_pixel(x as u32, y as u32).0;
            if skin(p) {
                samples.push((nx, ny, p));
            }
        }
    }
    if samples.len() < 7 {
        return None;
    }
    let colors = samples.iter().map(|x| x.2).collect::<Vec<_>>();
    let median = [med(&colors, 0), med(&colors, 1), med(&colors, 2)];
    // Exclude unusually dark/saturated ring colors (lips/eyebrows/ornaments).
    samples.retain(|(_, _, p)| {
        p[0].abs_diff(median[0]) < 40
            && p[1].abs_diff(median[1]) < 32
            && p[2].abs_diff(median[2]) < 35
    });
    if samples.len() < 5 {
        return None;
    }
    let mut ink = [77, 47, 57];
    let mut darks = vec![];
    // Bound ink sampling even for high-resolution source artwork.
    let step_x = (bw / 96).max(1) as usize;
    let step_y = (bh / 96).max(1) as usize;
    for y in (y0..y1).step_by(step_y) {
        for x in (x0..x1).step_by(step_x) {
            let nx = (x as f32 - cx) / rx;
            let ny = (y as f32 - cy) / ry;
            if nx.abs() > 0.8 || ny.abs() > 0.75 {
                continue;
            }
            let p = img.get_pixel(x, y).0;
            if p[3] > 200 && p[0] < 145 && p[1] < 115 && p[2] < 145 && p[0].saturating_sub(p[1]) > 6
            {
                darks.push(p);
            }
        }
    }
    if darks.len() > 5 {
        ink = [med(&darks, 0), med(&darks, 1), med(&darks, 2)];
    }
    let thickness = (rx * 0.034).clamp(0.8, 2.8);
    let mut need = 0u32;
    let texture = RgbaImage::from_fn(ow, oh, |x, y| {
        let sx = x0 as f32 + (x as f32 + 0.5) * bw as f32 / ow as f32;
        let sy = y0 as f32 + (y as f32 + 0.5) * bh as f32 / oh as f32;
        let nx = (sx - cx) / rx;
        let ny = (sy - cy) / ry;
        let dist = (nx * nx + ny * ny).sqrt();
        // A soft capsule covers the actual feature while keeping the image
        // surrounding it untouched. Preserve light cool hair above the eye.
        let capsule = soft((1. - dist) / 0.18);
        let src = img
            .get_pixel(
                (sx as u32).min(img.width() - 1),
                (sy as u32).min(img.height() - 1),
            )
            .0;
        let hair = if i < 2
            && ny < -0.12
            && src[2] > src[0]
            && src[0] > 150
            && src[2].abs_diff(src[0]) < 65
        {
            soft((-ny - 0.12) / 0.4) * 0.9
        } else {
            0.
        };
        let mask = capsule * (1. - hair);
        if mask < 0.002 {
            return Rgba([0, 0, 0, 0]);
        }
        let mut total = 0.;
        let mut mean = [0.; 3];
        for (x, y, col) in &samples {
            let d = (nx - x).powi(2) + (ny - y).powi(2) + 0.12;
            let v = 1. / (d * d);
            total += v;
            for ch in 0..3 {
                mean[ch] += col[ch] as f32 * v;
            }
        }
        let mut base = mean.map(|v| (v / total.max(1e-6)).clamp(0., 255.));
        let x = nx / 0.77;
        // Closed eye is a curved lash line, rather than a flattened blue iris.
        // Closed mouth follows a subtle smile with tapered corners.
        let curve = if i == 2 {
            -0.12 + 0.20 * (1. - x * x)
        } else {
            -0.12 + 0.28 * (1. - x * x)
        };
        let line = if x.abs() < 1. {
            let taper = (1. - x.abs().powi(3)).max(0.15);
            let d = (ny - curve).abs() * ry;
            soft(1. - (d - thickness * taper * 0.42) / (thickness * 0.70 + 0.5))
        } else {
            0.
        };
        // Keep nearby skin texture lightly visible instead of a flat block.
        if skin(src)
            && line < 0.01
            && src[0].abs_diff(median[0]) < 24
            && src[1].abs_diff(median[1]) < 24
        {
            for ch in 0..3 {
                base[ch] = base[ch] * 0.7 + src[ch] as f32 * 0.3;
            }
        }
        for ch in 0..3 {
            base[ch] = base[ch] * (1. - line) + ink[ch] as f32 * line;
        }
        if mask > 0.7 {
            need += 1;
        }
        Rgba([
            base[0].round() as u8,
            base[1].round() as u8,
            base[2].round() as u8,
            (mask * 255.).round() as u8,
        ])
    });
    if need < 20 {
        return None;
    }
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(texture)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    let data = out.into_inner();
    if data.len() > 100_000 {
        return None;
    }
    Some(Patch {
        bounds: [x0 as f32 / w, y0 as f32 / h, x1 as f32 / w, y1 as f32 / h],
        feature: i as u8,
        png: STANDARD.encode(data),
    })
}
pub fn build(img: &DynamicImage, r: &PortraitRig) -> Vec<Patch> {
    // Use at most a 1024px source to cap analysis/encoding cost. UVs normalized.
    let rgba = img.thumbnail(1024, 1024).into_rgba8();
    (0..3).filter_map(|i| make(&rgba, r, i)).collect()
}
#[derive(Clone)]
struct Cached {
    hash: u64,
    tex: egui::TextureHandle,
}
fn texture(ctx: &egui::Context, layer: &str, p: &Patch) -> Option<egui::TextureHandle> {
    if p.feature > 2
        || p.png.len() > 140_000
        || !p
            .bounds
            .iter()
            .all(|v| v.is_finite() && (0. ..=1.).contains(v))
        || p.bounds[0] >= p.bounds[2]
        || p.bounds[1] >= p.bounds[3]
    {
        return None;
    }
    let key = egui::Id::unique(("portrait-alternate", layer, p.feature));
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.png.hash(&mut h);
    let hash = h.finish();
    if let Some(c) = ctx
        .data(|d| d.get_temp::<Cached>(key))
        .filter(|c| c.hash == hash)
    {
        return Some(c.tex);
    }
    let bytes = STANDARD.decode(&p.png).ok()?;
    let reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let dec = reader.into_decoder().ok()?;
    use image::ImageDecoder;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 || w > 160 || h > 128 || dec.total_bytes() > 160 * 128 * 4 {
        return None;
    }
    let rgba = DynamicImage::from_decoder(dec).ok()?.into_rgba8();
    let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    let tex = ctx.load_texture(
        "portrait-closed-expression",
        image,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        d.insert_temp(
            key,
            Cached {
                hash,
                tex: tex.clone(),
            },
        )
    });
    Some(tex)
}
pub fn eye_amount(pose: Pose, i: usize) -> f32 {
    pose.blink.max(if i == 0 {
        (-pose.wink).max(0.)
    } else {
        pose.wink.max(0.)
    })
}
pub fn blend_amount(pose: Pose, i: usize) -> f32 {
    let v = if i == 2 {
        pose.mouth[1].max(0.)
    } else {
        eye_amount(pose, i)
    };
    soft((v - 0.35) / 0.50)
}
pub fn meshes(
    painter: &egui::Painter,
    r: &PortraitRig,
    layer: &str,
    base: &egui::Mesh,
    center: Pos2,
    size: Vec2,
    rotation: f32,
    uv: Rect,
    opacity: f32,
    t: f32,
) -> Vec<egui::Mesh> {
    let mut overlays = Vec::new();
    if !r.refined_expression || r.patches.is_empty() {
        return overlays;
    }
    let pose = r.sample(t, true);
    let (sn, cs) = rotation.to_radians().sin_cos();
    for patch in r.patches.iter().take(3) {
        let i = patch.feature as usize;
        if i > 2 {
            continue;
        }
        let strength = blend_amount(pose, i);
        if strength <= 0.001 {
            continue;
        }
        let Some(tex) = texture(painter.ctx(), layer, patch) else {
            continue;
        };
        let bounds = Rect::from_min_max(
            Pos2::new(patch.bounds[0], patch.bounds[1]),
            Pos2::new(patch.bounds[2], patch.bounds[3]),
        );
        let mut state = pose;
        if i == 2 {
            state.mouth = [0., 0.];
        } else {
            state.blink = 0.;
            state.wink = 0.;
            state.gaze = [0., 0.];
        }
        let color =
            Color32::from_white_alpha((opacity.clamp(0., 1.) * strength * 255.).round() as u8);
        let mut mesh = egui::Mesh::with_texture(tex.id());
        mesh.vertices = base
            .vertices
            .iter()
            .map(|v| {
                let q = v.pos - center;
                let local = egui::vec2(q.x * cs + q.y * sn, -q.x * sn + q.y * cs)
                    / size.max(Vec2::splat(1.))
                    + Vec2::splat(0.5);
                let src = uv.min.to_vec2() + local * uv.size();
                let d = super::deform(r, src, state);
                egui::epaint::Vertex {
                    pos: v.pos,
                    uv: ((d - bounds.min.to_vec2()) / bounds.size()).to_pos2(),
                    color,
                }
            })
            .collect();
        // Only tessellate triangles matching the small crop. Edges of the
        // texture are transparent, so clamped UVs never color the background.
        for tri in base.indices.chunks_exact(3) {
            let points = [
                mesh.vertices[tri[0] as usize].uv,
                mesh.vertices[tri[1] as usize].uv,
                mesh.vertices[tri[2] as usize].uv,
            ];
            let umin = points.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
            let umax = points.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
            let vmin = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let vmax = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
            if umin <= 1. && umax >= 0. && vmin <= 1. && vmax >= 0. {
                mesh.indices.extend_from_slice(tri);
            }
        }
        if !mesh.indices.is_empty() {
            crate::frame_cache::retain(painter.ctx(), &tex);
            overlays.push(mesh);
        }
    }
    overlays
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_expression_patches_are_bounded_transparent_and_optional() {
        let r = PortraitRig::default();
        let img = DynamicImage::ImageRgba8(RgbaImage::from_fn(640, 640, |x, y| {
            for (i, p) in r.points[1..4].iter().enumerate() {
                let dx = (x as f32 / 640. - p[0]) / 0.036;
                let dy = (y as f32 / 640. - p[1]) / 0.025;
                if dx * dx + dy * dy < 1. {
                    return Rgba(if i == 2 {
                        [133, 62, 72, 255]
                    } else {
                        [31, 52, 102, 255]
                    });
                }
            }
            Rgba([242, 191, 167, 255])
        }));
        let patches = build(&img, &r);
        assert_eq!(patches.len(), 3);
        for patch in patches {
            let bytes = STANDARD.decode(patch.png).unwrap();
            let rgba = image::load_from_memory(&bytes).unwrap().into_rgba8();
            assert!(rgba.width() <= 160 && rgba.height() <= 128);
            assert_eq!(rgba.get_pixel(0, 0)[3], 0);
            assert!(rgba.pixels().any(|p| p[3] > 220));
            assert!(patch.bounds.iter().all(|v| (0.0..=1.0).contains(v)));
        }
        let opaque =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(640, 640, Rgba([30, 40, 90, 255])));
        assert!(build(&opaque, &r).is_empty());
    }
}
