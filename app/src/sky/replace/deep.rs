//! High-resolution sky island analysis.  Learn a compact color profile from
//! the reliable auto matte, then inspect disconnected candidate components.
//! Canopy gaps require foliage adjacency; cloud holes require surrounding
//! proven sky. Neither similar color alone nor a rectangular blue window is
//! sufficient evidence. This is not a neural/semantic model.
use super::{color_scores, dist, lum};
use std::collections::VecDeque;

const ROW_BANDS: usize = 16;
const BINS: usize = 16 * 16 * 16;
#[derive(Clone, Copy, Default)]
struct Bin {
    count: u32,
    sum: [f32; 3],
}
fn index(p: [f32; 3]) -> usize {
    let [r, g, b] = p.map(|v| (v.clamp(0., 0.999999) * 16.) as usize);
    r * 256 + g * 16 + b
}
fn finalize(b: &[Bin], limit: usize) -> Vec<[f32; 3]> {
    let mut choices = b
        .iter()
        .filter(|v| v.count > 0)
        .copied()
        .collect::<Vec<_>>();
    choices.sort_unstable_by_key(|v| std::cmp::Reverse(v.count));
    choices
        .into_iter()
        .take(limit)
        .map(|v| v.sum.map(|x| x / v.count as f32))
        .collect()
}

struct Profile {
    rows: Vec<Vec<[f32; 3]>>,
    overall: Vec<[f32; 3]>,
}
impl Profile {
    fn learn(
        visited: &[bool],
        colors: &[[f32; 3]],
        chroma: &[[f32; 3]],
        texture: &[f32],
        w: usize,
        h: usize,
    ) -> Self {
        // Quantize instead of retaining arbitrary source pixels. Bounded
        // sixteen 4-bit RGB histograms; row-level palettes preserve gradients.
        let mut bins = vec![Bin::default(); BINS * ROW_BANDS];
        let mut total = vec![Bin::default(); BINS];
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let i = y * w + x;
                if !visited[i]
                    || chroma[i].into_iter().fold(0., f32::max) < 0.55
                    || texture[i] > 0.18
                {
                    continue;
                }
                let p = colors[i];
                let j = index(p);
                for b in [
                    &mut bins[(y * ROW_BANDS / h).min(ROW_BANDS - 1) * BINS + j],
                    &mut total[j],
                ] {
                    b.count += 1;
                    for c in 0..3 {
                        b.sum[c] += p[c];
                    }
                }
            }
        }
        let rows = bins.chunks_exact(BINS).map(|b| finalize(b, 12)).collect();
        Self {
            rows,
            overall: finalize(&total, 36),
        }
    }
    fn near(&self, p: [f32; 3], y: usize, h: usize) -> f32 {
        let row = (y * ROW_BANDS / h).min(ROW_BANDS - 1);
        let mut best = f32::INFINITY;
        for sample in self
            .rows
            .iter()
            .skip(row.saturating_sub(2))
            .take((row + 3).min(ROW_BANDS) - row.saturating_sub(2))
            .flatten()
        {
            best = best.min(dist(p, *sample));
        }
        // When the skyline is irregular a row may have few samples. Global
        // palette remains valid but receives a small penalty.
        for sample in &self.overall {
            best = best.min(dist(p, *sample) + 0.0014);
        }
        best
    }
}

fn neighbors(i: usize, w: usize, h: usize) -> [Option<usize>; 4] {
    let (x, y) = (i % w, i / w);
    [
        x.checked_sub(1).map(|v| y * w + v),
        if x + 1 < w { Some(i + 1) } else { None },
        y.checked_sub(1).map(|v| v * w + x),
        if y + 1 < h { Some(i + w) } else { None },
    ]
}
fn foliage(p: [f32; 3]) -> bool {
    let [r, g, b] = p;
    g > r + 0.025 && g > b + 0.018
}
// A candidate's color/texture core may be separated from the actual
// leaf edge by two or three mixed anti-aliased pixels. Examine a small ring
// instead of classifying its immediate boundary only.
fn near_foliage(colors: &[[f32; 3]], i: usize, w: usize, h: usize) -> bool {
    let (x, y) = (i % w, i / w);
    let (mut leaves, mut total) = (0usize, 0usize);
    for yy in y.saturating_sub(4)..=(y + 4).min(h - 1) {
        for xx in x.saturating_sub(4)..=(x + 4).min(w - 1) {
            // A sparse cross/diamond sample bounds work and considers
            // neighboring actual foliage, not distant trees.
            if x.abs_diff(xx) + y.abs_diff(yy) > 5 {
                continue;
            }
            total += 1;
            let p = colors[yy * w + xx];
            let [r, g, b] = p;
            if foliage(p) || (g > r + 0.025 && g > b - 0.025 && lum(p) < 0.62) {
                leaves += 1;
            }
        }
    }
    leaves >= 3 && (leaves as f32 / total.max(1) as f32) > 0.12
}

