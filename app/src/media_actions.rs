//! Layer menu shared by the phone header, desktop and MCP.
use crate::{
    audio,
    state::{EditorState, FillMediaFit, GroupMode, Layer, LayerKind},
    theme, widgets,
};
use eframe::egui::{self, Color32, Vec2};
use serde::{Deserialize, Serialize};

/// Playback after the final GIF frame. This is native, per-layer metadata;
/// the original imported GIF bytes and other layers stay untouched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GifPlayback {
    #[default]
    Loop,
    Once,
}
impl GifPlayback {
    fn is_loop(&self) -> bool { *self == Self::Loop }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Display {
    pub fit: FillMediaFit,
    pub flip_x: bool,
    pub flip_y: bool,
    pub label: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_scroll: Option<crate::world_scroll::Settings>,
    #[serde(skip_serializing_if = "GifPlayback::is_loop")]
    pub gif_playback: GifPlayback,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            fit: FillMediaFit::Contain,
            flip_x: false,
            flip_y: false,
            label: None,
            world_scroll: None,
            gif_playback: GifPlayback::Loop,
        }
    }
}
impl Display {
    pub fn unchanged(&self) -> bool {
        *self == Self::default()
    }
}

pub(crate) fn is_gif_layer(layer: &Layer) -> bool {
    layer.kind == LayerKind::Media
        && layer.source.as_ref().is_some_and(|src| src.starts_with("data:image/gif;base64,"))
}

/// Use one undoable editor transaction; validation doesn't mutate anything.
pub(crate) fn set_gif_playback(
    s: &mut EditorState,
    id: &str,
    mode: GifPlayback,
    validate_only: bool,
) -> Result<bool, String> {
    let layer = crate::state::find_layer(&s.layers, id).ok_or("Unknown layer ID")?;
    if !is_gif_layer(layer) {
        return Err("Choose an animated GIF media layer".into());
    }
    let changed = layer.media_display.gif_playback != mode;
    if changed && !validate_only {
        s.record_history();
        crate::state::find_layer_mut(&mut s.layers, id).unwrap().media_display.gif_playback = mode;
        s.dirty = true;
    }
    Ok(changed)
}

/// Compact native controls shown on selected GIF layers. No popup or modal.
pub(crate) fn gif_playback_controls(ui: &mut egui::Ui, s: &mut EditorState) {
    let Some(layer) = s.selected().filter(|l| is_gif_layer(l)) else { return; };
    let id = layer.id.clone();
    let current = layer.media_display.gif_playback;
    let mut mode = current;
    let p = theme::palette();
    ui.label(egui::RichText::new("ANIMATION PLAYBACK").font(theme::font_mono_semibold(10.)).color(p.text_muted));
    ui.horizontal(|ui| {
        let width = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.).max(48.);
        if ui.add_sized([width, 34.], egui::Button::new("Loop").selected(current == GifPlayback::Loop)).clicked() {
            mode = GifPlayback::Loop;
        }
        if ui.add_sized([width, 34.], egui::Button::new("Play once").selected(current == GifPlayback::Once)).clicked() {
            mode = GifPlayback::Once;
        }
    });
    ui.label(egui::RichText::new(match mode {
        GifPlayback::Loop => "Repeat frames for the layer duration.",
        GifPlayback::Once => "Keep the final pose until this layer ends.",
    }).small().color(p.text_muted));
    if mode != current {
        match set_gif_playback(s, &id, mode, false) {
            Ok(_) => { ui.ctx().request_repaint(); }
            Err(e) => s.status = Some(e),
        }
    }
}

