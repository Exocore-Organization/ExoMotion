//! Dependency-free offline foreground masks. Automatic mode follows the
//! general GrabCut idea (appearance models + graph cut), but uses a small
//! deterministic color model and central-subject prior rather than OpenCV's
//! GMM implementation. An explicit outline is a precise fallback for difficult
//! scenes. No neural model, network service, or licensed weights are required.
use image::{imageops, GrayImage, Luma, RgbaImage};
use std::collections::VecDeque;

const MAX_EDGE: u32 = 192;
const MAX_PIXELS: u64 = 32 * 1024 * 1024;
const INF: u32 = 1_000_000;

#[derive(Clone, Copy, Default)]
struct Edge {
    to: usize,
    rev: usize,
    cap: u32,
}
struct Flow {
    adj: Vec<Vec<Edge>>,
    level: Vec<i32>,
    cur: Vec<usize>,
}
impl Flow {
    fn new(n: usize) -> Self {
        Self {
            adj: (0..n).map(|_| Vec::with_capacity(6)).collect(),
            level: vec![-1; n],
            cur: vec![0; n],
        }
    }
    fn add(&mut self, a: usize, b: usize, forward: u32, reverse: u32) {
        let (ar, br) = (self.adj[b].len(), self.adj[a].len());
        self.adj[a].push(Edge {
            to: b,
            rev: ar,
            cap: forward,
        });
        self.adj[b].push(Edge {
            to: a,
            rev: br,
            cap: reverse,
        });
    }
    fn bfs(&mut self, s: usize, t: usize) -> bool {
        self.level.fill(-1);
        self.level[s] = 0;
        let mut q = VecDeque::new();
        q.push_back(s);
        while let Some(v) = q.pop_front() {
            for e in &self.adj[v] {
                if e.cap != 0 && self.level[e.to] == -1 {
                    self.level[e.to] = self.level[v] + 1;
                    q.push_back(e.to);
                }
            }
        }
        self.level[t] >= 0
    }
    // Iterative blocking-path walk; no unbounded recursion on Android's stack.
    fn path(&mut self, s: usize, t: usize, stack: &mut Vec<(usize, usize, u32)>) -> u32 {
        stack.clear();
        let mut v = s;
        let mut cap = INF;
        loop {
            if v == t {
                for &(a, i, _) in stack.iter() {
                    let e = self.adj[a][i];
                    self.adj[a][i].cap -= cap;
                    self.adj[e.to][e.rev].cap += cap;
                }
                return cap;
            }
            while self.cur[v] < self.adj[v].len() {
                let e = self.adj[v][self.cur[v]];
                if e.cap != 0 && self.level[e.to] == self.level[v] + 1 {
                    break;
                }
                self.cur[v] += 1;
            }
            if self.cur[v] == self.adj[v].len() {
                self.level[v] = -1;
                let Some((a, _, previous_cap)) = stack.pop() else {
                    return 0;
                };
                self.cur[a] += 1;
                v = a;
                cap = previous_cap;
            } else {
                let i = self.cur[v];
                let e = self.adj[v][i];
                stack.push((v, i, cap));
                cap = cap.min(e.cap);
                v = e.to;
            }
        }
    }
    fn foreground(mut self, s: usize, t: usize) -> Vec<bool> {
        let mut stack = Vec::new();
        while self.bfs(s, t) {
            self.cur.fill(0);
            while self.path(s, t, &mut stack) > 0 {}
        }
        self.level.into_iter().map(|v| v >= 0).collect()
    }
}