fn distance_to_sky(visited: &[bool], w: usize, h: usize) -> Vec<u16> {
    let mut distance = vec![u16::MAX; w * h];
    let mut q = VecDeque::new();
    for i in 0..w * h {
        if visited[i] {
            distance[i] = 0;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        let next = distance[i].saturating_add(1);
        for j in neighbors(i, w, h).into_iter().flatten() {
            if next < distance[j] {
                distance[j] = next;
                q.push_back(j);
            }
        }
    }
    distance
}

pub(super) fn vegetation_fraction(colors: &[[f32; 3]], w: usize, h: usize) -> f32 {
    let upper = (h * 55 / 100).max(1) * w;
    colors[..upper].iter().filter(|p| foliage(**p)).count() as f32 / upper as f32
}
#[derive(Default)]
pub(super) struct Recovery {
    /// Disconnected sky pockets strongly bounded by actual foliage. This is
    /// also evidence for a tiny canopy gap when no large visible sky exists.
    pub leaf_pixels: usize,
    pub cloud_pixels: usize,
}

/// Refine the fine mask using disconnected components rather than increasing
/// sensitivity globally. A 512px analysis is bounded (no per-frame full-size
/// graph or retained raw images) yet preserves leaves and edge structure.
pub(super) fn complete(
    visited: &mut [bool],
    colors: &[[f32; 3]],
    chroma: &[[f32; 3]],
    texture: &[f32],
    w: usize,
    h: usize,
    horizon: Option<usize>,
    blue_ok: bool,
    warm_ok: bool,
    sensitivity: f32,
) -> Recovery {
    let n = w * h;
    let initial = visited.iter().filter(|v| **v).count();
    let vegetation = vegetation_fraction(colors, w, h);
    let canopy = vegetation > 0.17;
    let mostly_canopy = vegetation > 0.30;
    let profile = Profile::learn(visited, colors, chroma, texture, w, h);
    let has_profile = !profile.overall.is_empty();
    if !has_profile && !mostly_canopy {
        return Recovery::default();
    }
    let distance = distance_to_sky(visited, w, h);
    let max_y = visited
        .iter()
        .enumerate()
        .filter(|(_, v)| **v)
        .map(|(i, _)| i / w)
        .max()
        .unwrap_or(0);
    // A distant contour can extend below the image midpoint, but remote
    // unconnected candidates never enter the lower landscape.
    let lower = horizon.unwrap_or_else(|| (max_y + h / 10).max(h * 48 / 100).min(h * 62 / 100));
    let subtle = sensitivity - 0.5;
    let blue_limit = (0.63 - subtle * 0.10).clamp(0.54, 0.72);
    let mut candidate = vec![false; n];
    let mut fit = vec![false; n];
    let profile_limit = 0.0042 + subtle * 0.0015;
    for i in 0..lower.min(h) * w {
        if visited[i] || foliage(colors[i]) || lum(colors[i]) < 0.25 {
            continue;
        }
        let color = chroma[i];
        let blue = blue_ok && color[0] > blue_limit;
        let pale = color[1] > 0.57 - subtle * 0.09;
        let warm = warm_ok && color[2] > 0.64 - subtle * 0.08;
        if !blue && !pale && !warm {
            continue;
        }
        let near = if has_profile {
            profile.near(colors[i], i / w, h)
        } else {
            f32::INFINITY
        };
        fit[i] = near < profile_limit;
        // Pale roofs and sunset-colored facades are particularly ambiguous.
        // They may be recovered only with a matching confirmed profile and
        // proximity; independent sky pockets rely on strong blue evidence.
        candidate[i] = if blue {
            (fit[i] || !has_profile && color[0] > 0.82) && texture[i] < 0.20 + subtle * 0.025
        } else {
            has_profile
                && fit[i]
                && distance[i] < ((w.max(h) as f32 * 0.055) as u16).max(5)
                && texture[i] < 0.17 + subtle * 0.025
        };
    }
    let eligible = candidate.clone();
    let mut result = Recovery::default();
    for i in 0..lower.min(h) * w {
        if !candidate[i] {
            continue;
        }
        candidate[i] = false;
        let mut component = vec![i];
        let mut at = 0usize;
        let mut border = 0usize;
        let mut leaf_edges = 0usize;
        let mut sky_edges = 0usize;
        let mut close = u16::MAX;
        let mut fit_count = 0usize;
        let mut pure_blue = 0usize;
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        while at < component.len() {
            let p = component[at];
            at += 1;
            let (x, y) = (p % w, p / w);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            close = close.min(distance[p]);
            if fit[p] {
                fit_count += 1;
            }
            if chroma[p][0] > 0.74 {
                pure_blue += 1;
            }
            for j in neighbors(p, w, h).into_iter().flatten() {
                if candidate[j] {
                    candidate[j] = false;
                    component.push(j);
                } else if visited[j] {
                    sky_edges += 1;
                    border += 1;
                } else {
                    // Don't count internal edges to already visited candidate
                    // cells as a solid foreground boundary.
                    if eligible[j] {
                        continue;
                    }
                    border += 1;
                    if near_foliage(colors, j, w, h) {
                        leaf_edges += 1;
                    }
                }
            }
        }
        let area = component.len();
        if area < 2 {
            continue;
        }
        let sky_border = sky_edges as f32 / border.max(1) as f32;
        let leaf_border = leaf_edges as f32 / border.max(1) as f32;
        let fit_ratio = fit_count as f32 / area as f32;
        let blue_ratio = pure_blue as f32 / area as f32;
        let upper_center = (y0 + y1) as f32 / (2. * h as f32);
        let fill = area as f32 / ((x1 - x0 + 1) * (y1 - y0 + 1)) as f32;
        let near = close as f32 / w.max(h) as f32;
        let sky_cloud =
            has_profile && fit_ratio > 0.86 && sky_border > 0.45 && area < n / 45 && close <= 4;
        // A gap between tropical leaves often lies far from the main sky,
        // so use higher color agreement instead of a global flood tolerance.
        // Rectangular blue windows on buildings fail the foliage criterion
        // and the shape check; very large disconnected blue surfaces fail.
        let leaf_gap = canopy
            && blue_ok
            && blue_ratio > 0.65
            && leaf_border > 0.24 - subtle * 0.035
            && upper_center < 0.48 + subtle * 0.025
            && (fill < 0.93 || area < 24 || leaf_border > 0.40)
            && area < (n as f32 * (0.035 + subtle * 0.015)) as usize
            && (has_profile && fit_ratio > 0.85 && near < 0.25 + subtle * 0.04
                || mostly_canopy
                    && initial < n / 40
                    && blue_ratio > 0.90
                    && leaf_border > 0.26
                    && upper_center < 0.36);
        // Thin top-edge regions that did not reach the seed threshold can be
        // included when they actually adjoin confirmed sky through an edge.
        let top_fringe = has_profile
            && fit_ratio > 0.94
            && y0 == 0
            && sky_border > 0.28
            && close <= 2
            && area < n / 32;
        if leaf_gap || sky_cloud || top_fringe {
            if leaf_gap {
                result.leaf_pixels += area;
            } else {
                result.cloud_pixels += area;
            }
            for p in component {
                visited[p] = true;
            }
        }
    }

    // A very narrow edge pass extends into the few missing anti-aliased
    // sky pixels around accepted leaf holes. Protect non-sky structures
    // by requiring local profile agreement and two adjacent sky neighbors.
    for _ in 0..4 {
        let prev = visited.to_vec();
        for i in w..lower.min(h).saturating_sub(1) * w {
            if prev[i] || foliage(colors[i]) || lum(colors[i]) < 0.25 {
                continue;
            }
            let near = neighbors(i, w, h)
                .into_iter()
                .flatten()
                .filter(|j| prev[*j])
                .count();
            if near < 2 {
                continue;
            }
            let c = color_scores(colors[i]);
            let score = if blue_ok { c[0] } else { 0. }
                .max(c[1] * 0.92)
                .max(if warm_ok { c[2] } else { 0. });
            if score > 0.43 && profile.near(colors[i], i / w, h) < 0.0036 {
                visited[i] = true;
                result.cloud_pixels += 1;
            }
        }
    }
    result
}
