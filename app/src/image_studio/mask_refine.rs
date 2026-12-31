//! Non-destructive brush refinement of a real foreground mask using the
//! preserved source media. Brush strokes change alpha, never source RGB.
use crate::state::EditorState;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, GrayImage, Luma, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, io::Cursor, sync::Arc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BrushMode {
    #[default]
    Erase,
    Restore,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Stroke {
    pub mode: BrushMode,
    pub diameter: f32,
    #[serde(default = "default_hardness")]
    pub hardness: f32,
    pub points: Vec<[f32; 2]>,
}
fn default_hardness() -> f32 {
    0.8
}
pub(crate) struct Draft {
    project_id: String,
    layer_id: String,
    result_before: Arc<str>,
    origin_id: Option<String>,
    origin_uri: Arc<str>,
    original: RgbaImage,
    alpha: GrayImage,
    undo: VecDeque<GrayImage>,
    changed: bool,
}
const MAX_UNDO_BYTES: usize = 16 * 1024 * 1024;
fn origin(s: &EditorState, l: &crate::state::Layer) -> Option<(Option<String>, Arc<str>)> {
    if let Some(id) = &l.cutout_origin_media {
        if let Some(m) = s.project.media.iter().find(|m| &m.id == id) {
            return Some((Some(id.clone()), m.uri.clone()));
        }
    }
    // Earlier development builds did not store the link. Resolve only
    // a unique preserved source with the exact original cutout name.
    let name = l.name.strip_suffix(" · Cutout")?;
    let mut matches = s
        .active_layers()
        .iter()
        .filter(|p| p.id != l.id && p.name == name && crate::portrait::usable(p));
    let src = matches.next()?.source.clone()?;
    if matches.next().is_some() {
        return None;
    }
    let id = s
        .project
        .media
        .iter()
        .find(|m| m.uri == src)
        .map(|m| m.id.clone());
    Some((id, src))
}
pub(crate) fn available(s: &EditorState, id: &str) -> bool {
    s.active_layers()
        .iter()
        .find(|l| l.id == id)
        .and_then(|l| origin(s, l))
        .is_some()
}
impl Draft {
    pub(crate) fn open(s: &EditorState, id: &str) -> Result<Self, String> {
        let l = s
            .active_layers()
            .iter()
            .find(|l| l.id == id)
            .ok_or("Select a cutout layer")?;
        let (origin_id, origin_uri) = origin(s, l)
            .ok_or("Create a cutout and keep its original image before using Restore")?;
        let result_before = l.source.clone().ok_or("Cutout has no image")?;
        let original = super::decode(&origin_uri, 1)?;
        let result = super::decode(&result_before, 1)?;
        if original.dimensions() != result.dimensions() {
            return Err("Cutout and original dimensions differ".into());
        }
        let alpha = GrayImage::from_fn(original.width(), original.height(), |x, y| {
            Luma([result.get_pixel(x, y)[3].min(original.get_pixel(x, y)[3])])
        });
        Ok(Self {
            project_id: s.project.id.clone(),
            layer_id: id.into(),
            result_before,
            origin_id,
            origin_uri,
            original,
            alpha,
            undo: VecDeque::new(),
            changed: false,
        })
    }
    pub(crate) fn dimensions(&self) -> [u32; 2] {
        [self.original.width(), self.original.height()]
    }
    pub(crate) fn changed(&self) -> bool {
        self.changed
    }
    pub(crate) fn matches(&self, s: &EditorState) -> bool {
        self.project_id == s.project.id
            && s.selected_layer.as_deref() == Some(self.layer_id.as_str())
            && s.active_layers()
                .iter()
                .any(|l| l.id == self.layer_id && l.source.as_ref() == Some(&self.result_before))
    }
    pub(crate) fn begin_stroke(&mut self) {
        let bytes = self.alpha.as_raw().len();
        while !self.undo.is_empty()
            && (self.undo.len() >= 8 || (self.undo.len() + 1) * bytes > MAX_UNDO_BYTES)
        {
            self.undo.pop_front();
        }
        if bytes <= MAX_UNDO_BYTES {
            self.undo.push_back(self.alpha.clone());
        }
    }
    pub(crate) fn undo(&mut self) -> bool {
        if let Some(im) = self.undo.pop_back() {
            self.alpha = im;
            self.changed = true;
            true
        } else {
            false
        }
    }
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub(crate) fn brush(
        &mut self,
        mode: BrushMode,
        diameter: f32,
        hardness: f32,
        from: [f32; 2],
        to: [f32; 2],
    ) -> Result<(), String> {
        if !diameter.is_finite()
            || !(1.0..=512.0).contains(&diameter)
            || !hardness.is_finite()
            || !(0.0..=1.0).contains(&hardness)
            || from
                .iter()
                .chain(to.iter())
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err("Invalid brush size, hardness or normalized point".into());
        }
        let [w, h] = self.dimensions();
        let p = [from[0] * (w - 1) as f32, from[1] * (h - 1) as f32];
        let q = [to[0] * (w - 1) as f32, to[1] * (h - 1) as f32];
        let dist = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        let radius = (diameter * 0.5).max(0.5);
        // Rasterize the capsule swept by the brush segment once per pixel.
        // This avoids a long chain of overlapping alpha dabs and works for
        // sparse pointer events, diagonals and different refresh rates.
        let x0 = (p[0].min(q[0]) - radius - 1.).floor().max(0.) as u32;
        let x1 = (p[0].max(q[0]) + radius + 1.).ceil().min(w as f32 - 1.) as u32;
        let y0 = (p[1].min(q[1]) - radius - 1.).floor().max(0.) as u32;
        let y1 = (p[1].max(q[1]) + radius + 1.).ceil().min(h as f32 - 1.) as u32;
        let v = [q[0] - p[0], q[1] - p[1]];
        let d2 = dist * dist;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let t = if d2 > 1e-8 {
                    (((x as f32 - p[0]) * v[0] + (y as f32 - p[1]) * v[1]) / d2).clamp(0., 1.)
                } else {
                    0.
                };
                let d = ((x as f32 - p[0] - v[0] * t).powi(2)
                    + (y as f32 - p[1] - v[1] * t).powi(2))
                .sqrt();
                let core = radius * hardness;
                let feather = (radius - core).max(0.65);
                let coverage = ((radius + 0.30 - d) / feather).clamp(0., 1.);
                let coverage = coverage * coverage * (3. - 2. * coverage);
                if coverage <= 0. {
                    continue;
                }
                let old = self.alpha.get_pixel(x, y)[0] as f32;
                let wanted = if mode == BrushMode::Restore {
                    self.original.get_pixel(x, y)[3] as f32
                } else {
                    0.
                };
                let value = (old + (wanted - old) * coverage).round().clamp(0., 255.) as u8;
                if value != old as u8 {
                    self.alpha.put_pixel(x, y, Luma([value]));
                    self.changed = true;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn preview(&self, max: u32) -> RgbaImage {
        let [w, h] = self.dimensions();
        let scale = (max as f32 / w.max(h) as f32).min(1.);
        let (ow, oh) = (
            (w as f32 * scale).round().max(1.) as u32,
            (h as f32 * scale).round().max(1.) as u32,
        );
        // Point-sampling preview avoids rescaling the full original buffer
        // every touch frame. Full resolution is retained for the final apply.
        RgbaImage::from_fn(ow, oh, |x, y| {
            let sx = ((u64::from(x) * u64::from(w)) / u64::from(ow)) as u32;
            let sy = ((u64::from(y) * u64::from(h)) / u64::from(oh)) as u32;
            let mut p = *self.original.get_pixel(sx, sy);
            p[3] = self.alpha.get_pixel(sx, sy)[0];
            if p[3] == 0 {
                p.0 = [0, 0, 0, 0];
            }
            p
        })
    }
    pub(crate) fn commit(&self, s: &mut EditorState) -> Result<String, String> {
        if self.project_id != s.project.id
            || !s
                .active_layers()
                .iter()
                .any(|l| l.id == self.layer_id && l.source.as_ref() == Some(&self.result_before))
        {
            return Err("Cutout changed while refining; no changes saved".into());
        }
        if !self.changed {
            return Ok(self.layer_id.clone());
        }
        let [w, h] = self.dimensions();
        let im = self.preview(w.max(h));
        let mut encoded = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(im)
            .write_to(&mut encoded, image::ImageFormat::WebP)
            .map_err(|e| e.to_string())?;
        let bytes = encoded.into_inner();
        if bytes.len() > crate::media::LIMIT {
            return Err("Refined image exceeds native 20 MiB limit".into());
        }
        let mut output = String::from("data:image/webp;base64,");
        STANDARD.encode_string(bytes, &mut output);
        let output: Arc<str> = output.into();
        use exomotion_shared::project::{MediaKind, MediaRef};
        s.record_history();
        let origin_id = self.origin_id.clone().unwrap_or_else(|| {
            let id = crate::state::unique_id("media");
            s.project.media.push(MediaRef {
                id: id.clone(),
                uri: self.origin_uri.clone(),
                kind: MediaKind::Image,
                duration_ms: None,
                width: Some(w),
                height: Some(h),
                checksum_sha256: None,
            });
            id
        });
        let media_id = if let Some(m) = s.project.media.iter().find(|m| m.uri == output) {
            m.id.clone()
        } else {
            let id = crate::state::unique_id("media");
            s.project.media.push(MediaRef {
                id: id.clone(),
                uri: output.clone(),
                kind: MediaKind::Image,
                duration_ms: None,
                width: Some(w),
                height: Some(h),
                checksum_sha256: None,
            });
            id
        };
        if let Some(track) = s.project.tracks.iter_mut().find(|t| t.id == self.layer_id) {
            for clip in &mut track.clips {
                clip.media_id = media_id.clone();
            }
        }
        let l = s
            .active_layers_mut()
            .iter_mut()
            .find(|l| l.id == self.layer_id)
            .ok_or("Cutout no longer exists")?;
        l.source = Some(output);
        l.cutout_origin_media = Some(origin_id);
        s.image_previews.remove(&self.layer_id);
        s.dirty = true;
        s.playing = false;
        s.status = Some("Refined foreground mask saved · original retained".into());
        Ok(self.layer_id.clone())
    }
}
pub(crate) fn apply_strokes(
    s: &mut EditorState,
    id: &str,
    strokes: &[Stroke],
    validate_only: bool,
) -> Result<[u32; 2], String> {
    if strokes.is_empty()
        || strokes.len() > 64
        || strokes.iter().map(|s| s.points.len()).sum::<usize>() > 1024
    {
        return Err("Use 1–64 strokes and at most 1024 points per call".into());
    }
    let mut draft = Draft::open(s, id)?;
    // Cap aggregate swept bounding-box area for interactive workloads.
    let [w, h] = draft.dimensions();
    let mut budget = 0f64;
    for stroke in strokes {
        if stroke.points.is_empty() {
            return Err("Brush stroke requires a point".into());
        }
        let mut prev = stroke.points[0];
        for &pt in &stroke.points {
            budget += ((pt[0] - prev[0]).abs() as f64 * w as f64 + stroke.diameter as f64 + 2.)
                * ((pt[1] - prev[1]).abs() as f64 * h as f64 + stroke.diameter as f64 + 2.);
            if budget > 140_000_000. {
                return Err("Brush request too large; send smaller batches".into());
            }
            draft.brush(stroke.mode, stroke.diameter, stroke.hardness, prev, pt)?;
            prev = pt;
        }
    }
    let dimensions = draft.dimensions();
    if !validate_only {
        draft.commit(s)?;
    }
    Ok(dimensions)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Draft {
        Draft {
            project_id: "p".into(),
            layer_id: "cut".into(),
            result_before: "".into(),
            origin_id: None,
            origin_uri: "".into(),
            original: RgbaImage::from_pixel(100, 100, image::Rgba([80, 140, 210, 200])),
            alpha: GrayImage::from_pixel(100, 100, Luma([200])),
            undo: VecDeque::new(),
            changed: false,
        }
    }
    #[test]
    fn image_mask_refine_erase_restore_size_undo_and_rgb() {
        let mut d = fixture();
        d.begin_stroke();
        d.brush(BrushMode::Erase, 10., 1., [0.5, 0.5], [0.5, 0.5])
            .unwrap();
        assert_eq!(d.alpha.get_pixel(50, 50)[0], 0);
        assert_eq!(d.alpha.get_pixel(63, 50)[0], 200);
        d.begin_stroke();
        d.brush(BrushMode::Erase, 40., 1., [0.5, 0.5], [0.5, 0.5])
            .unwrap();
        assert_eq!(d.alpha.get_pixel(63, 50)[0], 0);
        assert!(d.undo());
        assert_eq!(d.alpha.get_pixel(63, 50)[0], 200);
        d.brush(BrushMode::Restore, 12., 1., [0.5, 0.5], [0.5, 0.5])
            .unwrap();
        assert_eq!(d.alpha.get_pixel(50, 50)[0], 200);
        assert_eq!(d.preview(100).get_pixel(50, 50).0, [80, 140, 210, 200]);
        d.brush(BrushMode::Erase, 8., 1., [0.2, 0.2], [0.8, 0.8])
            .unwrap();
        assert_eq!(d.alpha.get_pixel(50, 50)[0], 0);
        assert!(d
            .brush(BrushMode::Erase, 0., 1., [0., 0.], [1., 1.])
            .is_err());
    }
}