type Color = [f32; 3];
#[derive(Clone, Copy)]
struct Cluster {
    mean: Color,
    count: f32,
    variance: f32,
}
fn color(p: [u8; 4]) -> Color {
    let [r, g, b, _] = p.map(|v| v as f32 / 255.);
    // Luma/chroma representation gives a cool-blue costume its own cluster
    // instead of equating it with similarly bright warm background pixels.
    [
        0.48 * (r * 0.2126 + g * 0.7152 + b * 0.0722),
        1.15 * (r - g),
        1.15 * (b - g),
    ]
}
fn dist(a: Color, b: Color) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}
fn fit(samples: &[(Color, f32)]) -> Vec<Cluster> {
    if samples.is_empty() {
        return vec![Cluster {
            mean: [0.; 3],
            count: 1.,
            variance: 0.04,
        }];
    }
    let n = 11.min(samples.len());
    let mut means = vec![samples[samples.len() / 2].0];
    while means.len() < n {
        let next = samples
            .iter()
            .max_by(|(a, wa), (b, wb)| {
                let metric = |p: Color, w: f32| {
                    means
                        .iter()
                        .map(|m| dist(p, *m))
                        .fold(f32::INFINITY, f32::min)
                        * (0.2 + w)
                };
                metric(*a, *wa).total_cmp(&metric(*b, *wb))
            })
            .unwrap()
            .0;
        if means.iter().any(|m| dist(*m, next) < 0.00001) {
            break;
        }
        means.push(next);
    }
    let mut clusters = vec![
        Cluster {
            mean: [0.; 3],
            count: 0.,
            variance: 0.01
        };
        means.len()
    ];
    for _ in 0..6 {
        clusters.fill(Cluster {
            mean: [0.; 3],
            count: 0.,
            variance: 0.,
        });
        for &(p, w) in samples {
            let (i, near) = means
                .iter()
                .enumerate()
                .map(|(i, m)| (i, dist(p, *m)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            for j in 0..3 {
                clusters[i].mean[j] += p[j] * w;
            }
            clusters[i].count += w;
            clusters[i].variance += near * w;
        }
        for (i, c) in clusters.iter_mut().enumerate() {
            if c.count > 0.001 {
                for v in &mut c.mean {
                    *v /= c.count;
                }
                c.variance = (c.variance / c.count).clamp(0.0008, 0.035);
                means[i] = c.mean;
            } else {
                c.mean = means[i];
                c.variance = 0.04;
            }
        }
    }
    clusters.retain(|c| c.count > 0.001);
    clusters
}
fn likelihood(p: Color, clusters: &[Cluster]) -> f32 {
    let total = clusters.iter().map(|c| c.count).sum::<f32>().max(1.);
    // Broad variance floor avoids hard class boundaries on lightly textured
    // color gradients. A class's rare-but-real clusters remain usable.
    clusters
        .iter()
        .map(|c| {
            let prior = (c.count / total).max(0.025);
            prior * (-dist(c.mean, p) / (c.variance * 2.2 + 0.0008)).exp()
        })
        .sum::<f32>()
        .max(0.000025)
}
fn validate_outline(outline: &[[f32; 2]]) -> Result<(), String> {
    if outline.is_empty() {
        return Ok(());
    }
    if !(3..=48).contains(&outline.len())
        || outline
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
    {
        return Err("Subject outline needs 3–48 normalized points".into());
    }
    let area: f32 = outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum();
    if area.abs() < 0.001 {
        return Err("Subject outline is too small".into());
    }
    Ok(())
}
fn outline_mask(w: u32, h: u32, outline: &[[f32; 2]]) -> GrayImage {
    // Four subscanlines per pixel. Fractional edge coverage preserves a clean
    // antialiased silhouette without an expensive full-resolution graph.
    let mut g = GrayImage::new(w, h);
    let mut intersections = Vec::with_capacity(outline.len());
    let mut coverage = vec![0f32; w as usize];
    for y in 0..h {
        coverage.fill(0.);
        for dy in [0.125, 0.375, 0.625, 0.875] {
            let py = (y as f32 + dy) / h as f32;
            intersections.clear();
            for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
                if (a[1] > py) != (b[1] > py) {
                    intersections
                        .push(((b[0] - a[0]) * (py - a[1]) / (b[1] - a[1]) + a[0]) * w as f32);
                }
            }
            intersections.sort_by(f32::total_cmp);
            for q in intersections.chunks_exact(2) {
                let l = q[0].clamp(0., w as f32);
                let r = q[1].clamp(0., w as f32);
                for x in l.floor() as u32..(r.ceil() as u32).min(w) {
                    coverage[x as usize] += (r.min(x as f32 + 1.) - l.max(x as f32)).max(0.) * 0.25;
                }
            }
        }
        for x in 0..w {
            g.put_pixel(
                x,
                y,
                Luma([(coverage[x as usize] * 255.).round().clamp(0., 255.) as u8]),
            );
        }
    }
    g
}
pub type FaceHint = ([f32; 2], [f32; 2]);

// Conservative face seed for portraits: a compact connected warm-tone region.
// The optional landmark hint from ExoMotion's existing portrait tool takes
// precedence, so manually adjusted landmarks can preserve eyes and brows.
fn face_hint(img: &RgbaImage) -> Option<FaceHint> {
    let (w, h) = img.dimensions();
    let (w, h) = (w as usize, h as usize);
    let mut skin = vec![false; w * h];
    for y in h / 9..h * 2 / 3 {
        for x in w / 9..w * 8 / 9 {
            let [r, g, b, a] = img.get_pixel(x as u32, y as u32).0.map(i32::from);
            skin[y * w + x] = a > 200
                && r > 100
                && r - g > 7
                && r - b > 12
                && g - b < 32
                && r - g < 75
                && g >= b - 2;
        }
    }
    for dilate in [true, true, false, false] {
        let prev = skin.clone();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                let q = [prev[i], prev[i - 1], prev[i + 1], prev[i - w], prev[i + w]];
                skin[i] = if dilate {
                    q.iter().any(|x| *x)
                } else {
                    q.iter().all(|x| *x)
                };
            }
        }
    }
    let mut best = None;
    for i in 0..skin.len() {
        if !skin[i] {
            continue;
        }
        skin[i] = false;
        let mut stack = vec![i];
        let mut count = 0;
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        while let Some(j) = stack.pop() {
            let (x, y) = (j % w, j / w);
            count += 1;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for k in [
                x.checked_sub(1).map(|x| y * w + x),
                if x + 1 < w { Some(j + 1) } else { None },
                y.checked_sub(1).map(|y| y * w + x),
                if y + 1 < h { Some(j + w) } else { None },
            ]
            .into_iter()
            .flatten()
            {
                if skin[k] {
                    skin[k] = false;
                    stack.push(k);
                }
            }
        }
        let fw = (x1 - x0) as f32 / w as f32;
        let fh = (y1 - y0) as f32 / h as f32;
        let cx = (x0 + x1) as f32 / (2. * w as f32);
        let cy = (y0 + y1) as f32 / (2. * h as f32);
        if count > w * h / 125
            && (0.11..=0.63).contains(&fw)
            && (0.10..=0.57).contains(&fh)
            && (0.22..=0.78).contains(&cx)
        {
            let score = count as f32 * (1. - (cx - 0.5).abs()) * (1. - (cy - 0.37).abs());
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, ([cx, cy], [fw, fh])));
            }
        }
    }
    best.map(|(_, v)| v)
}
fn face_dist(x: f32, y: f32, hint: FaceHint) -> f32 {
    let (c, f) = hint;
    (((x - c[0]) / (f[0] * 0.53)).powi(2) + ((y - c[1]) / (f[1] * 0.62)).powi(2)).sqrt()
}
fn head_dist(x: f32, y: f32, hint: FaceHint) -> f32 {
    let (c, f) = hint;
    (((x - c[0]) / (f[0] * 1.00)).powi(2) + ((y - (c[1] - f[1] * 0.18)) / (f[1] * 1.02)).powi(2))
        .sqrt()
}
fn auto_low(img: &RgbaImage, hint: Option<FaceHint>) -> Result<GrayImage, String> {
    let (w, h) = img.dimensions();
    let (w, h) = (w as usize, h as usize);
    let n = w * h;
    let hint = hint.or_else(|| face_hint(img));
    let colors = img.pixels().map(|p| color(p.0)).collect::<Vec<_>>();
    let alpha = img.pixels().map(|p| p[3]).collect::<Vec<_>>();
    let xy = |i: usize| {
        (
            (i % w) as f32 / (w - 1).max(1) as f32,
            (i / w) as f32 / (h - 1).max(1) as f32,
        )
    };
    let mut fg = Vec::new();
    let mut bg = Vec::new();
    let mut priors = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = xy(i);
        // Central foreground seed, while allowing cropped bodies extending
        // to bottom edges. Stronger background examples near upper corners.
        let center = (((x - 0.48) / 0.43).powi(2) + ((y - 0.49) / 0.54).powi(2)).sqrt();
        let border = x.min(1. - x).min(y);
        let mut p = (0.77 - 0.46 * center).clamp(0.10, 0.88)
            + if y > 0.68 && x > 0.14 && x < 0.86 {
                0.12
            } else {
                0.
            };
        if let Some(f) = hint {
            let hd = head_dist(x, y, f);
            let fd = face_dist(x, y, f);
            if hd < 1.3 {
                p = p.max(0.91 - 0.42 * hd);
            }
            if fd < 0.9 {
                p = p.max(0.95);
            }
            // On a portrait's upper half, reduce broad-center false positives
            // outside the head contour, while leaving costume colors free.
            if y < f.0[1] + f.1[1] * 0.55 && hd > 1.04 {
                p *= 0.78;
            }
        }
        priors.push(p.clamp(0.04, 0.97));
        if i % 3 != 0 {
            continue;
        }
        if alpha[i] > 32 && (center < 0.72 || hint.is_some_and(|f| head_dist(x, y, f) < 0.86)) {
            fg.push((colors[i], 1.0 - center * 0.45));
        }
        if alpha[i] < 16
            || border < 0.085
            || (center > 1.48 && y < 0.54)
            || hint.is_some_and(|f| {
                y < f.0[1] + f.1[1] * 0.12 && head_dist(x, y, f) > 1.22 && x.min(1. - x) < 0.28
            })
        {
            // Lower side edges are weak evidence of background; subjects
            // such as a portrait often extend past the image border.
            let weight = if alpha[i] < 16 {
                2.0
            } else if y < 0.60 {
                1.25
            } else {
                0.22
            };
            bg.push((colors[i], weight));
        }
    }
    if fg.is_empty() || bg.is_empty() {
        return Err(
            "Image is too small or uniform for automatic segmentation; draw an outline".into(),
        );
    }
    let mut fg_model = fit(&fg);
    let mut bg_model = fit(&bg);
    let mut labels = vec![false; n];
    // Estimate smoothness from actual adjacent-color contrast.
    let mut sum = 0.;
    let mut links = 0;
    for i in 0..n {
        if i % w + 1 < w {
            sum += dist(colors[i], colors[i + 1]);
            links += 1;
        }
        if i / w + 1 < h {
            sum += dist(colors[i], colors[i + w]);
            links += 1;
        }
    }
    let contrast = sum / links.max(1) as f32;
    if contrast < 0.0000005 {
        return Err("Image has no detectable foreground contrast; draw an outline".into());
    }
    let beta = 0.5 / contrast.max(0.0002);
    for pass in 0..3 {
        let (s, t) = (n, n + 1);
        let mut graph = Flow::new(n + 2);
        for i in 0..n {
            let (x, y) = xy(i);
            let f = likelihood(colors[i], &fg_model) * priors[i];
            let b = likelihood(colors[i], &bg_model) * (1. - priors[i]);
            let log_ratio = (f / b.max(0.000001)).ln().clamp(-6., 6.);
            let mut fg_cost = (1. + (-log_ratio).max(0.) * 18.).round() as u32;
            let mut bg_cost = (1. + log_ratio.max(0.) * 18.).round() as u32;
            if alpha[i] < 16 {
                fg_cost = INF;
                bg_cost = 0;
            }
            // Corner anchors keep a clean edge but do not mark every border
            // as background (cropped subjects can touch all four sides).
            else if y < 0.035 && (x < 0.06 || x > 0.94) {
                fg_cost = INF;
                bg_cost = 0;
            } else if hint.is_some_and(|f| face_dist(x, y, f) < 0.75) {
                bg_cost = INF;
                fg_cost = 0;
            } else if ((x - 0.50) / 0.14).powi(2) + ((y - 0.52) / 0.15).powi(2) < 1.
                && log_ratio > -0.7
            {
                bg_cost += 110;
            }
            graph.add(s, i, bg_cost, 0);
            graph.add(i, t, fg_cost, 0);
            for j in [
                if i % w + 1 < w { Some(i + 1) } else { None },
                if i / w + 1 < h { Some(i + w) } else { None },
            ]
            .into_iter()
            .flatten()
            {
                let cap = (3. + 65. * (-beta * dist(colors[i], colors[j])).exp()) as u32;
                graph.add(i, j, cap, cap);
            }
        }
        let cut = graph.foreground(s, t);
        labels.copy_from_slice(&cut[..n]);
        let count = labels.iter().filter(|v| **v).count();
        if count < n / 70 || count > n * 98 / 100 {
            return Err(
                "Automatic mask has insufficient subject/background separation; draw an outline"
                    .into(),
            );
        }
        if pass < 2 {
            fg.clear();
            bg.clear();
            for i in (0..n).step_by(3) {
                // Keep spatial prior in the relearn step to avoid swallowing
                // a same-colored region isolated far from the subject.
                if labels[i] {
                    fg.push((colors[i], priors[i].max(0.18)));
                } else {
                    bg.push((colors[i], (1. - priors[i]).max(0.18)));
                }
            }
            fg_model = fit(&fg);
            bg_model = fit(&bg);
        }
    }
    // Preserve the largest central connected component. Small isolated texture
    // islands should not be mistaken for the character; retain a second
    // substantial component in an image with separate foreground parts.
    let mut seen = vec![false; n];
    let mut components: Vec<(f32, Vec<usize>)> = vec![];
    for i in 0..n {
        if seen[i] || !labels[i] {
            continue;
        }
        let mut list = vec![i];
        seen[i] = true;
        let mut at = 0;
        let mut score = 0.;
        while at < list.len() {
            let p = list[at];
            at += 1;
            score += priors[p];
            let (x, y) = (p % w, p / w);
            for q in [
                x.checked_sub(1).map(|x| y * w + x),
                if x + 1 < w { Some(p + 1) } else { None },
                y.checked_sub(1).map(|y| y * w + x),
                if y + 1 < h { Some(p + w) } else { None },
            ]
            .into_iter()
            .flatten()
            {
                if labels[q] && !seen[q] {
                    seen[q] = true;
                    list.push(q);
                }
            }
        }
        components.push((score, list));
    }
    components.sort_by(|a, b| b.0.total_cmp(&a.0));
    let main_score = components.first().map(|v| v.0).unwrap_or_default();
    labels.fill(false);
    for (score, list) in components {
        if score >= main_score * 0.11 {
            for i in list {
                labels[i] = true;
            }
        }
    }
    // Fill tiny enclosed holes in the interior; don't fill larger gaps around
    // limbs or background visible between a character and an arm.
    let mut seen = vec![false; n];
    for i in 0..n {
        if seen[i] || labels[i] {
            continue;
        }
        let mut list = vec![i];
        seen[i] = true;
        let mut at = 0;
        let mut border = false;
        while at < list.len() {
            let p = list[at];
            at += 1;
            let (x, y) = (p % w, p / w);
            border |= x == 0 || x + 1 == w || y == 0 || y + 1 == h;
            for q in [
                x.checked_sub(1).map(|x| y * w + x),
                if x + 1 < w { Some(p + 1) } else { None },
                y.checked_sub(1).map(|y| y * w + x),
                if y + 1 < h { Some(p + w) } else { None },
            ]
            .into_iter()
            .flatten()
            {
                if !labels[q] && !seen[q] {
                    seen[q] = true;
                    list.push(q);
                }
            }
        }
        if !border && list.len() <= n / 900 {
            for p in list {
                labels[p] = true;
            }
        }
    }
    Ok(GrayImage::from_fn(w as u32, h as u32, |x, y| {
        Luma([if labels[y as usize * w + x as usize] {
            255
        } else {
            0
        }])
    }))
}

