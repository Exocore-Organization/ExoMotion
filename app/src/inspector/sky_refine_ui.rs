//! Source-space sky mask editor, separate from layer transforms. Draft edits
//! persist only on Apply and are rendered in both preview/export thereafter.
use super::*;
use crate::sky::{
    self,
    brush::{self, Mode, Stroke as BrushStroke},
    replace::Settings,
};
use image::{GrayImage, RgbaImage};
use std::sync::Arc;

struct Pixels {
    source: RgbaImage,
    sky: RgbaImage,
    base: GrayImage,
}
#[derive(Clone)]
struct Session {
    project: String,
    layer: String,
    before: Option<Settings>,
    source_stamp: Option<Arc<str>>,
    video: bool,
    frame: i64,
    last_frame: i64,
    end: i64,
    range: bool,
    config: Settings,
    pixels: Arc<Pixels>,
    texture: egui::TextureHandle,
    mode: Mode,
    diameter: f32, // fraction of shorter source axis
    hardness: f32,
    overlay: bool,
    original: bool,
    active: Option<usize>,
    error: Option<String>,
}
fn key() -> egui::Id {
    egui::Id::unique("sky-refinement-session")
}
fn get(ctx: &egui::Context) -> Option<Session> {
    ctx.data(|d| d.get_temp(key()))
}
fn put(ctx: &egui::Context, v: Session) {
    ctx.data_mut(|d| d.insert_temp(key(), v));
}
fn clear(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<Session>(key());
    });
}
fn source_stamp(s: &EditorState, l: &Layer) -> Option<Arc<str>> {
    l.source.clone().or_else(|| {
        s.project
            .tracks
            .iter()
            .find(|t| t.id == l.id)
            .and_then(|t| t.clips.first())
            .and_then(|c| s.project.media.iter().find(|m| m.id == c.media_id))
            .map(|m| m.uri.clone())
    })
}
fn matches(v: &Session, s: &EditorState) -> bool {
    v.project == s.project.id
        && s.selected_layer.as_deref() == Some(v.layer.as_str())
        && s.selected()
            .is_some_and(|l| l.sky_replacement == v.before && source_stamp(s, l) == v.source_stamp)
}
pub(crate) fn prune(ctx: &egui::Context, s: &EditorState) {
    if let Some(v) = get(ctx) {
        if s.tab != InspectorTab::SkyReplacement || !s.inspector_open || !matches(&v, s) {
            clear(ctx);
        }
    }
}
fn view(
    p: &Pixels,
    cfg: &Settings,
    frame: i64,
    overlay: bool,
    original: bool,
) -> Result<egui::ColorImage, String> {
    let (w, h) = p.source.dimensions();
    let mut mask = p.base.clone();
    brush::apply(&mut mask, &cfg.strokes, frame)?;
    let mut out = if original {
        p.source.clone()
    } else {
        sky::replace::composite(
            &p.source,
            &p.sky,
            &mask,
            cfg.strength,
            cfg.lighting,
            &cfg.preset,
        )
    };
    if overlay && !original {
        for (x, y, a) in out.enumerate_pixels_mut() {
            let t = f32::from(mask.get_pixel(x, y)[0]) / 255. * 0.42;
            for (i, color) in [34., 214., 167.].into_iter().enumerate() {
                a[i] = (f32::from(a[i]) * (1. - t) + color * t).round() as u8;
            }
        }
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        out.as_raw(),
    ))
}
fn refresh(v: &mut Session) {
    match view(&v.pixels, &v.config, v.frame, v.overlay, v.original) {
        Ok(img) => {
            v.texture.set(img, egui::TextureOptions::LINEAR);
            v.error = None;
        }
        Err(e) => v.error = Some(e),
    }
}
pub(crate) fn start(ctx: &egui::Context, s: &mut EditorState, cfg: Settings) -> Result<(), String> {
    cfg.validate()?;
    let l = s.selected().ok_or("Select an image or video")?;
    if !sky::usable(l) {
        return Err("Sky brush requires a supported image or video".into());
    }
    let video = sky::is_motion_media(l);
    if video && (s.playhead_sec < l.start_sec || s.playhead_sec >= l.end_sec) {
        return Err("Seek to a visible frame of this video first".into());
    }
    let frame = if video {
        s.frame(s.playhead_sec - l.start_sec).max(0)
    } else {
        0
    };
    let last_frame = (s.frame(l.end_sec - l.start_sec) - 1).max(frame);
    let source = if video {
        let ready = ctx.data(|d| {
            d.get_temp::<(String, i64, bool)>(egui::Id::unique("sky-brush-decoded-ready"))
        });
        if !ready.is_some_and(|(project, frame, ready)| {
            ready && project == s.project.id && frame == s.frame(s.playhead_sec)
        }) {
            return Err("Wait for the requested video frame to finish decoding".into());
        }
        let (tex, _) = s
            .image_previews
            .get(&l.id)
            .ok_or("Wait for the decoded video frame to appear before opening the brush")?;
        let img = crate::pixel_effects::source(ctx, l, tex.id())
            .ok_or("Decoded video frame is not ready")?;
        let [w, h] = img.resolution();
        let data = img
            .pixels()
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect::<Vec<_>>();
        RgbaImage::from_raw(w as u32, h as u32, data).ok_or("Invalid decoded frame")?
    } else {
        let src = l.source.as_deref().ok_or("Missing image source")?;
        let bytes = crate::media::raw(src.split_once(',').ok_or("Invalid image source")?.1)?;
        crate::media::decode_image(&bytes)?
            .thumbnail(960, 960)
            .into_rgba8()
    };
    let source = if source.width().max(source.height()) > 960 {
        image::DynamicImage::ImageRgba8(source)
            .thumbnail(960, 960)
            .into_rgba8()
    } else {
        source
    };
    let (w, h) = source.dimensions();
    let base = sky::replace::sky_mask_mode(&source, cfg.threshold, cfg.deep)?
        .unwrap_or_else(|| GrayImage::new(w, h));
    let sky = sky::render_sky(&cfg.preset, w, h)?;
    let pixels = Arc::new(Pixels { source, sky, base });
    let img = view(&pixels, &cfg, frame, false, false)?;
    let texture = ctx.load_texture("sky-mask-edit-draft", img, egui::TextureOptions::LINEAR);
    let v = Session {
        project: s.project.id.clone(),
        layer: l.id.clone(),
        before: l.sky_replacement.clone(),
        source_stamp: source_stamp(s, l),
        video,
        frame,
        last_frame,
        end: frame,
        range: false,
        config: cfg,
        pixels,
        texture,
        mode: Mode::AddSky,
        diameter: 0.045,
        hardness: 0.8,
        overlay: false,
        original: false,
        active: None,
        error: None,
    };
    s.playing = false;
    s.viewport_drag = None;
    put(ctx, v);
    ctx.request_repaint();
    Ok(())
}

