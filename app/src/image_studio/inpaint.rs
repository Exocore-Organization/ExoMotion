//! Offline background completion using source exemplars. All donor pixels
//! come from observed (unmasked) background, never from the removed subject.
//! This deterministic, bounded implementation does not require neural weights,
//! Python, GPU APIs or network access. It synthesizes plausible content, not
//! ground-truth information hidden behind an object.

use image::{GrayImage, Rgba, RgbaImage};
use std::collections::VecDeque;

const WORK_EDGE: u32 = 384;
const MAX_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_DONORS: usize = 112;
const NO_SOURCE: usize = usize::MAX;

#[derive(Clone, Copy)]
struct DonorGrid {
    w: usize,
    h: usize,
    radius: i32,
}

impl DonorGrid {
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x >= 0 && y >= 0 && x < self.w as i32 && y < self.h as i32 {
            Some(y as usize * self.w + x as usize)
        } else {
            None
        }
    }

    fn xy(&self, i: usize) -> (i32, i32) {
        ((i % self.w) as i32, (i / self.w) as i32)
    }
}

/// Integral map of excluded donor pixels, including transparent ones.
fn integral_bad(bad: &[bool], w: usize, h: usize) -> Vec<u32> {
    let stride = w + 1;
    let mut integral = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u32;
        for x in 0..w {
            row += u32::from(bad[y * w + x]);
            integral[(y + 1) * stride + x + 1] = integral[y * stride + x + 1] + row;
        }
    }
    integral
}