fn outline(s: &mut EditorState) -> Result<(), String> {
    let v = s.selected().ok_or("Select a media layer")?;
    let mut shape = Layer::new(
        format!("{} · Outline", v.name),
        LayerKind::Shape,
        "Rectangle",
        Color32::WHITE,
        v.start_sec,
        v.end_sec,
    );
    shape.end_sec = v.end_sec;
    shape.position = v.position;
    shape.rotation = v.rotation;
    shape.scale = v.scale;
    shape.skew_x = v.skew_x;
    shape.skew_y = v.skew_y;
    shape.transform_keyframes = v.transform_keyframes.clone();
    shape.transform_easing = v.transform_easing;
    let mut width = 1.;
    let mut height = 1.;
    if v.media_display.fit == FillMediaFit::Contain {
        if let Some((_, [w, h])) = s.image_previews.get(&v.id) {
            let ratio = (*w as f32 / (*h).max(1) as f32)
                / (s.project.width as f32 * v.scale[0].abs().max(0.001)
                    / (s.project.height as f32 * v.scale[1].abs().max(0.001)));
            width = ratio.min(1.);
            height = ratio.recip().min(1.);
        }
    }
    let x = (1. - width) / 2.;
    let y = (1. - height) / 2.;
    shape.vector = Some(crate::vector::Path {
        contours: vec![crate::vector::Contour {
            points: vec![[x, y], [1. - x, y], [1. - x, 1. - y], [x, 1. - y]],
            smooth: false,
        }],
        keys: vec![],
    });
    if !s.create_group_from_selection(GroupMode::Mask) {
        return Err("Select the source layer".into());
    }
    let group = s.selected_mut().unwrap();
    group.name = shape.name.clone();
    group.children.insert(0, shape);
    s.status = Some("Editable outline created. Open the group to edit its points.".into());
    Ok(())
}

pub(crate) fn apply(s: &mut EditorState, key: &str) -> Result<(), String> {
    let layer = s
        .selected()
        .filter(|l| l.kind == LayerKind::Media)
        .ok_or("Select one media layer")?;
    match key {
        "save_element" => {
            s.save_element = true;
            return Ok(());
        }
        "extract" => return audio::extract(s).map(|_| ()),
        _ if audio::is_audio(layer) => return Err("Select an image or video".into()),
        "outline" => return outline(s),
        "clip" => {
            let index = s
                .active_layers()
                .iter()
                .position(|l| l.id == layer.id)
                .ok_or("Open the selected group")?;
            let below = s
                .active_layers()
                .get(index + 1)
                .filter(|l| {
                    !audio::is_audio(l) && !matches!(l.kind, LayerKind::Camera | LayerKind::Null)
                })
                .ok_or("Place this layer immediately above an image, shape or text layer")?
                .id
                .clone();
            s.select_siblings(vec![layer.id.clone(), below])?;
            if !s.create_group_from_selection(GroupMode::Mask) {
                return Err("Could not make mask".into());
            }
            let group = s.selected_mut().unwrap();
            group.children.swap(0, 1);
            group.name = "Clipping Mask".into();
            return Ok(());
        }
        "flip_x" | "flip_y" | "fit" | "fill" | "stretch" => {}
        _ => return Err("Unknown media action".into()),
    }
    let time = s.playhead_sec;
    let tolerance = 0.5 / s.fps();
    s.record_history();
    let l = s.selected_mut().unwrap();
    match key {
        "flip_x" => l.media_display.flip_x ^= true,
        "flip_y" => l.media_display.flip_y ^= true,
        _ => {
            l.position = [0.5, 0.5];
            l.scale = [1., 1.];
            l.media_display.fit = match key {
                "fit" => FillMediaFit::Contain,
                "fill" => FillMediaFit::Cover,
                _ => FillMediaFit::Stretch,
            };
            l.update_pose_keys(time, tolerance);
        }
    }
    s.dirty = true;
    Ok(())
}