pub(crate) fn draw(ui: &mut egui::Ui, s: &mut EditorState) -> bool {
    let Some(mut v) = get(ui.ctx()) else {
        return false;
    };
    if s.tab != InspectorTab::SkyReplacement || !matches(&v, s) {
        clear(ui.ctx());
        return false;
    }
    let p = theme::palette();
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(10,5)).show(ui,|ui|{
        ui.horizontal(|ui|{
            ui.label(egui::RichText::new("Refine sky mask").font(theme::font_bold(13.)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                ui.label(egui::RichText::new(if v.video{format!("FRAME {}",v.frame)}else{"SOURCE VIEW".into()}).font(theme::font_medium(10.)).color(p.accent));
            });
        });
        let body=(ui.available_height()-44.).max(40.);
        egui::ScrollArea::vertical().id_salt("sky-brush-controls").max_height(body).auto_shrink([false,false]).show(ui,|ui|{
            ui.horizontal(|ui|{
                let w=(ui.available_width()-5.)/2.;
                if ui.add_sized([w,32.],egui::Button::new("Paint sky").selected(v.mode==Mode::AddSky)).clicked(){v.mode=Mode::AddSky;v.original=false;}
                if ui.add_sized([w,32.],egui::Button::new("Restore foreground").selected(v.mode==Mode::Restore)).clicked(){v.mode=Mode::Restore;v.original=false;}
            });
            let mut diameter=v.diameter*100.;
            if super::compact::parameter_ruler(ui,"Brush size",&mut diameter,0.1,50.,1,"%").changed(){v.diameter=diameter/100.;}
            let mut hardness=v.hardness*100.;
            if super::compact::parameter_ruler(ui,"Hardness",&mut hardness,0.,100.,0,"%").changed(){v.hardness=hardness/100.;}
            ui.horizontal(|ui|{
                if ui.checkbox(&mut v.overlay,"Mask overlay").changed(){v.original=false;refresh(&mut v);}
                if ui.checkbox(&mut v.original,"Original").changed(){refresh(&mut v);}
            });
            if v.video{
                ui.horizontal(|ui|{
                    if ui.checkbox(&mut v.range,"Frame range").changed(){v.end=v.frame;}
                    if v.range{
                        ui.label("Through");
                        ui.add(egui::DragValue::new(&mut v.end).range(v.frame..=v.last_frame).speed(1));
                    }else{ui.label("This frame only");}
                });
                ui.label(egui::RichText::new("New strokes use this clip-local range; no automatic tracking.").size(10.).color(p.text_muted));
            }
            ui.horizontal(|ui|{
                let has=!v.config.strokes.is_empty();
                if ui.add_enabled(has,egui::Button::new("Undo stroke")).clicked(){v.config.strokes.pop();v.active=None;refresh(&mut v);}
                if ui.add_enabled(has,egui::Button::new("Reset brush")).clicked(){v.config.strokes.clear();v.active=None;refresh(&mut v);}
                ui.label(egui::RichText::new(format!("{}/{}",v.config.strokes.len(),brush::MAX_STROKES)).size(10.).color(p.text_muted));
            });
            if let Some(e)=&v.error{ui.label(egui::RichText::new(e).color(p.danger));}
            else{ui.label(egui::RichText::new("Paint missed sky or restore original detail. Pinch to zoom, lock the view for precision.").size(10.).color(p.text_muted));}
        });
        let mut finish=false;
        ui.horizontal(|ui|{
            let w=(ui.available_width()-6.)*0.64;
            if ui.add_enabled(v.error.is_none(),egui::Button::new(egui::RichText::new("Apply mask").color(p.accent).font(theme::font_bold(12.))).fill(p.nav_active_bg).stroke(Stroke::new(1.,p.accent_dark)).min_size(Vec2::new(w,34.))).clicked(){
                match sky::configure(s,&v.layer,Some(v.config.clone()),false){
                    Ok(_)=>{s.status=Some("Sky mask saved · original media unchanged".into());finish=true;ui.ctx().request_repaint();}
                    Err(e)=>v.error=Some(e)
                }
            }
            if ui.add_sized([ui.available_width(),34.],egui::Button::new("Cancel")).clicked(){s.status=Some("Sky mask draft discarded".into());finish=true;}
        });
        if finish{clear(ui.ctx());}else{put(ui.ctx(),v);}
    });
    true
}
pub(crate) fn stage(
    ui: &mut egui::Ui,
    s: &mut EditorState,
    bounds: Rect,
    allow_input: bool,
) -> bool {
    if s.tab != InspectorTab::SkyReplacement {
        clear(ui.ctx());
        return false;
    }
    let Some(mut v) = get(ui.ctx()) else {
        return false;
    };
    if !matches(&v, s) {
        clear(ui.ctx());
        return false;
    }
    s.playing = false;
    let (w, h) = v.pixels.source.dimensions();
    let fit = crate::viewport::fit_stage(bounds, w as f32 / h.max(1) as f32, 5.);
    let area = Rect::from_center_size(
        fit.center() + crate::viewport::canvas_offset(s, bounds),
        fit.size() * s.zoom_pct as f32 / 100.,
    );
    let painter = ui.painter_at(bounds);
    painter.rect_filled(bounds, 0., theme::palette().viewport);
    let clip = area.intersect(bounds);
    painter.rect_filled(clip, 0., Color32::from_gray(24));
    painter.image(
        v.texture.id(),
        area,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
    let _response = ui.interact(
        clip,
        egui::Id::unique(("sky-refine-canvas", &v.layer)),
        // Keep the same hit-test sense even under the HUD. egui resolves
        // a new press against the previous frame; a hover-only registration
        // after clicking Lock would otherwise swallow the first brush drag.
        Sense::click_and_drag(),
    );
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(("sky-refine-rect", &s.project.id)), area));
    let (pos, pressed, down, released, multi) = ui.input(|i| {
        (
            i.pointer.interact_pos().or(i.pointer.hover_pos()),
            i.pointer.button_pressed(egui::PointerButton::Primary),
            i.pointer.primary_down(),
            i.pointer.button_released(egui::PointerButton::Primary),
            i.multi_touch().is_some(),
        )
    });
    if !allow_input || multi {
        // A multi-touch gesture or HUD press must not create a paint stroke.
        if let Some(i) = v.active.take() {
            if i + 1 == v.config.strokes.len() {
                v.config.strokes.pop();
                refresh(&mut v);
            }
        }
    } else if pressed || (v.active.is_some() && (down || released)) {
        // Use raw press/move/release so a just-clicked canvas HUD cannot
        // steal the next valid paint gesture. The brush owns only a press
        // that began inside its source-space rectangle.
        if let Some(pos) = pos.filter(|p| clip.contains(*p)) {
            let pt = ((pos - area.min) / area.size()).clamp(Vec2::ZERO, Vec2::splat(1.));
            let pt = [pt.x, pt.y];
            if v.original {
                v.original = false;
            }
            if v.active.is_none() {
                if v.config.strokes.len() >= brush::MAX_STROKES {
                    v.error = Some("Brush limit reached. Undo or reset a stroke.".into());
                } else {
                    let new = BrushStroke {
                        mode: v.mode,
                        diameter: v.diameter,
                        hardness: v.hardness,
                        points: vec![pt],
                        start_frame: v.video.then_some(v.frame),
                        end_frame: v.video.then_some(if v.range { v.end } else { v.frame }),
                    };
                    v.config.strokes.push(new);
                    if let Err(e) = brush::validate(&v.config.strokes) {
                        v.config.strokes.pop();
                        v.error = Some(e);
                    } else {
                        v.active = Some(v.config.strokes.len() - 1);
                        refresh(&mut v);
                    }
                }
            } else if let Some(i) = v.active {
                let points = &mut v.config.strokes[i].points;
                if points.len() < brush::MAX_POINTS
                    && points.last().is_none_or(|q| {
                        ((q[0] - pt[0]).powi(2) + (q[1] - pt[1]).powi(2)).sqrt() > 0.0015
                    })
                {
                    points.push(pt);
                    if let Err(e) = brush::validate(&v.config.strokes) {
                        v.config.strokes[i].points.pop();
                        v.error = Some(e);
                    } else {
                        refresh(&mut v);
                    }
                }
            }
            ui.ctx().request_repaint();
        } else {
            v.active = None;
        }
    }
    if released || !down {
        v.active = None;
    }
    if let Some(pos) = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|p| allow_input && clip.contains(*p))
    {
        let radius = v.diameter * area.width().min(area.height()) * 0.5;
        let c = if v.mode == Mode::AddSky {
            theme::palette().accent
        } else {
            Color32::from_rgb(255, 140, 131)
        };
        painter.circle_stroke(pos, radius.max(2.), Stroke::new(2., Color32::BLACK));
        painter.circle_stroke(pos, radius.max(2.), Stroke::new(1., c));
    }
    put(ui.ctx(), v);
    true
}
#[cfg(test)]
pub(crate) fn active_strokes(ctx: &egui::Context) -> usize {
    get(ctx).map_or(0, |v| v.config.strokes.len())
}

#[cfg(test)]
pub(crate) fn capture_mode(ctx: &egui::Context, diameter: f32, overlay: bool) {
    if let Some(mut v) = get(ctx) {
        v.diameter = diameter;
        v.hardness = 1.;
        v.overlay = overlay;
        refresh(&mut v);
        put(ctx, v);
    }
}