fn upscale_mat(img: &RgbaImage, low: &RgbaImage, mask: &GrayImage) -> GrayImage {
    let (w, h) = img.dimensions();
    let (lw, lh) = low.dimensions();
    GrayImage::from_fn(w, h, |x, y| {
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
        let values = neighbors.map(|(u, v, _)| mask.get_pixel(u, v)[0]);
        if values.iter().all(|v| *v == values[0]) {
            return Luma([values[0]]);
        }
        let p = color(img.get_pixel(x, y).0);
        let mut weight = 0.;
        let mut sum = 0.;
        for (k, (u, v, spatial)) in neighbors.into_iter().enumerate() {
            let affinity = (-dist(p, color(low.get_pixel(u, v).0)) / 0.006)
                .exp()
                .max(0.015)
                * spatial;
            weight += affinity;
            sum += affinity * values[k] as f32;
        }
        Luma([(sum / weight.max(1e-6)).clamp(0., 255.).round() as u8])
    })
}

/// Return a full-resolution foreground selection, 0 = background, 255 =
/// subject. Source alpha is independent: composite output alpha by multiplying
/// the source alpha by this selection. Existing transparent cutouts are
/// preserved; a supplied outline always takes priority.
pub fn foreground_mask(img: &RgbaImage, outline: &[[f32; 2]]) -> Result<GrayImage, String> {
    foreground_mask_with_face(img, outline, None)
}

