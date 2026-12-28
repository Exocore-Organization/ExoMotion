//! Rotated ink screens and cell-based rendering. Cell colors are alpha
//! weighted and the original per-pixel silhouette clips the output.
use super::*;
use eframe::egui::{epaint::text::Fonts, Color32, FontId};

fn wrapped(x: f32) -> f32 {
    (x - x.round()).abs()
}

pub(super) fn screen(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let v = |k, d| fx::value(e, k, f, d);
    let dots = fx::key(e) == "halftone";
    let cmyk = fx::key(e) == "cmykhalftone";
    let lines = !dots && !cmyk;
    let style = v("style", if dots { 2. } else { 0. }) as i32;
    let legacy = dots && style == 0;
    let colored = legacy && v("colored", 1.) > 0.;
    let count = v("amount", 100.);
    let pitch = if dots && style < 2 {
        v("cell", 10.) * g.unit
    } else if count <= 0. {
        return src.clone();
    } else {
        g.canvas.min_elem() / count
    };
    let angle = v("angle", 45.);
    let rotated = v("alight", 0.) > 0.;
    let axes = if rotated {
        [-30., 30., -45., 0.]
    } else {
        [-22.5, 22.5, 45., 0.]
    };
    let axes = axes.map(|a| Vec2::angled((angle + a).to_radians()));
    let origin = g.content.center().to_vec2();
    let phase = if legacy {
        0.
    } else {
        v("phase", if lines { 0. } else { 0.5 }).rem_euclid(1.)
    };
    let strength = if legacy { 0.5 } else { v("strength", 0.5) };
    let threshold = |tone: f32| unit_range(tone + 2. * (strength - 0.5) * tone.min(1. - tone));
    let ink = if legacy {
        [0., 0., 0., 1.]
    } else if dots {
        fx::tint(e, "ink", f, 0xff103152)
    } else {
        fx::tint(e, "color1", f, 0xff113355)
    };
    let paper = if legacy {
        [1.; 4]
    } else if dots {
        fx::tint(e, "paper", f, 0xfffcecda)
    } else {
        fx::tint(e, "color2", f, 0xffffeedd)
    };
    let black = v("black", 0.);
    let aa = if cmyk && style == 1 {
        0.
    } else if v("edgeStyle", 0.) >= 0.5 {
        1.5
    } else {
        1.
    };
    let pitch = pitch.max(1.);
    let mut out = src.clone();
    for (x, y, p) in out.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 0) {
        let base = straight(*p);
        let q = (at(x, y) - origin) / pitch;
        let coverage = |tone: f32, idx: usize| {
            if tone <= 0. || tone >= 1. {
                return unit_range(tone);
            }
            let axis = axes[idx];
            let u = wrapped(q.dot(axis) + phase);
            let t = threshold(tone);
            let edge = if lines {
                let t = if style == 1 { t * t * (3. - 2. * t) } else { t };
                t * 0.5 - u
            } else {
                let v = wrapped(q.dot(vec2(-axis.y, axis.x)) + phase);
                // Expand circular dots until they touch, then fill the corners.
                let radius = if t <= std::f32::consts::FRAC_PI_4 {
                    (t / std::f32::consts::PI).sqrt()
                } else {
                    0.5 + 0.207107 * (1. - ((1. - t) / (1. - std::f32::consts::FRAC_PI_4)).sqrt())
                };
                radius - (u * u + v * v).sqrt()
            };
            ramp(edge * pitch, aa)
        };
        *p = if cmyk {
            let common = (1. - base[0].max(base[1]).max(base[2])) * black;
            let k = coverage(common, 3);
            color(map_rgb(base, |b, i| {
                (1. - k) * (1. - coverage((1. - b - common) / (1. - common).max(1e-6), i))
            }))
        } else {
            let darkness = 1. - luminance(base);
            let dye = if colored {
                map_rgb(base, |b, _| {
                    unit_range((b - (1. - darkness)) / darkness.max(1e-6))
                })
            } else {
                ink
            };
            color(scaled(lerp(paper, dye, coverage(darkness, 3)), base[3]))
        };
    }
    out
}

