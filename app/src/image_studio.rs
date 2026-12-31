//! Offline, native Image Studio. All operations create a new editable media
//! layer, preserving the original and using bounded Rust image processing.
use crate::state::EditorState;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, GrayImage, RgbaImage};
use std::{io::Cursor, sync::Arc};

mod cutout;
mod enhance;
mod inpaint;
pub(crate) mod mask_refine;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Operation {
    RemoveBackground,
    RemoveCharacter,
    RebuildBackground,
    Enhance,
}
impl Operation {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::RemoveBackground => "Remove Background",
            Self::RemoveCharacter => "Remove Character",
            Self::RebuildBackground => "Rebuild background",
            Self::Enhance => "Enhance Image",
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Self::RemoveBackground => "Cutout",
            Self::RemoveCharacter => "Background fill",
            Self::RebuildBackground => "New background",
            Self::Enhance => "Enhanced",
        }
    }
}
pub(crate) struct Request {
    project_id: String,
    layer_id: String,
    source: Arc<str>,
    op: Operation,
    outline: Vec<[f32; 2]>,
    face_hint: Option<([f32; 2], [f32; 2])>,
    scale: u8,
    strength: f32,
}
pub(crate) struct Prepared {
    request: Request,
    output: Arc<str>,
    pub(crate) dimensions: [u32; 2],
    pub(crate) guided: bool,
}

const MAX_PIXELS: u64 = 12_000_000;
pub(crate) fn request(
    s: &EditorState,
    id: &str,
    op: Operation,
    outline: &[[f32; 2]],
    scale: u8,
    strength: f32,
) -> Result<Request, String> {
    let l = s
        .active_layers()
        .iter()
        .find(|l| l.id == id)
        .ok_or("Select a still image in the active timeline")?;
    if !crate::portrait::usable(l) {
        return Err("Image Studio requires an embedded PNG, JPEG or WebP still".into());
    }
    if ![1, 2].contains(&scale) || !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
        return Err("Image Studio scale must be 1 or 2; strength 0–1".into());
    }
    let fallback = l
        .portrait
        .as_ref()
        .map(|r| r.motion_region.as_slice())
        .unwrap_or(&[]);
    let outline = if op == Operation::Enhance {
        &[]
    } else if outline.is_empty() {
        fallback
    } else {
        outline
    };
    if !outline.is_empty()
        && (!(3..=48).contains(&outline.len())
            || outline
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)))
    {
        return Err("Use a valid outline of 3–48 normalized points".into());
    }
    Ok(Request {
        project_id: s.project.id.clone(),
        layer_id: id.into(),
        source: l.source.clone().ok_or("Missing source media")?,
        op,
        outline: outline.to_vec(),
        face_hint: l.portrait.as_ref().map(|r| {
            let center = [
                (r.points[1][0] + r.points[2][0] + r.points[3][0]) / 3.,
                (r.points[1][1] + r.points[2][1] + r.points[3][1]) / 3.,
            ];
            (center, r.face_size)
        }),
        scale,
        strength,
    })
}