fn box_bad(sum: &[u32], w: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> u32 {
    let s = w + 1;
    (sum[y1 * s + x1] + sum[y0 * s + x0]) - sum[y0 * s + x1] - sum[y1 * s + x0]
}

fn make_donors(bad: &[bool], w: usize, h: usize, radius: i32) -> (Vec<usize>, Vec<bool>) {
    let sum = integral_bad(bad, w, h);
    let mut allowed = vec![false; w * h];
    let mut candidates = vec![];
    let r = radius as usize;
    if w <= 2 * r || h <= 2 * r {
        return (candidates, allowed);
    }
    for y in r..h - r {
        for x in r..w - r {
            if box_bad(&sum, w, x - r, y - r, x + r + 1, y + r + 1) == 0 {
                let i = y * w + x;
                allowed[i] = true;
                candidates.push(i);
            }
        }
    }
    (candidates, allowed)
}

fn random(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

/// Boundary-first propagation copies coherent neighborhoods, rather than
/// introducing unrelated content or a flat blur. Propagated donor offsets
/// preserve repeated structures over neighboring patches, and randomized
/// bounded candidates supply alternative source neighborhoods.
fn fill_work(
    original: &[Rgba<u8>],
    holes: &[bool],
    bad: &[bool],
    w: usize,
    h: usize,
) -> Result<Vec<Rgba<u8>>, String> {
    let broad = holes.iter().filter(|&&v| v).count() * 4 > holes.len();
    let mut radius = (if broad { 12i32 } else { 5i32 }).min(((w.min(h) as i32 - 1) / 2).max(0));
    let (mut donors, mut allowed) = make_donors(bad, w, h, radius);
    while donors.len() < 8 && radius > 1 {
        radius -= 1;
        (donors, allowed) = make_donors(bad, w, h, radius);
    }
    if donors.is_empty() {
        return fill_nearest(original, holes, bad, w, h);
    }

    let grid = DonorGrid { w, h, radius };
    let mut data = original.to_vec();
    let mut available = bad.iter().map(|&v| !v).collect::<Vec<_>>();
    let mut guide = vec![NO_SOURCE; original.len()];
    let mut queued = vec![false; original.len()];
    let mut frontier = VecDeque::new();
    let neighbors = |x, y| [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
    for (i, &missing) in holes.iter().enumerate() {
        if !missing {
            continue;
        }
        let (x, y) = grid.xy(i);
        if neighbors(x, y)
            .iter()
            .any(|&(a, b)| grid.index(a, b).is_some_and(|j| available[j]))
        {
            queued[i] = true;
            frontier.push_back(i);
        }
    }

    let mut seed = 0x6a09_e667u32;
    let mut remaining = holes.iter().filter(|&&v| v).count();
    // Fixed number of candidates per patch. Each consumed patch permanently
    // reveals at least one unknown pixel and only unknown pixels are written.
    let mut patch_samples =
        Vec::<(i32, i32, Rgba<u8>, u32)>::with_capacity((radius as usize * 2 + 1).pow(2));
    let mut candidates = Vec::<usize>::with_capacity(MAX_DONORS + 32);
    while remaining > 0 {
        let Some(i) = frontier.pop_front() else {
            break;
        };
        if available[i] {
            continue;
        }
        let (x, y) = grid.xy(i);
        patch_samples.clear();
        candidates.clear();

        // Sample the near boundary at full density; farther comparison
        // samples at stride two keep matching cost independent of megapixels.
        for dy in -grid.radius..=grid.radius {
            for dx in -grid.radius..=grid.radius {
                let Some(j) = grid.index(x + dx, y + dy) else {
                    continue;
                };
                if !available[j] {
                    continue;
                }
                let source_known = !bad[j];
                if source_known || (dx % 2 == 0 && dy % 2 == 0) {
                    patch_samples.push((dx, dy, data[j], if source_known { 5 } else { 2 }));
                }
                if guide[j] != NO_SOURCE
                    && (dx.abs() <= 2 || dy.abs() <= 2)
                    && candidates.len() < 24
                {
                    let (sx, sy) = grid.xy(guide[j]);
                    if let Some(k) = grid.index(sx - dx, sy - dy).filter(|&k| allowed[k]) {
                        if !candidates.contains(&k) {
                            candidates.push(k);
                        }
                    }
                }
                // Prefer source neighborhoods close to the boundary whenever
                // they are fully known. Direction points away from the hole.
                if source_known && candidates.len() < 32 {
                    let nx = x + dx * 2;
                    let ny = y + dy * 2;
                    if let Some(k) = grid.index(nx, ny).filter(|&k| allowed[k]) {
                        if !candidates.contains(&k) {
                            candidates.push(k);
                        }
                    }
                }
            }
        }

        // Deterministic global and local donor exploration. Include the
        // nearest admissible exemplar by sampling a distributed subset.
        let stride = (donors.len() / 48).max(1);
        let closest = donors
            .iter()
            .step_by(stride)
            .min_by_key(|&&k| {
                let (a, b) = grid.xy(k);
                (a - x).pow(2) + (b - y).pow(2)
            })
            .copied();
        if let Some(k) = closest {
            candidates.push(k);
        }
        if donors.len() <= MAX_DONORS {
            candidates.extend(donors.iter().copied());
        } else {
            for _ in 0..MAX_DONORS {
                candidates.push(donors[(random(&mut seed) as usize) % donors.len()]);
            }
        }

        let mut best = donors[0];
        let mut best_cost = u64::MAX;
        let weights: u64 = patch_samples
            .iter()
            .map(|s| u64::from(s.3))
            .sum::<u64>()
            .max(1);
        let diag2 = (w * w + h * h).max(1) as u64;
        for &k in &candidates {
            let (sx, sy) = grid.xy(k);
            let delta2 = ((sx - x).pow(2) + (sy - y).pow(2)) as u64;
            // Weak spatial tie-breaker keeps colors/layout local, but color
            // match wins over distance. All arithmetic is bounded.
            let mut cost = delta2 * 64 * weights / diag2;
            for &(dx, dy, p, weight) in &patch_samples {
                let j = (sy + dy) as usize * w + (sx + dx) as usize;
                let q = original[j];
                let mut e = 0u64;
                for ch in 0..3 {
                    let d = i32::from(p[ch]) - i32::from(q[ch]);
                    e += (d * d) as u64;
                }
                cost += e * u64::from(weight);
                if cost >= best_cost {
                    break;
                }
            }
            if cost < best_cost {
                best_cost = cost;
                best = k;
            }
        }

        let (sx, sy) = grid.xy(best);
        for dy in -grid.radius..=grid.radius {
            for dx in -grid.radius..=grid.radius {
                let Some(j) = grid.index(x + dx, y + dy) else {
                    continue;
                };
                if !holes[j] || available[j] {
                    continue;
                }
                let donor = (sy + dy) as usize * w + (sx + dx) as usize;
                data[j] = original[donor];
                guide[j] = donor;
                available[j] = true;
                remaining -= 1;
                for (nx, ny) in neighbors(x + dx, y + dy) {
                    if let Some(n) = grid.index(nx, ny) {
                        if holes[n] && !available[n] && !queued[n] {
                            queued[n] = true;
                            frontier.push_back(n);
                        }
                    }
                }
            }
        }
    }

    // Isolated regions surrounded only by transparent/excluded pixels still
    // use visible background neighbors, if any, rather than fail mid-project.
    if remaining > 0 {
        let unresolved = holes
            .iter()
            .enumerate()
            .map(|(i, &hole)| hole && !available[i])
            .collect::<Vec<_>>();
        let exclusion = available.iter().map(|&a| !a).collect::<Vec<_>>();
        data = fill_nearest(&data, &unresolved, &exclusion, w, h)?;
    }

    // Feather only synthesized seam pixels. Never touch observed pixels.
    // Use a small edge-aware blend so straight lines and texture stay crisp.
    let old = data.clone();
    for i in 0..data.len() {
        if !holes[i] {
            continue;
        }
        let (x, y) = grid.xy(i);
        let mut acc = [0u32; 3];
        let mut total = 8u32;
        for ch in 0..3 {
            acc[ch] = u32::from(old[i][ch]) * 8;
        }
        for (nx, ny) in neighbors(x, y) {
            let Some(j) = grid.index(nx, ny) else {
                continue;
            };
            if !available[j] {
                continue;
            }
            // Strong edges are intentionally preserved.
            let delta = (0..3)
                .map(|ch| i32::from(old[i][ch]).abs_diff(i32::from(old[j][ch])))
                .sum::<u32>();
            let weight = if delta < 85 {
                2
            } else if delta < 175 {
                1
            } else {
                0
            };
            total += weight;
            for ch in 0..3 {
                acc[ch] += u32::from(old[j][ch]) * weight;
            }
        }
        for ch in 0..3 {
            data[i][ch] = (acc[ch] / total) as u8;
        }
    }
    Ok(data)
}

/// A deterministic nearest-source fallback handles skinny images or masks
/// leaving too little context for a complete donor patch.
fn fill_nearest(
    original: &[Rgba<u8>],
    holes: &[bool],
    bad: &[bool],
    w: usize,
    h: usize,
) -> Result<Vec<Rgba<u8>>, String> {
    let grid = DonorGrid { w, h, radius: 0 };
    let mut output = original.to_vec();
    let mut assigned = vec![false; original.len()];
    let mut queue = VecDeque::new();
    for i in 0..original.len() {
        if !bad[i] {
            assigned[i] = true;
            queue.push_back(i);
        }
    }
    if queue.is_empty() {
        return Err("No visible background remains to reconstruct".into());
    }
    while let Some(i) = queue.pop_front() {
        let (x, y) = grid.xy(i);
        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if let Some(j) = grid.index(nx, ny) {
                if !assigned[j] {
                    assigned[j] = true;
                    output[j] = output[i];
                    queue.push_back(j);
                }
            }
        }
    }
    for (i, &hole) in holes.iter().enumerate() {
        if !hole {
            output[i] = original[i];
        }
    }
    Ok(output)
}

/// Distance to observed context, used to favor coherent low-frequency color
/// instead of a repeated patch collage in deep, mostly occluded interiors.
fn context_distance(bad: &[bool], w: usize, h: usize) -> Vec<u16> {
    let grid = DonorGrid { w, h, radius: 0 };
    let mut distance = vec![u16::MAX; bad.len()];
    let mut queue = VecDeque::new();
    for (i, &b) in bad.iter().enumerate() {
        if !b {
            distance[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let (x, y) = grid.xy(i);
        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if let Some(j) = grid.index(nx, ny) {
                if distance[j] == u16::MAX {
                    distance[j] = distance[i].saturating_add(1);
                    queue.push_back(j);
                }
            }
        }
    }
    distance
}

/// Coarse-to-fine harmonic background colors. Build levels from the observed
/// samples only, solve bounded Laplace relaxation, and use each level to
/// seed the next. This avoids donor seams in large regions while preserving
/// low-frequency lighting and color. Known pixels remain fixed each step.
fn smooth_context(source: &[Rgba<u8>], bad: &[bool], w: usize, h: usize) -> Vec<Rgba<u8>> {
    let mut levels = Vec::new();
    let (mut lw, mut lh) = (w, h);
    loop {
        levels.push((lw, lh));
        if lw.max(lh) <= 24 {
            break;
        }
        lw = lw.div_ceil(2).max(1);
        lh = lh.div_ceil(2).max(1);
    }
    let mut previous = Vec::<Rgba<u8>>::new();
    let (mut pw, mut ph) = (1usize, 1usize);
    let mut global = [0u64; 4];
    let mut count = 0u64;
    for (i, &p) in source.iter().enumerate() {
        if bad[i] {
            continue;
        }
        count += 1;
        for ch in 0..4 {
            global[ch] += u64::from(p[ch]);
        }
    }
    let mean = Rgba(global.map(|n| (n / count.max(1)) as u8));
    for &(lw, lh) in levels.iter().rev() {
        let mut field = vec![[0f32; 4]; lw * lh];
        let mut fixed = vec![false; lw * lh];
        for y in 0..lh {
            let y0 = y * h / lh;
            let y1 = ((y + 1) * h / lh).max(y0 + 1).min(h);
            for x in 0..lw {
                let x0 = x * w / lw;
                let x1 = ((x + 1) * w / lw).max(x0 + 1).min(w);
                let mut n = 0u64;
                let mut sum = [0u64; 4];
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let j = sy * w + sx;
                        if bad[j] {
                            continue;
                        }
                        n += 1;
                        for ch in 0..4 {
                            sum[ch] += u64::from(source[j][ch]);
                        }
                    }
                }
                let i = y * lw + x;
                if n > 0 {
                    field[i] = sum.map(|v| v as f32 / n as f32);
                    fixed[i] = true;
                } else if previous.is_empty() {
                    field[i] = mean.0.map(f32::from);
                } else {
                    field[i] = sample_work(
                        &previous,
                        pw,
                        ph,
                        (x as f32 + 0.5) * pw as f32 / lw as f32 - 0.5,
                        (y as f32 + 0.5) * ph as f32 / lh as f32 - 0.5,
                    )
                    .map(f32::from);
                }
            }
        }
        // Red-black Gauss-Seidel; fixed source samples are not touched.
        let iterations = if lw.max(lh) <= 48 {
            64
        } else if lw.max(lh) <= 96 {
            32
        } else {
            16
        };
        for _ in 0..iterations {
            for parity in 0..2 {
                for y in 0..lh {
                    for x in (((parity + y) & 1)..lw).step_by(2) {
                        let i = y * lw + x;
                        if fixed[i] {
                            continue;
                        }
                        let mut sum = [0f32; 4];
                        let mut n = 0f32;
                        for j in [
                            (x > 0).then(|| i - 1),
                            (x + 1 < lw).then(|| i + 1),
                            (y > 0).then(|| i - lw),
                            (y + 1 < lh).then(|| i + lw),
                        ]
                        .into_iter()
                        .flatten()
                        {
                            for ch in 0..4 {
                                sum[ch] += field[j][ch];
                            }
                            n += 1.;
                        }
                        if n > 0. {
                            field[i] = sum.map(|v| v / n);
                        }
                    }
                }
            }
        }
        previous = field
            .into_iter()
            .map(|p| Rgba(p.map(|v| v.round().clamp(0., 255.) as u8)))
            .collect();
        (pw, ph) = (lw, lh);
    }
    previous
}

/// Suppress obvious patch-to-patch shifts inside a broad hole by gradually
/// transitioning to a source-constrained lighting/color plate. Only subtle
/// high-frequency exemplar detail is retained at long context distances.
fn regularize_deep_holes(
    filled: &mut [Rgba<u8>],
    source: &[Rgba<u8>],
    holes: &[bool],
    bad: &[bool],
    w: usize,
    h: usize,
) {
    let distance = context_distance(bad, w, h);
    if holes
        .iter()
        .enumerate()
        .filter(|(_, h)| **h)
        .map(|(i, _)| distance[i])
        .max()
        .unwrap_or(0)
        < 16
    {
        return;
    }
    let smooth = smooth_context(source, bad, w, h);
    let broad = holes.iter().filter(|&&v| v).count() * 5 > holes.len() * 2;
    // Small separable box filter for restrained donor high-pass texture.
    // No external resampling/filter backend, and no work at original size.
    let mut horizontal = vec![[0u8; 3]; filled.len()];
    for y in 0..h {
        for x in 0..w {
            let lo = x.saturating_sub(3);
            let hi = (x + 3).min(w - 1);
            let mut sum = [0u16; 3];
            for sx in lo..=hi {
                for ch in 0..3 {
                    sum[ch] += u16::from(filled[y * w + sx][ch]);
                }
            }
            horizontal[y * w + x] = sum.map(|v| (v / (hi - lo + 1) as u16) as u8);
        }
    }
    let mut blurred = vec![[0u8; 3]; filled.len()];
    for y in 0..h {
        for x in 0..w {
            let lo = y.saturating_sub(3);
            let hi = (y + 3).min(h - 1);
            let mut sum = [0u16; 3];
            for sy in lo..=hi {
                for ch in 0..3 {
                    sum[ch] += u16::from(horizontal[sy * w + x][ch]);
                }
            }
            blurred[y * w + x] = sum.map(|v| (v / (hi - lo + 1) as u16) as u8);
        }
    }
    for i in 0..filled.len() {
        if !holes[i] {
            continue;
        }
        // Texture preserves nearby recognizable edges. Far away, use a
        // smooth interpolated plate and very restrained donor texture.
        let t = ((f32::from(distance[i]) - if broad { 1.5 } else { 4. })
            / if broad { 20. } else { 42. })
        .clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        let local = blurred[i];
        for ch in 0..3 {
            let detail = (f32::from(filled[i][ch]) - f32::from(local[ch])).clamp(-23., 23.)
                * if broad { 0.18 } else { 0.36 };
            let reconstructed = f32::from(smooth[i][ch]) + detail;
            let v = f32::from(filled[i][ch]) * (1. - t) + reconstructed * t;
            filled[i][ch] = v.round().clamp(0., 255.) as u8;
        }
    }
}

fn sample_work(data: &[Rgba<u8>], w: usize, h: usize, x: f32, y: f32) -> [u8; 4] {
    let x = x.clamp(0., (w - 1) as f32);
    let y = y.clamp(0., (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    std::array::from_fn(|c| {
        let a = f32::from(data[y0 * w + x0][c]) * (1. - tx) + f32::from(data[y0 * w + x1][c]) * tx;
        let b = f32::from(data[y1 * w + x0][c]) * (1. - tx) + f32::from(data[y1 * w + x1][c]) * tx;
        (a * (1. - ty) + b * ty).round().clamp(0., 255.) as u8
    })
}

/// Remove a foreground using its alpha/selection mask. Every original pixel
/// with mask value zero is copied byte-for-byte. Non-zero selects material
/// for replacement from the known source. Soft edges blend at most the
/// low-confidence part of the boundary.
pub fn remove_subject(img: &RgbaImage, mask: &GrayImage) -> Result<RgbaImage, String> {
    let (w, h) = img.dimensions();
    if mask.dimensions() != (w, h) || w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Invalid image/mask dimensions for background completion".into());
    }
    if !mask.pixels().any(|p| p[0] != 0) {
        return Ok(img.clone());
    }

    let scale = (WORK_EDGE as f64 / f64::from(w.max(h))).min(1.);
    let ww = (f64::from(w) * scale).round().max(1.) as usize;
    let hh = (f64::from(h) * scale).round().max(1.) as usize;
    let mut source = vec![Rgba([0, 0, 0, 0]); ww * hh];
    let mut holes = vec![false; ww * hh];
    let mut bad = vec![false; ww * hh];
    // A working cell containing any foreground is excluded as a donor.
    // Average only observed opaque pixels; this prevents color bleeding
    // from a subject into the generated background during downsampling.
    for y in 0..hh {
        let y0 = (y as u64 * u64::from(h) / hh as u64) as u32;
        let y1 = (((y + 1) as u64 * u64::from(h) / hh as u64) as u32)
            .max(y0 + 1)
            .min(h);
        for x in 0..ww {
            let x0 = (x as u64 * u64::from(w) / ww as u64) as u32;
            let x1 = (((x + 1) as u64 * u64::from(w) / ww as u64) as u32)
                .max(x0 + 1)
                .min(w);
            let mut sum = [0u64; 4];
            let mut n = 0u64;
            let mut erase = false;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = img.get_pixel(sx, sy);
                    if mask.get_pixel(sx, sy)[0] != 0 {
                        erase = true;
                        continue;
                    }
                    if p[3] < 32 {
                        continue;
                    }
                    n += 1;
                    for ch in 0..4 {
                        sum[ch] += u64::from(p[ch]);
                    }
                }
            }
            let i = y * ww + x;
            holes[i] = erase;
            bad[i] = erase || n == 0;
            if n > 0 {
                source[i] = Rgba(sum.map(|v| (v / n) as u8));
            }
        }
    }
    if bad.iter().all(|&v| v) {
        return Err("No visible background patch remains; reduce the removal selection".into());
    }
    let mut filled = fill_work(&source, &holes, &bad, ww, hh)?;
    regularize_deep_holes(&mut filled, &source, &holes, &bad, ww, hh);
    let result = RgbaImage::from_fn(w, h, |x, y| {
        let a = mask.get_pixel(x, y)[0];
        let p = *img.get_pixel(x, y);
        if a == 0 {
            return p;
        }
        let mut q = sample_work(
            &filled,
            ww,
            hh,
            (x as f32 + 0.5) * ww as f32 / w as f32 - 0.5,
            (y as f32 + 0.5) * hh as f32 / h as f32 - 0.5,
        );
        // Reconstructed material is opaque if all its observed donor pixels are.
        // Preserve soft selections without leaving strong character halos.
        let mix = (u32::from(a) * 2).min(255);
        for ch in 0..4 {
            q[ch] = ((u32::from(p[ch]) * (255 - mix) + u32::from(q[ch]) * mix + 127) / 255) as u8;
        }
        Rgba(q)
    });
    Ok(result)
}