pub(crate) fn menu(ui: &mut egui::Ui, s: &mut EditorState) {
    let button = widgets::icon_button(ui, widgets::Icon::More, false, "Media options");
    let Some(l) = s.selected() else { return };
    let audio = audio::is_audio(l);
    let clip = s
        .project
        .tracks
        .iter()
        .find(|t| t.id == l.id)
        .and_then(|t| t.clips.first());
    let media = clip.and_then(|c| s.project.media.iter().find(|m| m.id == c.media_id));
    let video = media.is_some_and(|m| m.kind == exomotion_shared::project::MediaKind::Video);
    let info_id = ui.make_persistent_id(("media-info", &l.id));
    let mut info = ui.data(|d| d.get_temp::<bool>(info_id)).unwrap_or(false);
    let mut action = None;
    let mut label = None;
    let width = 250f32.min(ui.ctx().content_rect().width() - 24.);
    let height = (ui.ctx().content_rect().bottom() - button.rect.bottom() - 22.).max(90.);
    let mut frame = egui::Frame::popup(ui.style());
    if ui.visuals().dark_mode {
        frame.fill = Color32::from_rgb(51, 55, 80);
    }
    egui::Popup::menu(&button)
        .width(width)
        .frame(frame)
        .show(|ui| {
            ui.set_width(width);
            ui.set_max_height(height);
            ui.spacing_mut().item_spacing.y = 1.;
            egui::ScrollArea::vertical()
                .max_height(height.max(90.))
                .show(ui, |ui| {
                    for (key, name) in [
                        ("save_element", "Save to My Elements"),
                        ("flip_x", "Flip Horizontally"),
                        ("flip_y", "Flip Vertically"),
                        ("fit", "Fit Composition Area"),
                        ("fill", "Fill Composition Area"),
                        ("stretch", "Stretch to Composition Area"),
                        ("clip", "Create Clipping Mask"),
                        ("outline", "Convert to Outline"),
                        ("extract", "Extract Audio"),
                        ("info", "Media Info"),
                    ] {
                        if (audio && !matches!(key, "save_element" | "info"))
                            || (key == "extract" && !video)
                        {
                            continue;
                        }
                        if matches!(key, "fit" | "clip") {
                            ui.separator();
                        }
                        let row = egui::Button::new(egui::RichText::new(name).size(14.))
                            .frame(false)
                            .min_size(Vec2::new(width - 8., 38.));
                        if ui.add(row).clicked() {
                            if key == "info" {
                                info = true
                            } else {
                                action = Some(key)
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        let size = ((width - 38.) / 7.).min(25.);
                        for c in [
                            None,
                            Some([235, 61, 26]),
                            Some([207, 55, 80]),
                            Some([233, 140, 72]),
                            Some([253, 230, 118]),
                            Some([96, 211, 195]),
                            Some([72, 170, 225]),
                        ] {
                            let base = c
                                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                                .unwrap_or(theme::palette().text_dim);
                            let b = egui::Button::new(if c.is_none() { "×" } else { "" })
                                .fill(base)
                                .selected(l.media_display.label == c);
                            if ui
                                .add_sized(Vec2::splat(size), b)
                                .on_hover_text("Timeline color")
                                .clicked()
                            {
                                label = Some(c);
                                ui.close();
                            }
                        }
                    });
                });
        });
    if info {
        let modal = egui::Modal::new(info_id).show(ui.ctx(), |ui| {
            ui.set_max_width(width);
            ui.heading("Media Info");
            ui.label(&l.name);
            if let Some(m) = media {
                if let (Some(w), Some(h)) = (m.width, m.height) {
                    ui.label(format!("{w} × {h} px"));
                }
                if let Some(ms) = m.duration_ms {
                    ui.label(format!("Duration   {:.3} s", ms as f64 / 1000.));
                }
                if let Some((mime, payload)) = m.uri.split_once(';') {
                    ui.label(format!(
                        "{}   ·   {:.2} MiB",
                        mime.trim_start_matches("data:"),
                        payload.len() as f64 * 0.75 / 1048576.
                    ));
                }
            }
            ui.label(format!(
                "Timeline   {:.2} – {:.2} s",
                l.start_sec, l.end_sec
            ));
            if ui.button("Done").clicked() {
                ui.close()
            }
        });
        info = !modal.should_close();
    }
    ui.data_mut(|d| d.insert_temp(info_id, info));
    if let Some(c) = label {
        s.record_history();
        s.selected_mut().unwrap().media_display.label = c;
        s.dirty = true;
    }
    if let Some(key) = action {
        if let Err(e) = apply(s, key) {
            s.status = Some(e);
        }
    }
}

#[cfg(test)]
mod gif_tests {
    use super::*;
    use exomotion_shared::project::{Project, FrameRate};

    fn fixture() -> (EditorState, String) {
        let mut bytes = Vec::new();
        {
            let mut writer = gif::Encoder::new(&mut bytes, 4, 4, &[255, 0, 0, 0, 255, 0]).unwrap();
            for color in [0, 1] {
                writer.write_frame(&gif::Frame {
                    width:4, height:4, delay:10, buffer:vec![color;16].into(), ..Default::default()
                }).unwrap();
            }
        }
        let mut p = Project::new("gif-playback", "GIF playback", 64, 64, FrameRate { numerator:30, denominator:1 });
        p.duration_frames = 150;
        let mut s = EditorState::new(p, None);
        let id = crate::media::Asset::read("Attack.gif", bytes).unwrap()
            .insert(&egui::Context::default(), &mut s).unwrap();
        (s,id)
    }

    #[test]
    fn gif_play_once_archive_preserves_source_and_rendered_final_pose() {
        let (mut s,id)=fixture();
        let original_source=s.layers[0].source.clone();
        assert_eq!(s.layers[0].media_display.gif_playback,GifPlayback::Loop);
        assert_eq!(serde_json::from_value::<Display>(serde_json::json!({})).unwrap().gif_playback,GifPlayback::Loop);
        let preview = |p:&Project, frame:u64| {
            let mut p=p.clone();
            p.metadata.insert(crate::state::PLAYHEAD_METADATA_KEY.into(),frame.into());
            crate::export::preview_png(p,(64,64)).unwrap()
        };
        s.sync_project().unwrap();
        let first=preview(&s.project,0);
        let final_pose=preview(&s.project,3);
        assert_ne!(first,final_pose);
        assert_eq!(preview(&s.project,6),first);
        assert!(set_gif_playback(&mut s,&id,GifPlayback::Once,false).unwrap());
        assert_eq!(s.layers[0].source,original_source);
        s.sync_project().unwrap();
        let restored=crate::archive::read(&crate::archive::zip(&s.project).unwrap()).unwrap();
        assert_eq!(preview(&restored,60),final_pose);
        assert_eq!(preview(&restored,6),final_pose);
        assert_eq!(preview(&restored,0),first);
        let sheet=crate::export::contact_sheet(restored.clone(),&[60,0,3,6],64).unwrap();
        let pixels=image::load_from_memory(&sheet.0).unwrap().into_rgba8();
        // Same renderer seeks late → early → final, then beyond cycle.
        for y in 0..64 {
            for x in 0..64 {
                assert_eq!(pixels[(x,y)],pixels[(128+x,y)]);
                assert_eq!(pixels[(x,y)],pixels[(x,64+y)]);
            }
        }
        let reopened=EditorState::new(restored,None);
        assert_eq!(reopened.layers[0].media_display.gif_playback,GifPlayback::Once);
        assert_eq!(reopened.layers[0].source,original_source);
    }

    #[test]
    fn gif_loop_control_clicks_in_native_phone_layout_and_undoes() {
        for workspace in [theme::WorkspaceTheme::Classic, theme::WorkspaceTheme::Exocore] {
        let (mut state,id)=fixture();
        state.tab=crate::state::InspectorTab::LayerActions;
        state.inspector_open=true;
        let ctx=egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        theme::apply_workspace(&ctx, theme::ThemeMode::Dark, None, workspace);
        let screen=egui::Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(360.,780.));
        let mut clock=0.;
        let mut draw=|s:&mut EditorState,events:Vec<egui::Event>| {
            clock+=0.12;
            let out=ctx.run_ui(egui::RawInput{screen_rect:Some(screen),time:Some(clock),events,..Default::default()},|ui| {
                // Exercise the actual native inspector routing, including
                // the Classic compact mobile layer-action implementation.
                crate::inspector::draw(ui,s);
            });
            let labels=out.shapes.iter().filter_map(|shape|match &shape.shape {
                egui::Shape::Text(t)=>{
                    let bounds=egui::Rect::from_min_size(t.pos,t.galley.size());
                    bounds.intersects(shape.clip_rect).then(||(t.galley.text().to_owned(),bounds.intersect(shape.clip_rect).center()))
                }
                _=>None
            }).collect::<Vec<_>>();
            out.drop_without_applying_deltas();
            labels
        };
        let mut tap=|s:&mut EditorState,name:&str| {
            let labels=draw(s,vec![]);
            let at=labels.iter().find(|(text,_)|text==name).unwrap_or_else(||panic!("Missing {name}: {labels:?}")).1;
            for pressed in [true,false] {
                draw(s,vec![egui::Event::PointerMoved(at),egui::Event::PointerButton{
                    pos:at,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()
                }]);
            }
            draw(s,vec![]);
        };
        tap(&mut state,"Play once");
        assert_eq!(state.layers[0].media_display.gif_playback,GifPlayback::Once);
        state.undo();
        assert_eq!(state.layers[0].media_display.gif_playback,GifPlayback::Loop);
        state.redo();
        assert_eq!(state.layers[0].media_display.gif_playback,GifPlayback::Once);
        state.select_layer(Some(id));
        tap(&mut state,"Loop");
        assert_eq!(state.layers[0].media_display.gif_playback,GifPlayback::Loop);
        }
    }
}