// Use the application's built-in monospace face for arbitrary user text.
// Normalize glyphs to a common baseline and retain actual ink coverage so
// the standard ramps can be ranked independently of the current typeface.
struct Atlas {
    masks: Vec<Vec<u8>>,
    side: usize,
    count: usize,
}
impl Atlas {
    fn new(chars: &str, side: usize, sort: bool) -> Self {
        let mut fonts = Fonts::new(Default::default(), Default::default());
        let mut glyphs = Vec::new();
        let mut view = fonts.with_pixels_per_point(1.);
        for ch in chars
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .chain("|-/\\".chars())
        {
            let layout =
                view.layout_no_wrap(ch.to_string(), FontId::monospace(32.), Color32::WHITE);
            glyphs.push(
                layout
                    .rows
                    .first()
                    .and_then(|row| row.glyphs.first())
                    .copied(),
            );
        }
        let image = view.image();
        let mut masks = Vec::new();
        for glyph in glyphs {
            let mut pixels = vec![0u8; side * side];
            if let Some(g) = glyph {
                let uv = g.uv_rect;
                for (i, p) in pixels.iter_mut().enumerate() {
                    let mut sum = 0u32;
                    for sx in [0.25, 0.75] {
                        for sy in [0.25, 0.75] {
                            let u = (i % side) as f32 + sx;
                            let v = (i / side) as f32 + sy;
                            let dx = (u / side as f32 * g.advance_width - uv.offset.x).floor();
                            let dy =
                                (v / side as f32 * g.line_height - g.pos.y - uv.offset.y).floor();
                            if dx >= 0. && dy >= 0. && dx < uv.size.x && dy < uv.size.y {
                                let x = uv.min[0] as usize + dx as usize;
                                let y = uv.min[1] as usize + dy as usize;
                                sum += image[(x, y)].a() as u32;
                            }
                        }
                    }
                    *p = (sum / 4) as u8;
                }
            }
            masks.push(pixels);
        }
        let count = masks.len() - 4;
        if sort {
            masks[..count].sort_by_cached_key(|p| p.iter().map(|&v| v as u32).sum::<u32>());
        }
        Self { masks, side, count }
    }
    fn sample(&self, q: Vec2, tone: f32, edge: Option<usize>) -> f32 {
        let idx = if let Some(line) = edge {
            self.count + line
        } else if self.count == 0 {
            return 0.;
        } else {
            (tone * (self.count - 1) as f32).round() as usize
        };
        let coord = |v: f32| ((v * self.side as f32) as usize).min(self.side - 1);
        self.masks[idx][coord(q.y) * self.side + coord(q.x)] as f32 / 255.
    }
}

fn pattern(id: usize, q: Vec2, t: f32, n: f32) -> f32 {
    let center = q - Vec2::splat(0.5);
    let rank = match id {
        0 => {
            // ordered 4 by 4 Bayer threshold
            let x = (q.x * n) as usize % 4;
            let y = (q.y * n) as usize % 4;
            ([0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5][y * 4 + x] as f32 + 0.5) / 16.
        }
        2 => wrapped(center.y * 2.) * 2.,
        3 => center.length() * 1.65,
        4 => wrapped(center.x * 2.) * 2.,
        5 => fx::noise((q.x * n) as i32, (q.y * n) as i32, 173),
        6 => wrapped(center.length() * 2.) * 2.,
        7 => return t,
        8 => wrapped(q.x + q.y) * 2.,
        _ => wrapped(q.x - q.y) * 2.,
    };
    if t == 1. || (t > 0. && rank <= t) {
        1.
    } else {
        0.
    }
}

