//! Persistent normalized source-space sky correction strokes. These make edits
//! independent of preview resolution; video corrections may be scoped to a
//! clip-local inclusive frame interval. Never mutate source pixels.
use image::GrayImage;
use serde::{Deserialize, Serialize};

pub(crate) const MAX_STROKES: usize = 64;
pub(crate) const MAX_POINTS: usize = 96;
const MAX_ALL_POINTS: usize = 1024;
const MAX_WORK: u64 = 140_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    AddSky,
    Restore,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stroke {
    pub mode: Mode,
    /// Diameter as a fraction of the source's shorter edge.
    pub diameter: f32,
    #[serde(default = "hardness")]
    pub hardness: f32,
    pub points: Vec<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_frame: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_frame: Option<i64>,
}
fn hardness() -> f32 {
    0.8
}

pub(crate) fn validate(strokes: &[Stroke]) -> Result<(), String> {
    if strokes.len() > MAX_STROKES
        || strokes.iter().map(|s| s.points.len()).sum::<usize>() > MAX_ALL_POINTS
    {
        return Err("Sky brush exceeds 64 strokes or 1024 total points".into());
    }
    for s in strokes {
        if !s.diameter.is_finite()
            || !(0.001..=0.5).contains(&s.diameter)
            || !s.hardness.is_finite()
            || !(0.0..=1.0).contains(&s.hardness)
            || s.points.is_empty()
            || s.points.len() > MAX_POINTS
            || s.points
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || !(0.0..=1.0).contains(x))
        {
            return Err("Invalid sky brush stroke (diameter 0.001–0.5, hardness 0–1, 1–96 normalized points)".into());
        }
        match (s.start_frame, s.end_frame) {
            (None, None) => {}
            (Some(a), Some(b)) if a >= 0 && b >= a && b <= i32::MAX as i64 => {}
            _ => {
                return Err(
                    "Sky brush frame interval requires both inclusive clip-local endpoints".into(),
                );
            }
        }
    }
    Ok(())
}
fn at(s: &Stroke, frame: i64) -> bool {
    s.start_frame
        .zip(s.end_frame)
        .is_none_or(|(a, b)| a <= frame && frame <= b)
}
pub(crate) fn has_strokes_at(strokes: &[Stroke], frame: i64) -> bool {
    strokes.iter().any(|s| at(s, frame))
}
fn px(p: [f32; 2], w: u32, h: u32) -> [f32; 2] {
    [p[0] * (w - 1) as f32, p[1] * (h - 1) as f32]
}
fn bounds(p: [f32; 2], q: [f32; 2], r: f32, w: u32, h: u32) -> (u32, u32, u32, u32) {
    (
        (p[0].min(q[0]) - r - 1.).floor().clamp(0., (w - 1) as f32) as u32,
        (p[1].min(q[1]) - r - 1.).floor().clamp(0., (h - 1) as f32) as u32,
        (p[0].max(q[0]) + r + 1.).ceil().clamp(0., (w - 1) as f32) as u32,
        (p[1].max(q[1]) + r + 1.).ceil().clamp(0., (h - 1) as f32) as u32,
    )
}
/// Apply to automatic matte in order. Max coverage within each swept stroke
/// avoids changes in opacity when pointer-event frequency varies.
pub(crate) fn apply(mask: &mut GrayImage, strokes: &[Stroke], frame: i64) -> Result<(), String> {
    validate(strokes)?;
    let (w, h) = mask.dimensions();
    if w == 0 || h == 0 {
        return Err("Empty sky mask".into());
    }
    let mut work = 0u64;
    for s in strokes.iter().filter(|s| at(s, frame)) {
        let radius = (s.diameter * w.min(h) as f32 * 0.5).max(0.5);
        let points = s.points.iter().map(|p| px(*p, w, h)).collect::<Vec<_>>();
        let (mut x0, mut y0, mut x1, mut y1) = bounds(points[0], points[0], radius, w, h);
        for &p in &points[1..] {
            let (a, b, c, d) = bounds(p, p, radius, w, h);
            x0 = x0.min(a);
            y0 = y0.min(b);
            x1 = x1.max(c);
            y1 = y1.max(d);
        }
        let rw = x1 - x0 + 1;
        let rh = y1 - y0 + 1;
        work = work.saturating_add(u64::from(rw) * u64::from(rh));
        if work > MAX_WORK {
            return Err("Sky brush operation exceeds render budget; use smaller strokes".into());
        }
        let mut coverage = vec![0u8; rw as usize * rh as usize];
        for i in 0..points.len().saturating_sub(1).max(1) {
            let p = points[i];
            let q = points[(i + 1).min(points.len() - 1)];
            let (a, b, c, d) = bounds(p, q, radius, w, h);
            work = work.saturating_add(u64::from(c - a + 1) * u64::from(d - b + 1));
            if work > MAX_WORK {
                return Err(
                    "Sky brush operation exceeds render budget; use smaller strokes".into(),
                );
            }
            let vx = q[0] - p[0];
            let vy = q[1] - p[1];
            let d2 = vx * vx + vy * vy;
            let feather = (radius * (1. - s.hardness)).max(0.65);
            for y in b..=d {
                for x in a..=c {
                    let dx = x as f32 - p[0];
                    let dy = y as f32 - p[1];
                    let t = if d2 > 1e-8 {
                        ((dx * vx + dy * vy) / d2).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let ds = ((dx - t * vx).powi(2) + (dy - t * vy).powi(2)).sqrt();
                    let v = ((radius + 0.3 - ds) / feather).clamp(0., 1.);
                    let v = (255. * v * v * (3. - 2. * v)).round() as u8;
                    let idx = (y - y0) as usize * rw as usize + (x - x0) as usize;
                    coverage[idx] = coverage[idx].max(v);
                }
            }
        }
        let wanted = if s.mode == Mode::AddSky { 255u16 } else { 0 };
        for y in y0..=y1 {
            for x in x0..=x1 {
                let opacity =
                    u16::from(coverage[(y - y0) as usize * rw as usize + (x - x0) as usize]);
                if opacity == 0 {
                    continue;
                }
                let old = u16::from(mask.get_pixel(x, y)[0]);
                mask.get_pixel_mut(x, y)[0] =
                    ((old * (255 - opacity) + wanted * opacity + 127) / 255) as u8;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn stroke(mode: Mode, points: Vec<[f32; 2]>) -> Stroke {
        Stroke {
            mode,
            diameter: 0.12,
            hardness: 1.,
            points,
            start_frame: None,
            end_frame: None,
        }
    }
    #[test]
    fn sky_brush_restore_add_and_scope() {
        let mut a = GrayImage::new(120, 80);
        let mut b = stroke(Mode::AddSky, vec![[0.2, 0.3], [0.7, 0.3]]);
        b.start_frame = Some(2);
        b.end_frame = Some(4);
        apply(&mut a, &[b.clone()], 1).unwrap();
        assert!(a.pixels().all(|p| p[0] == 0));
        apply(&mut a, &[b.clone()], 3).unwrap();
        assert_eq!(a.get_pixel(60, 24)[0], 255);
        assert_eq!(a.get_pixel(60, 40)[0], 0);
        apply(&mut a, &[stroke(Mode::Restore, vec![[0.5, 0.3]])], 3).unwrap();
        assert_eq!(a.get_pixel(60, 24)[0], 0);
        assert_eq!(a.get_pixel(28, 24)[0], 255);
        b.end_frame = None;
        assert!(validate(&[b]).is_err());
    }
    #[test]
    fn sky_brush_resolution_independent_and_ordered() {
        let strokes = [
            stroke(Mode::AddSky, vec![[0.2, 0.2], [0.8, 0.8]]),
            stroke(Mode::Restore, vec![[0.5, 0.5]]),
        ];
        for (w, h) in [(80, 80), (400, 400)] {
            let mut a = GrayImage::new(w, h);
            apply(&mut a, &strokes, 0).unwrap();
            assert_eq!(a.get_pixel(w / 2, h / 2)[0], 0);
            assert_eq!(a.get_pixel(w / 4, h / 4)[0], 255);
            assert_eq!(a.get_pixel(w - 1, 0)[0], 0);
        }
    }
}

/// Rebase clip-local edits when a clip's in point changes. A move doesn't
/// call this, so source-space paint stays attached to the same local frames.
pub(crate) fn rebase(strokes: &mut Vec<Stroke>, delta: i64, last: Option<i64>) {
    strokes.retain_mut(|s| {
        let (Some(a), Some(b)) = (s.start_frame, s.end_frame) else {
            return true;
        };
        let a = a.saturating_sub(delta);
        let b = b.saturating_sub(delta);
        let limit = last.unwrap_or(i32::MAX as i64).min(i32::MAX as i64);
        if b < 0 || a > limit {
            return false;
        }
        s.start_frame = Some(a.max(0));
        s.end_frame = Some(b.min(limit));
        true
    });
}
#[cfg(test)]
#[test]
fn sky_brush_rebase_local_ranges() {
    let mut a = vec![Stroke {
        mode: Mode::AddSky,
        diameter: 0.1,
        hardness: 1.,
        points: vec![[0.5, 0.5]],
        start_frame: Some(14),
        end_frame: Some(26),
    }];
    rebase(&mut a, 20, None);
    assert_eq!((a[0].start_frame, a[0].end_frame), (Some(0), Some(6)));
    rebase(&mut a, 0, Some(4));
    assert_eq!(a[0].end_frame, Some(4));
    rebase(&mut a, 5, None);
    assert!(a.is_empty());
}