/// Optional face hint is (normalized face-center XY, normalized face width/
/// height). Pass the center between eye and mouth landmarks, rather than the
/// forehead's head pivot. Invalid hints are rejected instead of sampling
/// outside image bounds. The hint protects the face but is not a semantic
/// recognition model.
pub fn foreground_mask_with_face(
    img: &RgbaImage,
    outline: &[[f32; 2]],
    hint: Option<FaceHint>,
) -> Result<GrayImage, String> {
    if let Some((c, d)) = hint {
        if c.into_iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
            || d.into_iter()
                .any(|v| !v.is_finite() || !(0.08..=0.85).contains(&v))
        {
            return Err("Invalid normalized face hint".into());
        }
    }
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w as u64 * h as u64 > MAX_PIXELS {
        return Err("Image must be nonempty and no more than 32 megapixels".into());
    }
    validate_outline(outline)?;
    if !outline.is_empty() {
        return Ok(outline_mask(w, h, outline));
    }
    let transparent = img.pixels().filter(|p| p[3] < 16).count();
    if transparent > (w as usize * h as usize) / 100 {
        if transparent == w as usize * h as usize {
            return Err("No visible subject".into());
        }
        return Ok(GrayImage::from_fn(w, h, |x, y| {
            Luma([if img.get_pixel(x, y)[3] > 0 { 255 } else { 0 }])
        }));
    }
    let scale = (MAX_EDGE as f32 / w.max(h) as f32).min(1.);
    let (lw, lh) = (
        (w as f32 * scale).round().max(1.) as u32,
        (h as f32 * scale).round().max(1.) as u32,
    );
    if lw < 5 || lh < 5 {
        return Err("Image is too narrow for automatic segmentation; draw an outline".into());
    }
    let small = imageops::resize(img, lw, lh, imageops::FilterType::Triangle);
    let mask = auto_low(&small, hint)?;
    Ok(upscale_mat(img, &small, &mask))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outline_is_validated_and_antialiased() {
        let im = RgbaImage::from_pixel(101, 100, image::Rgba([0, 1, 2, 255]));
        assert!(foreground_mask(&im, &[[0., 0.], [1., 1.]]).is_err());
        let m = foreground_mask(
            &im,
            &[[0.245, 0.25], [0.75, 0.25], [0.75, 0.75], [0.245, 0.75]],
        )
        .unwrap();
        assert_eq!(m.get_pixel(50, 50)[0], 255);
        assert_eq!(m.get_pixel(10, 10)[0], 0);
        assert!((1..255).contains(&m.get_pixel(24, 50)[0]));
    }
    #[test]
    fn automatic_color_subject() {
        let im = RgbaImage::from_fn(120, 140, |x, y| {
            let inside = ((x as f32 - 60.) / 36.).powi(2) + ((y as f32 - 74.) / 43.).powi(2) < 1.;
            if inside {
                image::Rgba([24, 70, 192, 255])
            } else {
                image::Rgba([227, 188, 120, 255])
            }
        });
        let m = foreground_mask(&im, &[]).unwrap();
        assert!(m.get_pixel(60, 74)[0] > 230);
        assert!(m.get_pixel(0, 0)[0] < 20);
        let correct = im
            .enumerate_pixels()
            .filter(|(x, y, p)| (p[2] > p[0]) == (m.get_pixel(*x, *y)[0] > 127))
            .count();
        assert!(correct > 120 * 140 * 97 / 100, "{correct}");
    }
    #[test]
    fn transparent_cutout_preserved() {
        let im = RgbaImage::from_fn(20, 20, |x, _| {
            image::Rgba([0, 0, 0, if x < 10 { 0 } else { 128 }])
        });
        let m = foreground_mask(&im, &[]).unwrap();
        assert_eq!(m.get_pixel(2, 0)[0], 0);
        assert_eq!(m.get_pixel(15, 0)[0], 255);
    }
    #[test]
    fn uniform_source_requires_guidance() {
        let im = RgbaImage::from_pixel(100, 100, image::Rgba([124, 123, 122, 255]));
        assert!(foreground_mask(&im, &[]).is_err());
        assert!(foreground_mask_with_face(&im, &[], Some(([0.5, 0.5], [0.3, 0.3]))).is_err());
    }
    #[test]
    fn face_hint_retains_core_even_with_similar_background() {
        let im = RgbaImage::from_fn(160, 160, |x, y| {
            let head = ((x as f32 - 80.) / 34.).powi(2) + ((y as f32 - 55.) / 35.).powi(2) < 1.;
            let body = x > 43 && x < 117 && y > 90;
            if body {
                image::Rgba([20, 40, 115, 255])
            } else if head && ((x > 56 && x < 70 || x > 90 && x < 103) && y > 48 && y < 58) {
                image::Rgba([26, 65, 120, 255])
            } else if head {
                image::Rgba([242, 201, 188, 255])
            } else {
                image::Rgba([225, 193, 174, 255])
            }
        });
        let m = foreground_mask_with_face(&im, &[], Some(([0.5, 0.34], [0.43, 0.44]))).unwrap();
        assert!(m.get_pixel(63, 53)[0] > 235);
        assert!(m.get_pixel(80, 55)[0] > 235);
        assert!(m.get_pixel(0, 0)[0] < 20);
    }
    #[test]
    fn flow_finds_min_cut() {
        let mut f = Flow::new(4);
        f.add(2, 0, 100, 0);
        f.add(0, 3, 3, 0);
        f.add(2, 1, 4, 0);
        f.add(1, 3, 100, 0);
        f.add(0, 1, 6, 6);
        let c = f.foreground(2, 3);
        assert!(c[0] && !c[1]);
    }
}
