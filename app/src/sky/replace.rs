//! Conservative offline sky replacement shared by still and decoded video
//! media. Sky is a top-connected color/texture matte, not semantic recognition.
//! The source remains untouched; a replacement texture is derived at render
//! time, preserving its original alpha, timeline and transform.
use image::{GrayImage, Luma, Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const ANALYSIS_EDGE: u32 = 256;
const DEEP_ANALYSIS_EDGE: u32 = 512;
mod deep;
#[path = "lighting.rs"]
mod lighting;
const MAX_PIXELS: u64 = 12_000_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub preset: String,
    /// Sky sensitivity: 0 is strict, 1 admits weaker sky-like pixels.
    #[serde(default = "default_threshold")]
    pub threshold: f32,
    #[serde(default = "default_strength")]
    pub strength: f32,
    /// Optional restrained foreground color / exposure match; old projects default off.
    #[serde(default)]
    pub lighting: f32,
    /// Additional multi-scale segmentation, color modeling and edge refinement.
    #[serde(default)]
    pub deep: bool,
    /// User-painted normalized mask corrections, kept non-destructive.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<super::brush::Stroke>,
}
fn default_threshold() -> f32 {
    0.5
}
fn default_strength() -> f32 {
    1.0
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            preset: "essential-clear".into(),
            threshold: default_threshold(),
            strength: default_strength(),
            lighting: 0.,
            deep: false,
            strokes: vec![],
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if super::preset(&self.preset).is_none()
            || self.preset.is_empty()
            || self.preset.len() > 64
            || !self.threshold.is_finite()
            || !(0.0..=1.0).contains(&self.threshold)
            || !self.strength.is_finite()
            || !(0.0..=1.0).contains(&self.strength)
            || !self.lighting.is_finite()
            || !(0.0..=1.0).contains(&self.lighting)
        {
            return Err(
                "Sky settings require a preset, sensitivity, strength and lighting in 0–1".into(),
            );
        }
        super::brush::validate(&self.strokes)?;
        Ok(())
    }
}
fn dimensions(im: &RgbaImage) -> Result<(), String> {
    let (w, h) = im.dimensions();
    if w < 4 || h < 4 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Sky Replacement supports images up to 12 megapixels, 8192 px per side".into());
    }
    Ok(())
}
fn unit(p: [u8; 4]) -> [f32; 3] {
    [p[0] as f32 / 255., p[1] as f32 / 255., p[2] as f32 / 255.]
}
fn lum(p: [f32; 3]) -> f32 {
    p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722
}
fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)) / 3.
}
fn ramp(v: f32, a: f32, b: f32) -> f32 {
    ((v - a) / (b - a)).clamp(0., 1.)
}
fn color_scores(p: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = p;
    let l = lum(p);
    let spread = r.max(g).max(b) - r.min(g).min(b);
    // Pale blue, azure and neutral clouds are plausible sky. Green foliage
    // and cyan ocean have a distinct green-over-blue component.
    let blue = ramp(b - r, 0.025, 0.17) * ramp(b - g, -0.025, 0.055) * ramp(l, 0.16, 0.34);
    let neutral = (1. - ramp(spread, 0.035, 0.22)) * ramp(l, 0.43, 0.69);
    // Beige/tan walls are not neutral blue-sky clouds.
    let neutral = neutral * (1. - ramp(r - b, 0.025, 0.10));
    // Warm pink/orange sky, only enabled if top-of-frame weather evidence
    // is sufficient; ordinary facades are intentionally not accepted by hue.
    let warmth = ramp(r - b, 0.045, 0.21)
        * ramp(l, 0.29, 0.57)
        * ramp(r - g, -0.02, 0.10)
        * ramp(g - b, -0.13, 0.045);
    let purple = ramp(r - g, 0.015, 0.085) * ramp(b - g, 0.015, 0.10) * ramp(l, 0.22, 0.47);
    let pink = ramp(r - g, 0.045, 0.14) * ramp(b - g, -0.045, 0.025) * ramp(l, 0.35, 0.62);
    [blue, neutral, warmth.max(purple).max(pink)]
}
fn low_image(im: &RgbaImage, deep: bool) -> RgbaImage {
    let edge = if deep {
        DEEP_ANALYSIS_EDGE
    } else {
        ANALYSIS_EDGE
    };
    let scale = (edge as f32 / im.width().max(im.height()) as f32).min(1.);
    let (w, h) = (
        (im.width() as f32 * scale).round().max(1.) as u32,
        (im.height() as f32 * scale).round().max(1.) as u32,
    );
    if (w, h) == im.dimensions() {
        im.clone()
    } else {
        imageops::resize(im, w, h, imageops::FilterType::Triangle)
    }
}
struct Estimate {
    low: RgbaImage,
    mask: GrayImage,
    horizon: Option<f32>,
}
fn estimate(im: &RgbaImage, sensitivity: f32, deep: bool) -> Result<Option<Estimate>, String> {
    let fast = estimate_scale(im, sensitivity, false, None)?;
    if !deep {
        return Ok(fast);
    }
    // Confirm the coarse skyline first; the fine pass adds nearby regions
    // and improves leaf/wire edges rather than rerunning the same low mask.
    let fine = estimate_scale(im, sensitivity, true, fast.as_ref())?;
    Ok(fine.or(fast))
}
fn estimate_scale(
    im: &RgbaImage,
    sensitivity: f32,
    deep: bool,
    coarse: Option<&Estimate>,
) -> Result<Option<Estimate>, String> {
    dimensions(im)?;
    if !sensitivity.is_finite() || !(0.0..=1.0).contains(&sensitivity) {
        return Err("Sky sensitivity must be 0–1".into());
    }
    let low = low_image(im, deep);
    let (w, h) = (low.width() as usize, low.height() as usize);
    if w < 4 || h < 4 {
        return Ok(None);
    }
    let n = w * h;
    let colors = low.pixels().map(|p| unit(p.0)).collect::<Vec<_>>();
    // A uniform blue rectangle could be a wall, a color card or sky. Do not
    // infer sky from color alone where there is no spatial evidence.
    let first = colors[0];
    if colors.iter().all(|p| dist(*p, first) < 0.00003) {
        return Ok(None);
    }
    let luma = colors.iter().map(|c| lum(*c)).collect::<Vec<_>>();
    let chroma = colors.iter().map(|c| color_scores(*c)).collect::<Vec<_>>();
    let mut texture = vec![0.; n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut t = 0.;
            let mut count: f32 = 0.;
            let radius = if deep { 3 } else { 2 };
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let jx = x as isize + dx;
                    let jy = y as isize + dy;
                    if jx >= 0 && jy >= 0 && jx < w as isize && jy < h as isize {
                        t += dist(colors[i], colors[jy as usize * w + jx as usize]);
                        count += 1.;
                    }
                }
            }
            texture[i] = (t / count.max(1.0)).sqrt();
        }
    }
    let top_rows = (h / 12).max(2);
    let top_n = w * top_rows;
    let mut support = [0.; 3];
    let mut top_luma = 0.;
    let mut purple_support = 0.;
    let mut vivid_warm = 0.;
    for i in 0..top_n {
        let stable = 1. - ramp(texture[i], 0.045, 0.18);
        if low.get_pixel((i % w) as u32, (i / w) as u32)[3] < 230 {
            continue;
        }
        let s = chroma[i];
        for k in 0..3 {
            support[k] += s[k] * stable;
        }
        top_luma += luma[i];
        let [r, g, b] = colors[i];
        purple_support += ramp(r - g, 0.015, 0.085)
            * ramp(b - g, 0.025, 0.105)
            * ramp(luma[i], 0.28, 0.50)
            * stable;
        vivid_warm +=
            ramp(r - b, 0.23, 0.40) * ramp(r - g, 0.10, 0.20) * ramp(luma[i], 0.40, 0.65) * stable;
    }
    support = support.map(|v| v / top_n as f32);
    top_luma /= top_n as f32;
    purple_support /= top_n as f32;
    vivid_warm /= top_n as f32;
    let bottom_count = (h / 4).max(1) * w;
    let bottom_luma = luma[n - bottom_count..].iter().sum::<f32>() / bottom_count as f32;
    let bottom_texture = texture[n - bottom_count..].iter().sum::<f32>() / bottom_count as f32;
    let top_texture = texture[..top_n].iter().sum::<f32>() / top_n as f32;
    let subtle = sensitivity - 0.5;
    // Dark blue architecture, umbrellas and night roofs are difficult to
    // distinguish from a night sky without a semantic model. Default to
    // preserving these ambiguous frames; higher sensitivity is opt-in.
    let leafy = deep && deep::vegetation_fraction(&colors, w, h) > 0.30;
    let upper_blue = if leafy {
        chroma[..(h * 46 / 100).max(1) * w]
            .iter()
            .filter(|c| c[0] > 0.83)
            .count() as f32
            / n as f32
    } else {
        0.
    };
    if top_luma < 0.27 - subtle * 0.14 && purple_support < 0.025 && !(leafy && upper_blue > 0.007) {
        return Ok(None);
    }
    let blue_ok = support[0] > 0.045 - subtle * 0.035 || leafy && upper_blue > 0.004;
    // Pure white/gray top is ambiguous (wall or ceiling). Require substantial
    // smooth bright top and a darker/more textured lower region.
    let neutral_ok = support[1] > 0.26 - subtle * 0.16
        && top_luma - bottom_luma > 0.10 - subtle * 0.12
        && top_texture < 0.095 + subtle * 0.04
        && (bottom_texture - top_texture > 0.018 || top_luma - bottom_luma > 0.22)
        && support[2] < 0.30;
    // A warm sky frequently includes pink/blue cloud variation. Reject flat
    // warm-colored walls by requiring lower-region contrast and sky variation.
    let top_min = luma[..top_n].iter().copied().fold(f32::INFINITY, f32::min);
    let top_max = luma[..top_n]
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    let warm_ok = support[2] > 0.075 - subtle * 0.05
        && (purple_support > 0.013 - subtle * 0.009
            || (vivid_warm > 0.13 - subtle * 0.07
                && top_luma - bottom_luma > 0.14 - subtle * 0.08
                && top_max - top_min > 0.10
                && top_texture < 0.085 + subtle * 0.03));
    if !blue_ok && !neutral_ok && !warm_ok {
        return Ok(None);
    }
    let mut conf = vec![0.; n];
    let mut strong = vec![false; n];
    for i in 0..n {
        let y = (i / w) as f32 / (h - 1).max(1) as f32;
        let c = chroma[i];
        let edge = 1. - ramp(texture[i], 0.055 + subtle * 0.025, 0.20 + subtle * 0.06);
        let blue = if blue_ok { c[0] } else { 0. };
        let white = if blue_ok || neutral_ok || warm_ok {
            c[1] * if neutral_ok { 0.92 } else { 0.88 }
        } else {
            0.
        };
        let warm = if warm_ok { c[2] * 0.88 } else { 0. };
        let color = blue.max(white).max(warm);
        let lower = 1. - ramp(y, 0.65 + subtle * 0.07, 0.94);
        let a = low.get_pixel((i % w) as u32, (i / w) as u32)[3] as f32 / 255.;
        conf[i] = color * (0.53 + 0.47 * edge) * lower * a;
        strong[i] = color > 0.72 && edge > 0.40;
    }
    // Long positive horizontal skyline/sea-line edges: a single row shared
    // by many plausible sky columns suggests a distant horizon. Do not
    // flood into the blue sea below it merely because hue matches.
    let mut horizon = None;
    let mut best = 0.;
    let reach = if deep { 3 } else { 2 };
    if blue_ok && !warm_ok {
        for y in h / 4..h * 4 / 5 {
            if y < reach || y + reach * 2 >= h {
                continue;
            }
            let mut plausible = 0usize;
            let mut horizontal = 0usize;
            let mut magnitude = 0.;
            for x in 1..w - 1 {
                let a = (y - reach) * w + x;
                let b = (y + reach) * w + x;
                let c = (y + reach * 2) * w + x;
                if conf[a] < 0.36 {
                    continue;
                }
                plausible += 1;
                let across = dist(colors[a], colors[b]).sqrt();
                let along = dist(colors[y * w + x - 1], colors[y * w + x + 1]).sqrt();
                let [rb, gb, bb] = colors[b];
                let downstream = color_scores(colors[c])[0] > 0.40;
                let water_like = bb > rb + 0.13 && gb > rb + 0.12 && gb > bb - 0.24;
                if across > 0.15
                    && across > along * 1.75
                    && luma[a] > luma[b] + 0.09
                    && colors[a][0] > rb + 0.13
                    && water_like
                    && downstream
                {
                    horizontal += 1;
                    magnitude += across;
                }
            }
            let ratio = horizontal as f32 / plausible.max(1) as f32;
            let score = magnitude / w as f32;
            if plausible > w * 13 / 100
                && horizontal > w * 11 / 100
                && ratio > 0.52 - subtle * 0.10
                && score > best
            {
                best = score;
                horizon = Some(y);
            }
        }
    }
    if let Some(cut) = coarse.and_then(|e| e.horizon) {
        let stable = (cut * h as f32).round() as usize;
        // A fine-scale false positive must not extend a known ocean skyline.
        horizon = Some(horizon.map_or(stable, |fine| fine.min(stable)));
    }
    let min_conf = (0.36 - subtle * 0.24).clamp(0.20, 0.52);
    let seed_conf = (0.50 - subtle * 0.17).clamp(0.37, 0.63);
    let mut visited = vec![false; n];
    let mut q = VecDeque::new();
    for x in 0..w {
        if conf[x] >= seed_conf {
            visited[x] = true;
            q.push_back(x);
        }
    }
    // Neighboring top seeds may have a one-pixel contrast fringe at decode
    // edges. Permit row one only where row zero is itself sky-like.
    if h > 1 {
        for x in 0..w {
            if conf[x] >= min_conf * 0.85 && conf[w + x] >= seed_conf {
                visited[x] = true;
                visited[w + x] = true;
                q.push_back(w + x);
            }
        }
    }
    if let Some(c) = coarse {
        let (cw, ch) = (c.mask.width() as usize, c.mask.height() as usize);
        for y in 0..h {
            if horizon.is_some_and(|cut| y >= cut) {
                break;
            }
            for x in 0..w {
                let i = y * w + x;
                if visited[i] || conf[i] < min_conf * 1.10 {
                    continue;
                }
                if c.mask.get_pixel(
                    (x * cw / w).min(cw - 1) as u32,
                    (y * ch / h).min(ch - 1) as u32,
                )[0] < 245
                {
                    continue;
                }
                // Fine-sampled foreground edges must not be seeded merely
                // because the coarse cell spans both leaf and sky.
                let col = colors[i];
                let [r, g, b] = col;
                if (g > r + 0.035 && g > b + 0.025) || lum(col) < 0.24 {
                    continue;
                }
                visited[i] = true;
                q.push_back(i);
            }
        }
    }
    while let Some(i) = q.pop_front() {
        let (x, y) = (i % w, i / w);
        for j in [
            x.checked_sub(1).map(|x| y * w + x),
            if x + 1 < w { Some(i + 1) } else { None },
            y.checked_sub(1).map(|y| y * w + x),
            if y + 1 < h { Some(i + w) } else { None },
        ]
        .into_iter()
        .flatten()
        {
            if visited[j] || conf[j] < min_conf || horizon.is_some_and(|cut| j / w >= cut) {
                continue;
            }
            // Crossing a high-contrast boundary is permitted only between
            // two independently sky-like pixels, e.g. blue sky and cloud.
            let c = dist(colors[i], colors[j]).sqrt();
            let cloud_transition =
                strong[i] && strong[j] && (chroma[i][1] > 0.5 || chroma[j][1] > 0.5 || warm_ok);
            if c > 0.18 + subtle * 0.07 && !cloud_transition {
                continue;
            }
            if j / w > i / w
                && !warm_ok
                && luma[i] - luma[j] > 0.13 + subtle * 0.06
                && chroma[i][0] > 0.45
                && chroma[j][0] > 0.45
                && !cloud_transition
            {
                continue;
            }

            visited[j] = true;
            q.push_back(j);
        }
    }
    // Small isolated pockets behind palm fronds: require a confirmed blue
    // sky, strong color agreement with its nearby rows, a mostly foliage
    // boundary, an upper-frame location and proximity to the main region.
    // Never treat isolated blue windows/ocean as sky merely by color.
    let recovered = if deep {
        deep::complete(
            &mut visited,
            &colors,
            &chroma,
            &texture,
            w,
            h,
            horizon,
            blue_ok,
            warm_ok,
            sensitivity,
        )
    } else {
        if blue_ok && !warm_ok {
            recover_leaf_gaps(&mut visited, &colors, &chroma, w, h, horizon, sensitivity);
        }
        deep::Recovery::default()
    };
    // Restore tiny bright cloud holes that were conservatively interrupted
    // by edge contrast. Do not fill foreground silhouettes with dark/green colors.
    for _ in 0..2 {
        let old = visited.clone();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                if old[i] || horizon.is_some_and(|cut| y >= cut) {
                    continue;
                }
                let ns = [old[i - 1], old[i + 1], old[i - w], old[i + w]];
                if ns.iter().filter(|v| **v).count() >= 3
                    && (chroma[i][0] > 0.40 || chroma[i][1] > 0.40 || warm_ok && chroma[i][2] > 0.6)
                    && luma[i] > 0.27
                {
                    visited[i] = true;
                }
            }
        }
    }
    let coverage = visited.iter().filter(|v| **v).count() as f32 / n as f32;
    let max_sky_y = visited
        .iter()
        .enumerate()
        .filter(|(_, v)| **v)
        .map(|(i, _)| i / w)
        .max()
        .unwrap_or(0) as f32
        / h as f32;
    // Minuscule top color patches often belong to awnings or blue ceilings.
    // Preserve them unless the user deliberately raises sensitivity.
    let credible_small_gap =
        deep && leafy && recovered.leaf_pixels >= n / 1500 && coverage > 0.0025;
    if max_sky_y < 0.16 - subtle * 0.16
        && support[0] < 0.5
        && coverage < 0.065 - subtle * 0.05
        && !credible_small_gap
    {
        return Ok(None);
    }
    if (coverage < 0.012 && !credible_small_gap)
        || (coverage > 0.94 && top_max - top_min < 0.035 && top_texture < 0.008)
    {
        return Ok(None);
    }
    let mut mask = GrayImage::new(w as u32, h as u32);
    for (i, v) in visited.into_iter().enumerate() {
        if v {
            mask.put_pixel((i % w) as u32, (i / w) as u32, Luma([255]));
        }
    }
    Ok(Some(Estimate {
        low,
        mask,
        horizon: horizon.map(|v| v as f32 / h as f32),
    }))
}
fn recover_leaf_gaps(
    visited: &mut [bool],
    colors: &[[f32; 3]],
    chroma: &[[f32; 3]],
    w: usize,
    h: usize,
    horizon: Option<usize>,
    sensitivity: f32,
) {
    let n = w * h;
    let count = visited.iter().filter(|v| **v).count();
    if count < n / 25 {
        return;
    }
    let bottom = horizon.unwrap_or(h * 49 / 100).min(h * 49 / 100);
    if bottom < 3 {
        return;
    }
    let neighbors = |i: usize| {
        let (x, y) = (i % w, i / w);
        [
            x.checked_sub(1).map(|x| y * w + x),
            if x + 1 < w { Some(i + 1) } else { None },
            y.checked_sub(1).map(|y| y * w + x),
            if y + 1 < h { Some(i + w) } else { None },
        ]
    };
    let mut distance = vec![u16::MAX; n];
    let mut q = VecDeque::new();
    for i in 0..n {
        if visited[i] {
            distance[i] = 0;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        let d = distance[i].saturating_add(1);
        for j in neighbors(i).into_iter().flatten() {
            if distance[j] > d {
                distance[j] = d;
                q.push_back(j);
            }
        }
    }
    // One sky sample per 4px lattice, split into row bands for a bounded
    // color-comparison search even with very wide images.
    let bands = (h / 8) + 1;
    let mut samples = vec![Vec::<[f32; 3]>::new(); bands];
    for y in (0..bottom).step_by(3) {
        for x in (0..w).step_by(4) {
            let i = y * w + x;
            if visited[i] && chroma[i][0] > 0.7 {
                samples[y / 8].push(colors[i]);
            }
        }
    }
    let mut candidate = vec![false; n];
    for i in 0..bottom * w {
        if !visited[i] && chroma[i][0] > 0.73 && distance[i] < ((w.max(h) as f32) * 0.17) as u16 {
            candidate[i] = true;
        }
    }
    let max_area = (n as f32 * (0.013 + (sensitivity - 0.5) * 0.008)) as usize;
    let near = (w.max(h) as f32 * (0.085 + (sensitivity - 0.5) * 0.035)) as u16;
    for i in 0..bottom * w {
        if !candidate[i] {
            continue;
        }
        candidate[i] = false;
        let mut component = vec![i];
        let mut at = 0;
        let mut foliage = 0usize;
        let mut boundary = 0usize;
        let mut closest = distance[i];
        while at < component.len() {
            let p = component[at];
            at += 1;
            closest = closest.min(distance[p]);
            for j in neighbors(p).into_iter().flatten() {
                if candidate[j] {
                    candidate[j] = false;
                    component.push(j);
                } else if !visited[j] && chroma[j][0] <= 0.73 {
                    boundary += 1;
                    let [r, g, b] = colors[j];
                    if g > r + 0.025 && g > b + 0.018 {
                        foliage += 1;
                    }
                }
            }
        }
        if component.len() < 3
            || component.len() > max_area
            || closest > near
            || (foliage as f32 / boundary.max(1) as f32) < 0.24
        {
            continue;
        }
        let mut agreement = 0usize;
        let mut examined = 0usize;
        for &p in component.iter().step_by(2) {
            let band = (p / w) / 8;
            let mut best = f32::INFINITY;
            for s in samples
                .iter()
                .take((band + 3).min(bands))
                .skip(band.saturating_sub(2))
                .flatten()
            {
                best = best.min(dist(colors[p], *s));
            }
            if best < 0.0035 {
                agreement += 1;
            }
            examined += 1;
        }
        if agreement as f32 / examined.max(1) as f32 > 0.88 {
            for p in component {
                visited[p] = true;
            }
        }
    }
}

fn guided_mask(
    im: &RgbaImage,
    low: &RgbaImage,
    mask: &GrayImage,
    sensitivity: f32,
    deep: bool,
) -> GrayImage {
    let (w, h) = im.dimensions();
    let (lw, lh) = low.dimensions();
    GrayImage::from_fn(w, h, |x, y| {
        let src = *im.get_pixel(x, y);
        if src[3] == 0 {
            return Luma([0]);
        }
        let sx = ((x as f32 + 0.5) * lw as f32 / w as f32 - 0.5).clamp(0., (lw - 1) as f32);
        let sy = ((y as f32 + 0.5) * lh as f32 / h as f32 - 0.5).clamp(0., (lh - 1) as f32);
        let i = sx.floor() as u32;
        let j = sy.floor() as u32;
        let (i2, j2) = ((i + 1).min(lw - 1), (j + 1).min(lh - 1));
        let dx = sx - i as f32;
        let dy = sy - j as f32;
        let neighbors = [
            (i, j, (1. - dx) * (1. - dy)),
            (i2, j, dx * (1. - dy)),
            (i, j2, (1. - dx) * dy),
            (i2, j2, dx * dy),
        ];
        let labels = neighbors.map(|(u, v, _)| mask.get_pixel(u, v)[0]);
        let all_bg = labels.iter().all(|a| *a == 0);
        let all_sky = labels.iter().all(|a| *a == 255);
        if all_bg && !deep {
            return Luma([0]);
        }
        let p = unit(src.0);
        // Core background needs no costly upsampling. Deep mode checks
        // only a narrow neighbor band; subpixel sky between thin leaves
        // can survive a fine analysis cell whose four nearest labels are 0.
        if all_bg && deep {
            if color_scores(p).into_iter().fold(0., f32::max) < 0.44 {
                return Luma([0]);
            }
            let mut adjacent = false;
            for yy in j.saturating_sub(1)..=(j + 2).min(lh - 1) {
                for xx in i.saturating_sub(1)..=(i + 2).min(lw - 1) {
                    if mask.get_pixel(xx, yy)[0] > 0 {
                        adjacent = true;
                    }
                }
            }
            if !adjacent {
                return Luma([0]);
            }
        }
        let mut total = 0.;
        let mut alpha = 0.;
        let mut nearest = f32::INFINITY;
        for (k, (u, v, spatial)) in neighbors.into_iter().enumerate() {
            let d = dist(p, unit(low.get_pixel(u, v).0));
            if labels[k] > 0 {
                nearest = nearest.min(d);
            }
            let a = (-d / (0.0045 + (sensitivity - 0.5) * 0.0015))
                .exp()
                .max(0.003)
                * spatial;
            total += a;
            alpha += a * labels[k] as f32 / 255.;
        }
        alpha /= total.max(0.00001);
        if deep && (!all_sky || nearest > 0.010) {
            // Larger local color-guided footprint only around actual matte
            // edges. This increases detail without a full-size graph and
            // lets a high-resolution target pixel vote for the closer class.
            let mut sum = 0.;
            let mut weight = 0.;
            let mut best_sky = f32::INFINITY;
            let mut best_fg = f32::INFINITY;
            for yy in j.saturating_sub(1)..=(j + 2).min(lh - 1) {
                for xx in i.saturating_sub(1)..=(i + 2).min(lw - 1) {
                    let m = mask.get_pixel(xx, yy)[0] as f32 / 255.;
                    let d = dist(p, unit(low.get_pixel(xx, yy).0));
                    if m > 0.5 {
                        best_sky = best_sky.min(d);
                    } else {
                        best_fg = best_fg.min(d);
                    }
                    let spatial =
                        (-((xx as f32 - sx).powi(2) + (yy as f32 - sy).powi(2)) * 0.78).exp();
                    let a = (-d / (0.0027 + (sensitivity - 0.5) * 0.0008))
                        .exp()
                        .max(0.0001)
                        * spatial;
                    sum += a * m;
                    weight += a;
                }
            }
            let refined = sum / weight.max(0.00001);
            if all_bg {
                // Never extend a sky color over a closer foreground match.
                alpha = if best_sky < 0.0032 && best_sky * 1.8 < best_fg {
                    refined
                } else {
                    0.
                };
            } else {
                alpha = (alpha * 0.36 + refined * 0.64).clamp(0., 1.);
                if best_fg < 0.0018 && best_fg * 2.2 < best_sky {
                    alpha *= 0.24;
                } else if best_sky < 0.0018 && best_sky * 2.2 < best_fg {
                    alpha = alpha.max(refined);
                }
            }
            nearest = nearest.min(best_sky);
        }
        // Preserve fine dark wires/limbs and green leaf fragments that could
        // disappear in the analysis resize. Only apply the guard when their
        // full-size color is substantially unlike the sampled sky.
        let [r, g, b] = p;
        let protected = lum(p) < 0.24 || g > r + 0.06 && g > b + 0.035;
        if protected && nearest > 0.015 {
            alpha *= 1. - ramp(nearest, 0.012, 0.045);
        }
        Luma([(alpha.clamp(0., 1.) * 255.).round() as u8])
    })
}

/// Top-connected matte. None means the frame has no convincing sky; callers
/// must leave it untouched instead of claiming successful recognition.
pub fn sky_mask(im: &RgbaImage, sensitivity: f32) -> Result<Option<GrayImage>, String> {
    sky_mask_mode(im, sensitivity, false)
}
/// Automatic base matte only. Manual corrections are applied afterwards in
/// source coordinates, shared between the editor draft and exact renderer.
pub fn sky_mask_mode(
    im: &RgbaImage,
    sensitivity: f32,
    deep: bool,
) -> Result<Option<GrayImage>, String> {
    Ok(estimate(im, sensitivity, deep)?
        .map(|e| guided_mask(im, &e.low, &e.mask, sensitivity, deep)))
}
/// Shared exact composite used by stills, video and the brush draft preview.
/// With lighting=0 this follows the original sky-only pixel path.
pub(crate) fn composite(
    im: &RgbaImage,
    sky: &RgbaImage,
    mask: &GrayImage,
    strength: f32,
    lighting: f32,
    preset: &str,
) -> RgbaImage {
    let grade = if strength > 0. && lighting > 0. {
        lighting::estimate_for(im, sky, mask, preset)
    } else {
        None
    };
    composite_grade(im, sky, mask, strength, lighting, grade)
}
fn composite_grade(
    im: &RgbaImage,
    sky: &RgbaImage,
    mask: &GrayImage,
    strength: f32,
    lighting: f32,
    grade: Option<lighting::Grade>,
) -> RgbaImage {
    debug_assert_eq!(im.dimensions(), sky.dimensions());
    debug_assert_eq!(im.dimensions(), mask.dimensions());
    let prepared = grade.map(|g| g.prepare(strength * lighting));
    RgbaImage::from_fn(im.width(), im.height(), |x, y| {
        let original = *im.get_pixel(x, y);
        let mut src = prepared.as_ref().map_or(original, |g| g.pixel(original));
        let amount = (mask.get_pixel(x, y)[0] as f32 / 255.) * strength;
        if amount > 0.00001 {
            let bg = sky.get_pixel(x, y);
            for c in 0..3 {
                src[c] = (src[c] as f32 * (1. - amount) + bg[c] as f32 * amount)
                    .round()
                    .clamp(0., 255.) as u8;
            }
        }
        src
    })
}

pub fn apply(im: &RgbaImage, settings: &Settings) -> Result<RgbaImage, String> {
    settings.validate()?;
    dimensions(im)?;
    if settings.strength == 0. {
        return Ok(im.clone());
    }
    let mut mask = match sky_mask_mode(im, settings.threshold, settings.deep)? {
        Some(mask) => mask,
        None if super::brush::has_strokes_at(&settings.strokes, 0) => {
            GrayImage::new(im.width(), im.height())
        }
        None => {
            return Err(
                "No convincing sky in this image; use Deep analysis or paint the sky mask".into(),
            );
        }
    };
    super::brush::apply(&mut mask, &settings.strokes, 0)?;
    if !has_visible_sky(im, &mask) {
        return Ok(im.clone());
    }
    let sky = super::render_sky(&settings.preset, im.width(), im.height())?;
    Ok(composite(
        im,
        &sky,
        &mask,
        settings.strength,
        settings.lighting,
        &settings.preset,
    ))
}

fn has_visible_sky(im: &RgbaImage, mask: &GrayImage) -> bool {
    im.pixels()
        .zip(mask.pixels())
        .any(|(pixel, m)| pixel[3] > 0 && m[0] > 0)
}
#[derive(Clone)]
struct History {
    low: RgbaImage,
    mask: GrayImage,
    preset: String,
    sensitivity: f32,
    deep: bool,
    frame: i64,
}
/// One sequential stream, one small analysis history and one replacement sky.
/// Scrubs, reverse seeks and cuts reset the matte rather than dragging it over
/// unrelated scenery. No source frames are retained at full resolution.
#[derive(Clone, Default)]
pub struct Temporal {
    history: Option<History>,
    sky: Option<(String, std::sync::Arc<RgbaImage>)>,
    detected: bool,
    lighting: Option<lighting::Grade>,
}
fn alignment(current: &RgbaImage, previous: &RgbaImage) -> Option<(i32, i32, f32)> {
    if current.dimensions() != previous.dimensions() {
        return None;
    }
    let (w, h) = (current.width() as i32, current.height() as i32);
    if w < 12 || h < 12 {
        return None;
    }
    let mut best = (0, 0, f32::INFINITY);
    // A small bounded translational search is sufficient for stabilization of
    // a normal camera pan. A larger change is a seek/cut, not a blend.
    for dy in -3..=3 {
        for dx in -3..=3 {
            let mut total = 0.;
            let mut n = 0;
            for y in (4..h - 4).step_by(5) {
                for x in (4..w - 4).step_by(5) {
                    let a = unit(current.get_pixel(x as u32, y as u32).0);
                    let b = unit(previous.get_pixel((x + dx) as u32, (y + dy) as u32).0);
                    total += dist(a, b).sqrt();
                    n += 1;
                }
            }
            let score = total / n.max(1) as f32 + 0.002 * (dx.abs() + dy.abs()) as f32;
            if score < best.2 {
                best = (dx, dy, score);
            }
        }
    }
    (best.2 < 0.065).then_some(best)
}
fn stabilize(e: &mut Estimate, old: &History) -> bool {
    let Some((dx, dy, motion)) = alignment(&e.low, &old.low) else {
        return false;
    };
    let (w, h) = e.mask.dimensions();
    let previous = e.mask.clone();
    for y in 0..h {
        for x in 0..w {
            let ox = x as i32 + dx;
            let oy = y as i32 + dy;
            if ox < 0 || oy < 0 || ox >= w as i32 || oy >= h as i32 {
                continue;
            }
            let new = previous.get_pixel(x, y)[0];
            let prior = old.mask.get_pixel(ox as u32, oy as u32)[0];
            if new == prior {
                continue;
            }
            let (a, b) = (
                unit(e.low.get_pixel(x, y).0),
                unit(old.low.get_pixel(ox as u32, oy as u32).0),
            );
            if dist(a, b) > 0.008 {
                continue;
            }
            // No mask leakage into obvious foreground: smooth only the narrow
            // current transition band, and only when aligned pixel colors agree.
            let mut adjacent = false;
            for (u, v) in [
                (x.saturating_sub(1), y),
                (x.saturating_add(1).min(w - 1), y),
                (x, y.saturating_sub(1)),
                (x, y.saturating_add(1).min(h - 1)),
            ] {
                if previous.get_pixel(u, v)[0] != new {
                    adjacent = true;
                    break;
                }
            }
            if adjacent {
                let amount = (0.30 * (1. - motion / 0.065)).clamp(0., 0.30);
                e.mask.put_pixel(
                    x,
                    y,
                    Luma([(new as f32 * (1. - amount) + prior as f32 * amount).round() as u8]),
                );
            }
        }
    }
    true
}
impl Temporal {
    pub fn clear(&mut self) {
        self.history = None;
        self.sky = None;
        self.detected = false;
        self.lighting = None;
    }
    pub fn apply(
        &mut self,
        im: &RgbaImage,
        settings: &Settings,
        frame_index: i64,
    ) -> Result<RgbaImage, String> {
        settings.validate()?;
        dimensions(im)?;
        self.detected = false;
        if settings.strength == 0. {
            self.history = None;
            self.lighting = None;
            return Ok(im.clone());
        }
        let mut continuous = false;
        let mut mask = match estimate(im, settings.threshold, settings.deep)? {
            Some(mut e) => {
                if let Some(old) = &self.history {
                    if old.frame.checked_add(1) == Some(frame_index)
                        && old.preset == settings.preset
                        && old.sensitivity == settings.threshold
                        && old.deep == settings.deep
                    {
                        continuous = stabilize(&mut e, old);
                    }
                }
                let m = guided_mask(im, &e.low, &e.mask, settings.threshold, settings.deep);
                // History remains *automatic*: static manual brush corrections
                // must never be stabilized or leak into a different scene.
                self.history = Some(History {
                    low: e.low,
                    mask: e.mask,
                    preset: settings.preset.clone(),
                    sensitivity: settings.threshold,
                    deep: settings.deep,
                    frame: frame_index,
                });
                m
            }
            None => {
                self.history = None;
                self.lighting = None;
                if !super::brush::has_strokes_at(&settings.strokes, frame_index) {
                    return Ok(im.clone());
                }
                GrayImage::new(im.width(), im.height())
            }
        };
        super::brush::apply(&mut mask, &settings.strokes, frame_index)?;
        if !has_visible_sky(im, &mask) {
            self.lighting = None;
            return Ok(im.clone());
        }
        self.detected = true;
        let need = self
            .sky
            .as_ref()
            .is_none_or(|(id, sky)| id != &settings.preset || sky.dimensions() != im.dimensions());
        if need {
            self.sky = Some((
                settings.preset.clone(),
                std::sync::Arc::new(super::render_sky(
                    &settings.preset,
                    im.width(),
                    im.height(),
                )?),
            ));
        }
        let sky = &self.sky.as_ref().unwrap().1;
        let fresh = if settings.lighting > 0. {
            lighting::estimate_for(im, sky, &mask, &settings.preset)
        } else {
            None
        };
        self.lighting = fresh.map(|grade| {
            if continuous {
                self.lighting.map_or(grade, |prior| grade.stabilized(prior))
            } else {
                grade
            }
        });
        Ok(composite_grade(
            im,
            sky,
            &mask,
            settings.strength,
            settings.lighting,
            self.lighting,
        ))
    }
}

// ---- Native texture bridge ------------------------------------------------
// Every decoded video frame is already registered by pixel_effects::remember;
// still images use the same readback-free source cache or native file decode.
// Installing the derived texture here keeps preview, playback and export
// on the same viewport path without altering media_ref, source or usage.
use eframe::egui;
use std::sync::{Arc, Mutex, Weak};
type RenderCache = Arc<Mutex<VecDeque<RenderSlot>>>;
struct RenderSlot {
    key: String,
    source: Weak<egui::ColorImage>,
    settings: Settings,
    frame_index: i64,
    temporal: Temporal,
    texture: Option<egui::TextureHandle>,
    pixels: Option<Arc<egui::ColorImage>>,
}
impl RenderSlot {
    fn bytes(&self) -> usize {
        // Conservatively count both the retained CPU pixels and output
        // texture payload, plus generated sky and tiny previous analysis.
        let p = self.pixels.as_ref().map_or(0, |i| i.pixels().len() * 4);
        let sky = self
            .temporal
            .sky
            .as_ref()
            .map_or(0, |(_, im)| im.as_raw().len());
        let hist = self
            .temporal
            .history
            .as_ref()
            .map_or(0, |h| h.low.as_raw().len() + h.mask.as_raw().len());
        p.saturating_mul(2).saturating_add(sky).saturating_add(hist)
    }
}
fn store_id() -> egui::Id {
    egui::Id::unique("sky-replacement-texture-history")
}
pub(crate) fn release_texture(ctx: &egui::Context, key: &str) {
    if let Some(store) = ctx.data(|d| d.get_temp::<RenderCache>(store_id())) {
        if let Ok(mut cache) = store.lock() {
            cache.retain(|v| v.key != key);
        }
    }
}
/// True/false describes the most recently rendered frame; None is untested
/// or settings changed. Never infer sky success merely from saved options.
pub fn detection_status(ctx: &egui::Context, layer_id: &str, settings: &Settings) -> Option<bool> {
    if settings.strength == 0. {
        return None;
    }
    let store = ctx.data(|d| d.get_temp::<RenderCache>(store_id()))?;
    let cache = store.lock().ok()?;
    cache
        .iter()
        .find(|v| v.key == layer_id && v.settings == *settings)
        .map(|v| v.texture.is_some())
}
fn cached_store(ctx: &egui::Context) -> RenderCache {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with::<RenderCache>(store_id(), || {
            Arc::new(Mutex::new(VecDeque::new()))
        })
        .clone()
    })
}
pub(crate) fn texture(
    ctx: &egui::Context,
    layer: &crate::state::Layer,
    key: &str,
    original: &egui::TextureHandle,
    settings: &Settings,
    frame_index: i64,
) -> Option<egui::TextureHandle> {
    if settings.strength == 0. {
        release_texture(ctx, key);
        return None;
    }
    if let Err(e) = settings.validate() {
        crate::custom_effects::report_error(format!("Sky Replacement: {e}"));
        return None;
    }
    let Some(source) = crate::pixel_effects::source(ctx, layer, original.id()) else {
        crate::custom_effects::report_error("Sky Replacement cannot access source frame".into());
        return None;
    };
    let store = cached_store(ctx);
    let mut previous = {
        let mut cache = store.lock().ok()?;
        cache
            .iter()
            .position(|v| v.key == key)
            .and_then(|i| cache.remove(i))
    };
    let scoped = settings.strokes.iter().any(|s| s.start_frame.is_some());
    let reuse = previous.as_ref().is_some_and(|v| {
        v.settings == *settings
            && v.source.ptr_eq(&Arc::downgrade(&source))
            && (!scoped || v.frame_index == frame_index)
    });
    let slot = if reuse {
        previous.take().unwrap()
    } else {
        let mut temporal = previous
            .take()
            .filter(|v| v.settings == *settings)
            .map(|v| v.temporal)
            .unwrap_or_default();
        let [w, h] = source.resolution();
        if w == 0 || h == 0 || w > 8192 || h > 8192 || w as u64 * h as u64 > MAX_PIXELS {
            crate::custom_effects::report_error(
                "Sky Replacement frame exceeds image budget".into(),
            );
            return None;
        }
        let bytes = source
            .pixels()
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect::<Vec<u8>>();
        let im = RgbaImage::from_raw(w as u32, h as u32, bytes)?;
        let out = match temporal.apply(&im, settings, frame_index) {
            Ok(v) => v,
            Err(e) => {
                crate::custom_effects::report_error(format!("Sky Replacement: {e}"));
                return None;
            }
        };
        let detected = temporal.detected;
        let (texture, pixels) = if detected {
            let pixels = Arc::new(egui::ColorImage::from_rgba_unmultiplied(
                [w, h],
                out.as_raw(),
            ));
            let tex = ctx.load_texture(
                format!("sky-replacement-{key}"),
                pixels.clone(),
                egui::TextureOptions::LINEAR,
            );
            (Some(tex), Some(pixels))
        } else {
            (None, None)
        };
        // Large generated skies need not remain resident in the UI cache.
        if temporal
            .sky
            .as_ref()
            .is_some_and(|(_, im)| im.as_raw().len() > 8 * 1024 * 1024)
        {
            temporal.sky = None;
        }
        RenderSlot {
            key: key.to_owned(),
            source: Arc::downgrade(&source),
            settings: settings.clone(),
            frame_index,
            temporal,
            texture,
            pixels,
        }
    };
    let result = slot.texture.clone();
    if let (Some(tex), Some(pixels)) = (&slot.texture, &slot.pixels) {
        crate::pixel_effects::remember(ctx, tex.id(), pixels.clone());
        crate::frame_cache::retain(ctx, tex);
    }
    if let Ok(mut cache) = store.lock() {
        cache.push_front(slot);
        // A 4K output can dominate the budget by itself; retain at most the
        // current item in that case. Multiple simultaneous effects stay
        // bounded instead of retaining every decoded video frame.
        let mut used = 0usize;
        let mut count = 0;
        for v in cache.iter() {
            let next = used.saturating_add(v.bytes());
            if count > 0 && (next > 28 * 1024 * 1024 || count >= 4) {
                break;
            }
            used = next;
            count += 1;
        }
        cache.truncate(count);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn landscape(w: u32, h: u32, shift: i32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let px = x as f32 / w as f32;
            let py = y as f32 / h as f32;
            let u = (x as i32 - shift) as f32 / w as f32;
            let cloud = ((px - 0.65) / 0.16).powi(2) + ((py - 0.18) / 0.06).powi(2) < 1.;
            let tree = ((u - 0.78) / 0.09).powi(2) + ((py - 0.40) / 0.17).powi(2) < 1.;
            let roof = u > 0.10 && u < 0.43 && py > 0.40 + (u - 0.265).abs() * 0.50 && py < 0.51;
            let facade = u > 0.12 && u < 0.41 && py >= 0.51 && py < 0.76;
            let trunk = (u - 0.78).abs() < 0.014 && py > 0.43 && py < 0.81;
            if tree {
                Rgba([46, 91, 42, 255])
            } else if trunk {
                Rgba([72, 45, 31, 255])
            } else if roof {
                Rgba([112, 57, 35, 255])
            } else if facade {
                Rgba([210, 189, 158, 255])
            }
            // Dark wire, one source pixel in high-res test.
            else if y == h / 4 && x > w / 3 && x < w * 2 / 3 {
                Rgba([24, 25, 29, 255])
            } else if py > 0.68 {
                Rgba([112, 158, 68, 255])
            } else if cloud {
                Rgba([245, 248, 250, 255])
            } else {
                Rgba([
                    (50. + py * 85.) as u8,
                    (116. + py * 90.) as u8,
                    (210. + py * 30.) as u8,
                    255,
                ])
            }
        })
    }
    pub(super) fn settings() -> Settings {
        Settings {
            preset: "sunset-rose".into(),
            threshold: 0.5,
            strength: 1.,
            ..Settings::default()
        }
    }
    fn canopy_fixture(w: u32, h: u32) -> (RgbaImage, GrayImage) {
        let truth = GrayImage::from_fn(w, h, |x, y| {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            let main = u > 0.52 && v < 0.47 + (u * 12.).sin() * 0.022;
            let gaps = [
                (0.31, 0.21, 0.090, 0.067),
                (0.16, 0.33, 0.054, 0.043),
                (0.36, 0.37, 0.045, 0.032),
            ]
            .into_iter()
            .any(|(cx, cy, rx, ry)| ((u - cx) / rx).powi(2) + ((v - cy) / ry).powi(2) < 1.);
            // Thin wires / foreground branches run across the main sky.
            let wire = y == h / 6 && x > w * 57 / 100 && x < w * 94 / 100;
            Luma([if (main || gaps) && !wire { 255 } else { 0 }])
        });
        let im = RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;
            if truth.get_pixel(x, y)[0] > 0 {
                Rgba([
                    (50. + v * 91.) as u8,
                    (116. + v * 79.) as u8,
                    (212. + v * 22.) as u8,
                    255,
                ])
            } else if u > 0.52 && v < 0.49 {
                Rgba([16, 21, 22, 255]) // wire / ridge
            } else if u > 0.50 && v > 0.48 && v < 0.82 {
                if u > 0.65 && u < 0.82 && v > 0.54 && v < 0.68 {
                    Rgba([73, 142, 223, 255]) // blue glass, not sky
                } else {
                    Rgba([202, 179, 142, 255])
                }
            } else if v > 0.83 {
                Rgba([22, 115, 161, 255]) // water-like blue strip
            } else {
                let leaf = ((x * 17 + y * 19) % 39) as u8;
                Rgba([36 + leaf / 3, 85 + leaf, 39 + leaf / 4, 255])
            }
        });
        (im, truth)
    }
    fn accuracy(mask: &GrayImage, truth: &GrayImage) -> (f32, usize, usize) {
        let (mut tp, mut fp, mut missed) = (0usize, 0usize, 0usize);
        for (p, q) in mask.pixels().zip(truth.pixels()) {
            match (p[0] >= 128, q[0] >= 128) {
                (true, true) => tp += 1,
                (true, false) => fp += 1,
                (false, true) => missed += 1,
                _ => {}
            }
        }
        (tp as f32 / (tp + fp + missed).max(1) as f32, fp, missed)
    }
    #[test]
    fn sky_replacement_deep_recovers_known_canopy_gaps_without_blue_windows() {
        let (im, truth) = canopy_fixture(720, 540);
        let fast = sky_mask_mode(&im, 0.5, false).unwrap().unwrap();
        let precise = sky_mask_mode(&im, 0.5, true).unwrap().unwrap();
        let baseline = accuracy(&fast, &truth);
        let improved = accuracy(&precise, &truth);
        eprintln!(
            "Known sky-mask Fast IoU {:.4}, false {}, missed {}; Deep IoU {:.4}, false {}, missed {}",
            baseline.0, baseline.1, baseline.2, improved.0, improved.1, improved.2
        );
        assert!(
            improved.0 > baseline.0 + 0.015,
            "{baseline:?} vs {improved:?}"
        );
        assert!(improved.1 < im.width() as usize * im.height() as usize / 100);
        assert!(precise.get_pixel(223, 113)[0] > 230, "canopy hole lost");
        assert_eq!(precise.get_pixel(520, 320)[0], 0, "blue window replaced");
        assert_eq!(precise.get_pixel(520, 505)[0], 0, "water replaced");
        let cfg = Settings {
            deep: true,
            ..settings()
        };
        let out = apply(&im, &cfg).unwrap();
        assert_ne!(out.get_pixel(223, 113), im.get_pixel(223, 113));
        assert_eq!(out.get_pixel(520, 320), im.get_pixel(520, 320));
        assert_eq!(out.get_pixel(520, 505), im.get_pixel(520, 505));
    }

    #[test]
    fn sky_replacement_manual_only_and_scoped_restore_do_not_leak() {
        use super::super::brush::{Mode, Stroke};
        let indoors = RgbaImage::from_pixel(180, 140, Rgba([169, 120, 75, 255]));
        let add = Stroke {
            mode: Mode::AddSky,
            diameter: 0.12,
            hardness: 1.,
            points: vec![[0.5, 0.2]],
            start_frame: Some(12),
            end_frame: Some(12),
        };
        let mut cfg = Settings {
            deep: true,
            strokes: vec![add.clone()],
            ..settings()
        };
        let mut t = Temporal::default();
        assert!(
            t.apply(&indoors, &cfg, 11).unwrap() == indoors,
            "manual stroke leaked before range"
        );
        assert!(!t.detected);
        assert_ne!(
            t.apply(&indoors, &cfg, 12).unwrap().get_pixel(90, 28),
            indoors.get_pixel(90, 28)
        );
        assert!(t.detected);
        assert!(
            t.history.is_none(),
            "manual-only state must not seed auto stabilization"
        );
        assert!(
            t.apply(&indoors, &cfg, 13).unwrap() == indoors,
            "manual stroke leaked after range"
        );
        assert!(!t.detected);
        assert_eq!(
            t.apply(&indoors, &cfg, 12).unwrap().get_pixel(90, 28),
            apply(
                &indoors,
                &Settings {
                    strokes: vec![Stroke {
                        start_frame: None,
                        end_frame: None,
                        ..add.clone()
                    }],
                    ..cfg.clone()
                }
            )
            .unwrap()
            .get_pixel(90, 28)
        );
        cfg.strokes.push(Stroke {
            mode: Mode::Restore,
            diameter: 0.16,
            ..add
        });
        assert!(
            t.apply(&indoors, &cfg, 12).unwrap() == indoors,
            "larger restore erased the complete soft edge"
        );
        assert!(!t.detected);
    }

    #[test]
    fn sky_replacement_preserves_foreground_and_source_alpha() {
        let mut im = landscape(640, 480, 0);
        im.put_pixel(100, 460, Rgba([90, 123, 45, 128]));
        let copy = im.clone();
        let mask = sky_mask(&im, 0.5).unwrap().unwrap();
        assert!(mask.get_pixel(320, 20)[0] > 245);
        assert!(mask.get_pixel(150, 270)[0] < 5); // facade
        assert!(mask.get_pixel(500, 195)[0] < 5); // foliage
        assert!(mask.get_pixel(300, 120)[0] < 40); // dark wire
        let out = apply(&im, &settings()).unwrap();
        assert_ne!(out.get_pixel(320, 20), im.get_pixel(320, 20));
        assert_eq!(out.get_pixel(150, 270), im.get_pixel(150, 270));
        assert_eq!(out.get_pixel(500, 195), im.get_pixel(500, 195));
        assert_eq!(out.get_pixel(100, 460), im.get_pixel(100, 460));
        assert_eq!(im, copy);
        let mut zero = settings();
        zero.strength = 0.;
        assert_eq!(apply(&im, &zero).unwrap(), im);
    }
    #[test]
    fn sky_replacement_blue_ocean_horizon_is_not_sky() {
        let im = RgbaImage::from_fn(240, 160, |x, y| {
            if y < 78 {
                let fade = y as f32 / 78.;
                Rgba([
                    (70. + 95. * fade) as u8,
                    (130. + 66. * fade) as u8,
                    (214. + 18. * fade) as u8,
                    255,
                ])
            } else {
                let ripple = ((x * 11 + y * 17) % 13) as u8;
                Rgba([20 + ripple, 92 + ripple, 142 + ripple, 255])
            }
        });
        let mask = sky_mask(&im, 0.5).unwrap().unwrap();
        assert!(mask.get_pixel(100, 30)[0] > 240);
        assert_eq!(mask.get_pixel(100, 105)[0], 0);
        let o = apply(&im, &settings()).unwrap();
        assert_eq!(o.get_pixel(100, 110), im.get_pixel(100, 110));
    }
    #[test]
    fn sky_replacement_no_sky_and_invalid_preset_are_explicit() {
        let indoor = RgbaImage::from_fn(128, 96, |x, y| {
            Rgba(if y < 30 {
                [188, 148, 105, 255]
            } else if x < 60 {
                [124, 84, 43, 255]
            } else {
                [111, 106, 96, 255]
            })
        });
        assert!(sky_mask(&indoor, 0.5).unwrap().is_none());
        assert!(sky_mask_mode(&indoor, 0.5, true).unwrap().is_none());
        assert!(apply(&indoor, &settings()).is_err());
        let blank = RgbaImage::from_pixel(96, 96, Rgba([48, 125, 230, 255]));
        assert!(sky_mask(&blank, 0.5).unwrap().is_none());
        assert!(sky_mask_mode(&blank, 0.5, true).unwrap().is_none());
        let invalid = Settings {
            preset: "invalid-preset".into(),
            ..settings()
        };
        assert!(apply(&landscape(128, 96, 0), &invalid).is_err());
    }
    #[test]
    fn sky_lighting_legacy_matching_and_zero_strength() {
        // Old project JSON must still produce the exact sky-only composite.
        let old: Settings =
            serde_json::from_str(r#"{"preset":"sunset-rose","threshold":0.5,"strength":1}"#)
                .unwrap();
        assert_eq!(old.lighting, 0.);
        let im = landscape(240, 180, 0);
        let mut cfg = old.clone();
        let mask = sky_mask_mode(&im, cfg.threshold, cfg.deep)
            .unwrap()
            .unwrap();
        let sky = super::super::render_sky(&cfg.preset, im.width(), im.height()).unwrap();
        let unlit = apply(&im, &cfg).unwrap();
        assert_eq!(unlit, composite(&im, &sky, &mask, 1., 0., &cfg.preset));
        cfg.lighting = 0.65;
        let lit = apply(&im, &cfg).unwrap();
        assert_ne!(*lit.get_pixel(60, 130), *unlit.get_pixel(60, 130));
        assert_eq!(*lit.get_pixel(120, 12), *unlit.get_pixel(120, 12));
        assert!(lit.pixels().zip(im.pixels()).all(|(a, b)| a[3] == b[3]));
        assert_eq!(lit, composite(&im, &sky, &mask, 1., 0.65, &cfg.preset));
        cfg.strength = 0.;
        assert_eq!(apply(&im, &cfg).unwrap(), im);
        cfg.lighting = f32::NAN;
        assert!(cfg.validate().is_err());
    }
    #[test]
    fn sky_lighting_temporal_cut_and_seek_reset_even_between_sky_scenes() {
        let a = landscape(180, 140, 0);
        // Same sky but sharply changed foreground pixels force a scene cut.
        let b = RgbaImage::from_fn(180, 140, |x, y| {
            if y < 38 {
                *a.get_pixel(x, y)
            } else {
                Rgba([231, 196, 145, 255])
            }
        });
        let indoor = RgbaImage::from_pixel(180, 140, Rgba([169, 120, 75, 255]));
        let mut cfg = settings();
        cfg.lighting = 0.65;
        let mut t = Temporal::default();
        assert_eq!(t.apply(&a, &cfg, 0).unwrap(), apply(&a, &cfg).unwrap());
        assert!(t.lighting.is_some());
        let p = t.apply(&b, &cfg, 1).unwrap();
        assert_eq!(p, apply(&b, &cfg).unwrap());
        assert!(t.lighting.is_some());
        assert_eq!(t.apply(&indoor, &cfg, 2).unwrap(), indoor);
        assert!(t.lighting.is_none());
        assert_eq!(t.apply(&a, &cfg, 50).unwrap(), apply(&a, &cfg).unwrap());
        assert_eq!(t.apply(&b, &cfg, 0).unwrap(), apply(&b, &cfg).unwrap());
        t.clear();
        assert!(t.lighting.is_none());
    }
    #[test]
    fn sky_replacement_temporal_seek_and_scene_cut_reset() {
        let a = landscape(180, 140, 0);
        let b = landscape(180, 140, 1);
        let c = landscape(180, 140, 3);
        let indoors = RgbaImage::from_pixel(180, 140, Rgba([169, 120, 75, 255]));
        let mut t = Temporal::default();
        assert_eq!(
            t.apply(&a, &settings(), 0).unwrap(),
            apply(&a, &settings()).unwrap()
        );
        let p = t.apply(&b, &settings(), 1).unwrap();
        assert_eq!(p.get_pixel(140, 65), b.get_pixel(140, 65));
        assert_eq!(t.history.as_ref().unwrap().frame, 1);
        assert_eq!(t.apply(&indoors, &settings(), 2).unwrap(), indoors);
        assert!(t.history.is_none());
        assert_eq!(
            t.apply(&c, &settings(), 3).unwrap(),
            apply(&c, &settings()).unwrap()
        );
        assert_eq!(
            t.apply(&a, &settings(), 0).unwrap(),
            apply(&a, &settings()).unwrap()
        );
        t.clear();
        assert!(t.history.is_none() && t.sky.is_none());
    }
}