pub(super) fn tiles(src: &RgbaImage, e: &Effect, f: f32, g: Grid) -> RgbaImage {
    let ascii = fx::key(e) == "ascii";
    let v = |k, d| fx::value(e, k, f, d);
    let size = (if ascii {
        v("cell", 12.)
    } else {
        v("tile", 16.)
    } * g.unit)
        .max(1.);
    let detail = v("detail", 8.).round().clamp(2., 16.);
    let steps = v("levels", 8.).round().max(2.) - 1.;
    let offset = Vec2::from(fx::pair(e, "offset", f, [0.; 2])) * g.unit;
    let anchor = g.content.min.to_vec2() + offset;
    let tint = |k, d| fx::tint(e, k, f, d);
    let transparent = if ascii {
        v("backgroundMode", 1.) < 0.5
    } else {
        v("transparent", 0.) > 0.
    };
    let paper = if transparent {
        [0.; 4]
    } else {
        tint("background", 0xff000000)
    };
    let ink = tint(if ascii { "textColor" } else { "foreground" }, 0xffffffff);
    let original = if ascii {
        v("colorMode", 0.) < 0.5
    } else {
        v("original", 0.) > 0.
    };
    let brightness = v("brightness", 0.);
    let contrast = v("contrast", if ascii { 1.2 } else { 1. });
    let invert = v("invert", 0.) > 0.;
    let tone_mode = v("tone", 0.) as usize;
    let edges = v("edges", 0.);
    let charset = v("charset", 0.) as usize;
    let symbols = if ascii {
        match charset {
            0 => " .,:;!i+xtzvsZXY0O8#M%@$",
            1 => " .:-=+*#%@",
            2 => " ░▒▓█",
            3 => "01",
            _ => e
                .parameters
                .get("characters")
                .and_then(|p| p.as_str())
                .unwrap_or(" .:-=+*#%@"),
        }
    } else {
        " i1TFA2Z48BMW"
    };
    let id = v("pattern", 3.) as usize;
    let chaos = if v("chaos", 0.) > 0. {
        v("chaosAmount", 0.25)
    } else {
        0.
    };
    let seed = v("seed", 1.).to_bits()
        ^ ((f * v("chaosSpeed", 0.) / g.fps.max(1.)).floor() as u32).wrapping_mul(0x9e3779b9);
    let random = v("randomPattern", 1.) > 0.;
    let flip = v("flip", 1.) > 0.;
    let scramble = v("scramble", 0.) > 0.;
    let alpha = v("alpha", 1.);
    let atlas = (ascii || id == 1 || (chaos > 0. && random)).then(|| {
        Atlas::new(
            symbols,
            if ascii {
                size.round().clamp(4., 64.) as usize
            } else {
                detail as usize
            },
            charset < 2,
        )
    });
    let (w, h) = src.dimensions();
    let mut out = src.clone();
    let start = (-anchor / size).floor();
    let end = ((vec2(w as f32, h as f32) - anchor) / size).ceil();
    for cy in start.y as i32..end.y as i32 {
        for cx in start.x as i32..end.x as i32 {
            let corner = anchor + vec2(cx as f32, cy as f32) * size;
            let rows = corner.y.round() as u32..((corner.y + size).round() as u32).min(h);
            let cols = corner.x.round() as u32..((corner.x + size).round() as u32).min(w);
            let rng = |stream: u32| fx::noise(cx, cy, seed ^ stream.wrapping_mul(0x85ebca6b));
            let active = rng(1) < chaos;
            let kind = if active && random {
                (rng(2) * 10.) as usize
            } else {
                id
            };
            let (dx, dy) = if active && scramble {
                ((rng(3) * w as f32) as u32, (rng(4) * h as f32) as u32)
            } else {
                (0, 0)
            };
            let mut sum = [0.; 4];
            let mut gradient = Vec2::ZERO;
            for y in rows.clone() {
                for x in cols.clone() {
                    let p = src[((x + dx) % w, (y + dy) % h)].0.map(f32::from);
                    for k in 0..4 {
                        sum[k] += p[k];
                    }
                    if edges > 0. {
                        gradient += ((at(x, y) - corner) / size - Vec2::splat(0.5)) * luminance(p);
                    }
                }
            }
            if sum[3] == 0. && !active {
                continue;
            }
            let mut avg = sum.map(|b| b / sum[3].max(1.));
            avg[3] = 1.;
            let tone = match tone_mode {
                1 => (avg[0] + avg[1] + avg[2]) / 3.,
                2..=4 => avg[tone_mode - 2],
                _ => luminance(avg),
            };
            let mut t = unit_range((tone - 0.5) * contrast + 0.5 + brightness);
            if invert {
                t = 1. - t;
            }
            if !ascii {
                t = (t * steps).round() / steps;
            }
            let edge =
                if edges > 0. && gradient.length() / sum[3].max(1.) > (1. - edges) * 0.12 + 0.01 {
                    Some(if gradient.x.abs() > 2. * gradient.y.abs() {
                        0
                    } else if gradient.y.abs() > 2. * gradient.x.abs() {
                        1
                    } else if gradient.x * gradient.y > 0. {
                        2
                    } else {
                        3
                    })
                } else {
                    None
                };
            for y in rows.clone() {
                for x in cols.clone() {
                    let p = &mut out[(x, y)];
                    if p[3] == 0 {
                        continue;
                    }
                    let mut q =
                        ((at(x, y) - corner) / size).clamp(Vec2::ZERO, Vec2::splat(0.99999));
                    if !ascii {
                        q = ((q * detail).floor() + Vec2::splat(0.5)) / detail;
                    }
                    let mut a = if ascii || kind == 1 {
                        atlas.as_ref().unwrap().sample(q, t, edge)
                    } else {
                        pattern(kind, q, t, detail)
                    };
                    if active
                        && flip
                        && fx::noise(
                            (q.x * detail) as i32,
                            (q.y * detail) as i32,
                            seed ^ rng(5).to_bits(),
                        ) < 0.5
                    {
                        a = 1. - a;
                    }
                    let dye = if original { avg } else { ink };
                    let target = color(scaled(over(scaled(dye, a), paper), p[3] as f32 / 255.));
                    *p = Rgba(std::array::from_fn(|i| {
                        mix(p[i] as f32, target[i] as f32, alpha).round() as u8
                    }));
                }
            }
        }
    }
    out
}