/// Rebuild an entirely new, clean *defocused* background inspired by observed
/// source colors and texture. This is deliberately distinct from inpainting:
/// unlike `remove_subject`, the unselected pixels are also regenerated, so
/// thin missed character fragments and patch seams are not left as outlines.
/// A rebuild is useful when a foreground hid most of the frame, and a new
/// coherent soft backdrop is preferable to a guessed detailed scene.
pub fn rebuild_background(img: &RgbaImage, mask: &GrayImage) -> Result<RgbaImage, String> {
    let (w, h) = img.dimensions();
    if mask.dimensions() != (w, h) || w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Invalid image/mask dimensions for background rebuild".into());
    }
    let scale = (96. / f64::from(w.max(h))).min(1.);
    let ww = (f64::from(w) * scale).round().max(1.) as usize;
    let hh = (f64::from(h) * scale).round().max(1.) as usize;
    let mut source = vec![Rgba([0, 0, 0, 255]); ww * hh];
    let mut bad = vec![true; ww * hh];
    let mut global = [0u64; 3];
    let mut global_n = 0u64;
    let mut global_min = 255u8;
    let mut global_max = 0u8;
    // Analyze only observed image cells and reject uncertain boundary cells.
    // A coarse cell touching any selected material is not used to infer the
    // background style. Averaging visible context also avoids copying an
    // accidental sharp foreground fragment missed by the outline.
    for y in 0..hh {
        let y0 = (y as u64 * u64::from(h) / hh as u64) as u32;
        let y1 = (((y + 1) as u64 * u64::from(h) / hh as u64) as u32)
            .max(y0 + 1)
            .min(h);
        for x in 0..ww {
            let x0 = (x as u64 * u64::from(w) / ww as u64) as u32;
            let x1 = (((x + 1) as u64 * u64::from(w) / ww as u64) as u32)
                .max(x0 + 1)
                .min(w);
            let mut sum = [0u64; 3];
            let mut n = 0u64;
            let mut contains_subject = false;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    if mask.get_pixel(sx, sy)[0] != 0 {
                        contains_subject = true;
                        continue;
                    }
                    let p = img.get_pixel(sx, sy);
                    if p[3] < 200 {
                        continue;
                    }
                    n += 1;
                    for ch in 0..3 {
                        sum[ch] += u64::from(p[ch]);
                    }
                }
            }
            let i = y * ww + x;
            if n > 0 && !contains_subject {
                bad[i] = false;
                let rgb = sum.map(|s| (s / n) as u8);
                source[i] = Rgba([rgb[0], rgb[1], rgb[2], 255]);
                let l = (u16::from(rgb[0]) * 54 + u16::from(rgb[1]) * 183 + u16::from(rgb[2]) * 19)
                    / 256;
                global_min = global_min.min(l as u8);
                global_max = global_max.max(l as u8);
                for ch in 0..3 {
                    global[ch] += u64::from(rgb[ch]);
                }
                global_n += 1;
            }
        }
    }
    if global_n == 0 {
        return Err("No observed background colors remain to rebuild from".into());
    }
    // Ignore a narrow boundary collar for robust global/style interpolation
    // when substantial real context exists. A small mask with very thin
    // context still falls back to genuine surviving color samples.
    let grid = DonorGrid {
        w: ww,
        h: hh,
        radius: 0,
    };
    let mut eroded = bad.clone();
    for i in 0..bad.len() {
        if bad[i] {
            continue;
        }
        let (x, y) = grid.xy(i);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if grid.index(x + dx, y + dy).is_some_and(|j| bad[j]) {
                    eroded[i] = true;
                }
            }
        }
    }
    if eroded.iter().filter(|&&b| !b).count() >= 16 {
        bad = eroded;
    }
    let palette = global.map(|v| (v / global_n) as u8);
    let tone = smooth_context(&source, &bad, ww, hh);

    // Downsample the source-guided solution into very broad color/lighting
    // anchors. Bilinear interpolation then creates a unified new backdrop
    // instead of reusing original fine shapes or cutout remnants.
    let aw = 12usize.min(ww).max(1);
    let ah = 12usize.min(hh).max(1);
    let mut anchors = vec![Rgba([0, 0, 0, 255]); aw * ah];
    for y in 0..ah {
        let y0 = y * hh / ah;
        let y1 = ((y + 1) * hh / ah).max(y0 + 1).min(hh);
        for x in 0..aw {
            let x0 = x * ww / aw;
            let x1 = ((x + 1) * ww / aw).max(x0 + 1).min(ww);
            let mut sum = [0u64; 3];
            let mut n = 0u64;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = tone[sy * ww + sx];
                    n += 1;
                    for ch in 0..3 {
                        sum[ch] += u64::from(p[ch]);
                    }
                }
            }
            let v = sum.map(|v| (v / n.max(1)) as u8);
            anchors[y * aw + x] = Rgba([v[0], v[1], v[2], 255]);
        }
    }
    // Measured source orientation controls the direction of subtle,
    // continuous tonal streaks (e.g. mostly vertical architecture). All
    // fine texture/lighting below is freshly synthesized in this image.
    let mut xx = 0f32;
    let mut xy = 0f32;
    let mut yy = 0f32;
    for y in 1..hh.saturating_sub(1) {
        for x in 1..ww.saturating_sub(1) {
            let i = y * ww + x;
            if [i, i - 1, i + 1, i - ww, i + ww].iter().any(|&j| bad[j]) {
                continue;
            }
            let l = |p: Rgba<u8>| {
                f32::from(p[0]) * 0.21 + f32::from(p[1]) * 0.72 + f32::from(p[2]) * 0.07
            };
            let gx = l(source[i + 1]) - l(source[i - 1]);
            let gy = l(source[i + ww]) - l(source[i - ww]);
            xx += gx * gx;
            yy += gy * gy;
            xy += gx * gy;
        }
    }
    let angle = 0.5 * (2. * xy).atan2(xx - yy);
    let (sn, cs) = angle.sin_cos();
    let energy = ((xx - yy).powi(2) + 4. * xy * xy).sqrt() / (xx + yy).max(1.);
    let contrast = f32::from(global_max.saturating_sub(global_min));
    let texture_amp = (contrast * 0.035).clamp(0.2, 4.0);
    let grain_amp = (contrast * 0.007).clamp(0.15, 1.25);
    Ok(RgbaImage::from_fn(w, h, |x, y| {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let c = sample_work(&anchors, aw, ah, u * aw as f32 - 0.5, v * ah as f32 - 0.5);
        let axis = (u - 0.5) * cs + (v - 0.5) * sn;
        let cross = -(u - 0.5) * sn + (v - 0.5) * cs;
        let texture = texture_amp
            * energy
            * ((axis * 37. + cross * 4.).sin() * 0.48
                + (axis * 71. - cross * 9.).sin() * 0.25
                + (axis * 17.).sin() * 0.27);
        let random = |x: u32, y: u32| {
            let mut z = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b) ^ 0x243f_6a88;
            random(&mut z) as f32 / u32::MAX as f32 - 0.5
        };
        let grain = random(x, y) * grain_amp;
        // Gentle broad center light and edge shading, scaled to the actual
        // observed contrast. Small low-contrast sources stay understated.
        let dist = ((u - 0.48).powi(2) * 1.1 + (v - 0.37).powi(2) * 0.75).sqrt();
        let light = contrast.min(120.) * 0.045 * (1. - (dist * 2.3).min(1.5));
        let rgb = std::array::from_fn::<u8, 3, _>(|ch| {
            let base = f32::from(c[ch]) * 0.94 + f32::from(palette[ch]) * 0.06;
            (base + texture + grain + light).round().clamp(0., 255.) as u8
        });
        Rgba([rgb[0], rgb[1], rgb[2], 255])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn image_inpaint_preserves_background_and_reconstructs_missing_region() {
        let mut img = RgbaImage::from_fn(96, 80, |x, y| {
            Rgba([45 + (x % 8) as u8, 110 + (y % 6) as u8, 160, 255])
        });
        let mask = GrayImage::from_fn(96, 80, |x, y| {
            Luma([if (24..72).contains(&x) && (20..60).contains(&y) {
                255
            } else {
                0
            }])
        });
        for (x, y, p) in img.enumerate_pixels_mut() {
            if mask.get_pixel(x, y)[0] != 0 {
                *p = Rgba([255, 0, 15, 255]);
            }
        }
        let r = remove_subject(&img, &mask).unwrap();
        assert_eq!(r.dimensions(), img.dimensions());
        for (x, y, p) in r.enumerate_pixels() {
            if mask.get_pixel(x, y)[0] == 0 {
                assert_eq!(p, img.get_pixel(x, y));
            } else {
                assert!(
                    (42..58).contains(&p[0])
                        && (105..122).contains(&p[1])
                        && p[2] == 160
                        && p[3] == 255
                );
            }
        }
        assert!(r.pixels().any(|p| p[0] == 45));
        assert_eq!(r, remove_subject(&img, &mask).unwrap());
    }

    #[test]
    fn image_inpaint_rejects_full_selection_and_keeps_empty_mask() {
        let img = RgbaImage::from_pixel(9, 7, Rgba([13, 52, 97, 255]));
        assert!(remove_subject(&img, &GrayImage::from_pixel(9, 7, Luma([255]))).is_err());
        assert!(remove_subject(&img, &GrayImage::new(8, 7)).is_err());
        assert_eq!(remove_subject(&img, &GrayImage::new(9, 7)).unwrap(), img);
    }

    #[test]
    fn image_inpaint_thin_context_fallback_and_soft_mask() {
        let mut img = RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]));
        let mut mask = GrayImage::from_pixel(4, 4, Luma([255]));
        mask.put_pixel(0, 0, Luma([0]));
        img.put_pixel(0, 0, Rgba([25, 80, 130, 255]));
        assert_eq!(
            remove_subject(&img, &mask).unwrap().get_pixel(3, 3),
            img.get_pixel(0, 0)
        );
    }
    #[test]
    fn image_inpaint_clean_rebuild_does_not_copy_character_colors() {
        let mut img = RgbaImage::from_pixel(120, 100, Rgba([70, 130, 180, 255]));
        let mask = GrayImage::from_fn(120, 100, |x, y| {
            Luma([if x > 8 && x < 111 && y > 6 { 255 } else { 0 }])
        });
        for (x, y, p) in img.enumerate_pixels_mut() {
            if mask.get_pixel(x, y)[0] != 0 {
                *p = Rgba([255, 0, 0, 255]);
            }
        }
        let r = rebuild_background(&img, &mask).unwrap();
        assert!(r
            .pixels()
            .all(|p| p[0] < 90 && p[1] > 110 && p[2] > 160 && p[3] == 255));
        assert_eq!(r, rebuild_background(&img, &mask).unwrap());
        assert_eq!(r.dimensions(), img.dimensions());
    }
}