#[cfg(test)]
mod native_tests {
    use super::*;
    use crate::state::EditorState;
    use base64::{Engine, engine::general_purpose::STANDARD};
    fn asset_project(mime: &str, name: &str, bytes: Vec<u8>, w: u32, h: u32) -> EditorState {
        use exomotion_shared::project::{FrameRate, Project};
        let mut p = Project::new(
            "sky-replacement-test",
            "Sky test",
            w,
            h,
            FrameRate {
                numerator: 24,
                denominator: 1,
            },
        );
        p.duration_frames = 48;
        let mut s = EditorState::new(p, None);
        let a = crate::media::Asset::from_url(
            name,
            &format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        )
        .unwrap();
        let id = a.insert(&egui::Context::default(), &mut s).unwrap();
        s.select_layer(Some(id));
        s
    }
    fn png(im: &RgbaImage) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(vec![]);
        im.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    }
    fn native_preview(s: &mut EditorState) -> RgbaImage {
        s.sync_project().unwrap();
        let bytes =
            crate::export::preview_png(s.project.clone(), (s.project.width, s.project.height))
                .unwrap();
        image::load_from_memory(&bytes).unwrap().into_rgba8()
    }
    #[test]
    fn sky_replacement_native_photo_archive_roundtrip() {
        let im = super::tests::landscape(192, 144, 0);
        let mut s = asset_project("image/png", "Sky fixture.png", png(&im), 192, 144);
        let base = native_preview(&mut s);
        let original = s.layers[0].source.clone();
        let original_media = s.project.media.clone();
        s.layers[0].sky_replacement = Some(Settings {
            deep: true,
            ..super::tests::settings()
        });
        let changed = native_preview(&mut s);
        assert_ne!(changed.get_pixel(90, 12), base.get_pixel(90, 12));
        assert_eq!(changed.get_pixel(50, 90), base.get_pixel(50, 90));
        assert_eq!(s.layers[0].source, original);
        assert_eq!(
            serde_json::to_value(&s.project.media).unwrap(),
            serde_json::to_value(&original_media).unwrap()
        );
        let zip = crate::archive::zip(&s.project).unwrap();
        let mut reopened = EditorState::new(crate::archive::read(&zip).unwrap(), None);
        assert_eq!(
            reopened.layers[0].sky_replacement,
            s.layers[0].sky_replacement
        );
        assert_eq!(native_preview(&mut reopened), changed);
        reopened.layers[0].sky_replacement = None;
        assert_eq!(native_preview(&mut reopened), base);
    }

    #[test]
    fn sky_replacement_native_held_texture_does_not_reuse_scoped_brush() {
        use crate::sky::brush::{Mode, Stroke};
        let im = RgbaImage::from_pixel(160, 120, Rgba([169, 120, 75, 255]));
        let mut s = asset_project("image/png", "Held interior.png", png(&im), 160, 120);
        let frames = [11, 12, 13];
        s.sync_project().unwrap();
        let (raw, _, _) = crate::export::contact_sheet(s.project.clone(), &frames, 160).unwrap();
        s.layers[0].sky_replacement = Some(Settings {
            deep: true,
            strokes: vec![Stroke {
                mode: Mode::AddSky,
                diameter: 0.12,
                hardness: 1.,
                points: vec![[0.5, 0.2]],
                start_frame: Some(12),
                end_frame: Some(12),
            }],
            ..super::tests::settings()
        });
        s.sync_project().unwrap();
        let (changed, _, _) =
            crate::export::contact_sheet(s.project.clone(), &frames, 160).unwrap();
        let a = image::load_from_memory(&raw).unwrap().into_rgba8();
        let b = image::load_from_memory(&changed).unwrap().into_rgba8();
        assert_ne!(a.get_pixel(160 + 80, 24), b.get_pixel(160 + 80, 24));
        assert!(
            image::imageops::crop_imm(&a, 0, 0, 160, 120).to_image()
                == image::imageops::crop_imm(&b, 0, 0, 160, 120).to_image(),
            "scope leaked before"
        );
        assert!(
            image::imageops::crop_imm(&a, 320, 0, 160, 120).to_image()
                == image::imageops::crop_imm(&b, 320, 0, 160, 120).to_image(),
            "same source reused scoped effect"
        );
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn sky_replacement_native_video_decoded_frames_archive_and_cut() {
        // Actual encoded video, moving tree/roof and an abrupt interior cut.
        // No external footage or copyrighted recording is required.
        let dir = tempfile::tempdir().unwrap();
        let (w, h) = (160, 120);
        let mut raw = Vec::new();
        for i in 0..24 {
            let im = if i < 16 {
                super::tests::landscape(w, h, i)
            } else {
                RgbaImage::from_pixel(w, h, Rgba([169, 120, 75, 255]))
            };
            raw.extend_from_slice(im.as_raw());
        }
        std::fs::write(dir.path().join("frames.rgba"), raw).unwrap();
        let status = std::process::Command::new("ffmpeg")
            .current_dir(dir.path())
            .args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgba",
                "-video_size",
                "160x120",
                "-framerate",
                "24",
                "-i",
                "frames.rgba",
                "-frames:v",
                "24",
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-crf",
                "8",
                "-pix_fmt",
                "yuv420p",
                "video.mp4",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        let mut s = asset_project(
            "video/mp4",
            "Moving sky.mp4",
            std::fs::read(dir.path().join("video.mp4")).unwrap(),
            w,
            h,
        );
        s.sync_project().unwrap();
        let frames = [0, 1, 6, 8, 10, 11, 12, 13, 14, 15, 16, 23];
        let (base, _, _) = crate::export::contact_sheet(s.project.clone(), &frames, 160).unwrap();
        s.layers[0].sky_replacement = Some(Settings {
            deep: true,
            ..super::tests::settings()
        });
        s.sync_project().unwrap();
        let (fx, tile, cols) =
            crate::export::contact_sheet(s.project.clone(), &frames, 160).unwrap();
        assert_eq!(tile, [w, h]);
        assert_eq!(cols, 3);
        let a = image::load_from_memory(&base).unwrap().into_rgba8();
        let b = image::load_from_memory(&fx).unwrap().into_rgba8();
        for (i, &frame) in frames.iter().enumerate() {
            let i = i as u32;
            let (x, y) = ((i % 3) * w, (i / 3) * h);
            if frame < 16 {
                assert_ne!(a.get_pixel(x + 80, y + 10), b.get_pixel(x + 80, y + 10));
                assert_eq!(a.get_pixel(x + 45, y + 86), b.get_pixel(x + 45, y + 86));
            } else {
                assert!(
                    image::imageops::crop_imm(&a, x, y, w, h).to_image()
                        == image::imageops::crop_imm(&b, x, y, w, h).to_image(),
                    "no-sky cut changed frame {frame}"
                );
            }
        }
        // Real scoped correction on a moving decoded frame. Restore one known
        // sky pixel and manually add one known foreground pixel on frame 12
        // only; neither may appear on frame 13 or after the indoor cut.
        use crate::sky::brush::{Mode, Stroke};
        let cfg = s.layers[0].sky_replacement.as_mut().unwrap();
        cfg.strokes = vec![
            Stroke {
                mode: Mode::Restore,
                diameter: 0.10,
                hardness: 1.,
                points: vec![[80. / 159., 10. / 119.]],
                start_frame: Some(12),
                end_frame: Some(12),
            },
            Stroke {
                mode: Mode::AddSky,
                diameter: 0.10,
                hardness: 1.,
                points: vec![[45. / 159., 86. / 119.]],
                start_frame: Some(12),
                end_frame: Some(12),
            },
        ];
        s.sync_project().unwrap();
        let (corrected, _, _) =
            crate::export::contact_sheet(s.project.clone(), &frames, 160).unwrap();
        let c = image::load_from_memory(&corrected).unwrap().into_rgba8();
        for (i, &frame) in frames.iter().enumerate() {
            let i = i as u32;
            let (x, y) = ((i % 3) * w, (i / 3) * h);
            if frame == 12 {
                assert_eq!(
                    c.get_pixel(x + 80, y + 10),
                    a.get_pixel(x + 80, y + 10),
                    "scoped restore failed"
                );
                assert_ne!(
                    c.get_pixel(x + 45, y + 86),
                    a.get_pixel(x + 45, y + 86),
                    "scoped AddSky failed"
                );
            } else {
                assert!(
                    image::imageops::crop_imm(&c, x, y, w, h).to_image()
                        == image::imageops::crop_imm(&b, x, y, w, h).to_image(),
                    "brush leaked to frame {frame}"
                );
            }
        }
        let project = crate::archive::read(&crate::archive::zip(&s.project).unwrap()).unwrap();
        let (reopened, _, _) = crate::export::contact_sheet(project, &frames, 160).unwrap();
        assert!(
            reopened == corrected,
            "reopened sequential corrected frames differ"
        );
    }
}