fn decode(source: &str, scale: u8) -> Result<RgbaImage, String> {
    let (_, data) = source.split_once(',').ok_or("Invalid embedded image")?;
    let bytes = crate::media::raw(data)?;
    let reader = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    let w = u64::from(w) * u64::from(scale);
    let h = u64::from(h) * u64::from(scale);
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > MAX_PIXELS {
        return Err("Image Studio output budget is 12 megapixels, 8192 px per side. Choose a smaller source or 1×.".into());
    }
    Ok(crate::media::decode_image(&bytes)?.into_rgba8())
}
fn cutout_pixels(source: &RgbaImage, mask: &GrayImage) -> Result<RgbaImage, String> {
    if mask.dimensions() != source.dimensions() {
        return Err("Foreground mask dimensions do not match source".into());
    }
    Ok(RgbaImage::from_fn(
        source.width(),
        source.height(),
        |x, y| {
            let mut p = *source.get_pixel(x, y);
            p[3] = ((u16::from(p[3]) * u16::from(mask.get_pixel(x, y)[0]) + 127) / 255) as u8;
            if p[3] == 0 {
                p.0 = [0, 0, 0, 0];
            }
            p
        },
    ))
}
pub(crate) fn process(req: Request) -> Result<Prepared, String> {
    let original = decode(
        &req.source,
        if req.op == Operation::Enhance {
            req.scale
        } else {
            1
        },
    )?;
    let result = match req.op {
        Operation::RemoveBackground => {
            let mask = cutout::foreground_mask_with_face(&original, &req.outline, req.face_hint)?;
            cutout_pixels(&original, &mask)?
        }
        Operation::RemoveCharacter => {
            let mask = cutout::foreground_mask_with_face(&original, &req.outline, req.face_hint)?;
            inpaint::remove_subject(&original, &mask)?
        }
        Operation::RebuildBackground => {
            let mask = cutout::foreground_mask_with_face(&original, &req.outline, req.face_hint)?;
            inpaint::rebuild_background(&original, &mask)?
        }
        Operation::Enhance => enhance::enhance(&original, req.scale, req.strength)?,
    };
    let dimensions = [result.width(), result.height()];
    // A lossless WebP keeps alpha / exact known background colors while
    // avoiding bloated duplicate PNG assets in typical projects.
    let mut encoded = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(result)
        .write_to(&mut encoded, image::ImageFormat::WebP)
        .map_err(|e| format!("Encode result: {e}"))?;
    let bytes = encoded.into_inner();
    if bytes.len() > crate::media::LIMIT {
        return Err(
            "Result exceeds the native 20 MiB image asset limit. Choose a smaller source or 1×."
                .into(),
        );
    }
    let mut output = String::from("data:image/webp;base64,");
    STANDARD.encode_string(bytes, &mut output);
    let guided = !req.outline.is_empty();
    Ok(Prepared {
        request: req,
        output: output.into(),
        dimensions,
        guided,
    })
}
pub(crate) fn commit(s: &mut EditorState, result: Prepared) -> Result<String, String> {
    let r = result.request;
    if s.project.id != r.project_id {
        return Err("Project changed while processing. Result not inserted.".into());
    }
    let source = s
        .active_layers()
        .iter()
        .find(|l| l.id == r.layer_id)
        .ok_or("Source layer no longer exists in the active timeline")?;
    if source.source.as_ref() != Some(&r.source) {
        return Err("Source image changed while processing. Result not inserted.".into());
    }
    let name = source.name.clone();
    s.select_layer(Some(r.layer_id.clone()));
    s.duplicate_selected_layers();
    let id = s
        .selected_layer
        .clone()
        .ok_or("Could not duplicate image")?;
    if id == r.layer_id {
        return Err("Could not duplicate image".into());
    }
    let old = s
        .active_layers_mut()
        .iter_mut()
        .find(|l| l.id == r.layer_id)
        .ok_or("Original image missing")?;
    old.visible = false;
    use exomotion_shared::project::{MediaKind, MediaRef};
    let origin_id = if r.op == Operation::RemoveBackground {
        if let Some(m) = s
            .project
            .media
            .iter()
            .find(|m| m.kind == MediaKind::Image && m.uri == r.source)
        {
            Some(m.id.clone())
        } else {
            let id = crate::state::unique_id("media");
            s.project.media.push(MediaRef {
                id: id.clone(),
                uri: r.source.clone(),
                kind: MediaKind::Image,
                duration_ms: None,
                width: Some(result.dimensions[0]),
                height: Some(result.dimensions[1]),
                checksum_sha256: None,
            });
            Some(id)
        }
    } else {
        None
    };
    let media_id = if let Some(m) = s
        .project
        .media
        .iter()
        .find(|m| m.kind == MediaKind::Image && m.uri == result.output)
    {
        m.id.clone()
    } else {
        let id = crate::state::unique_id("media");
        s.project.media.push(MediaRef {
            id: id.clone(),
            uri: result.output.clone(),
            kind: MediaKind::Image,
            duration_ms: None,
            width: Some(result.dimensions[0]),
            height: Some(result.dimensions[1]),
            checksum_sha256: None,
        });
        id
    };
    let new_name = format!("{} · {}", name, r.op.suffix());
    if let Some(track) = s.project.tracks.iter_mut().find(|t| t.id == id) {
        track.name = new_name.clone();
        track.hidden = false;
        for clip in &mut track.clips {
            clip.media_id = media_id.clone();
        }
    }
    let l = s.selected_mut().ok_or("New image layer missing")?;
    l.source = Some(result.output);
    l.name = new_name;
    l.visible = true;
    // New image is independently editable; don't inherit a mesh authored
    // for a previous image. A portrait can be created again from the cutout.
    l.portrait = None;
    l.rig2d = None;
    l.cutout_origin_media = origin_id;
    s.image_previews.remove(&id);
    s.tab = crate::state::InspectorTab::ImageStudio;
    s.inspector_open = true;
    s.playing = false;
    s.dirty = true;
    s.status = Some(format!(
        "{} · {}×{} · original preserved",
        r.op.label(),
        result.dimensions[0],
        result.dimensions[1]
    ));
    Ok(id)
}
pub(crate) fn apply(
    s: &mut EditorState,
    id: &str,
    op: Operation,
    outline: &[[f32; 2]],
    scale: u8,
    strength: f32,
) -> Result<String, String> {
    let req = request(s, id, op, outline, scale, strength)?;
    let result = process(req)?;
    commit(s, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_studio_cutout_multiplies_source_alpha_without_halos() {
        let im = RgbaImage::from_pixel(3, 1, image::Rgba([50, 100, 200, 128]));
        let mask = GrayImage::from_fn(3, 1, |x, _| {
            image::Luma([if x == 0 {
                0
            } else if x == 1 {
                128
            } else {
                255
            }])
        });
        let out = cutout_pixels(&im, &mask).unwrap();
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(out.get_pixel(1, 0).0, [50, 100, 200, 64]);
        assert_eq!(out.get_pixel(2, 0).0, [50, 100, 200, 128]);
    }
}
