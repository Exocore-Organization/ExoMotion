//! Text layers share the bundled fonts between preview and raster export.
use crate::{
    state::{EditorState, InspectorTab, Layer, LayerKind},
    theme,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
    Mono,
    MonoSemiBold,
    Lora,
}
const FACES: [Face; 8] = [
    Face::Regular,
    Face::Medium,
    Face::SemiBold,
    Face::Bold,
    Face::ExtraBold,
    Face::Mono,
    Face::MonoSemiBold,
    Face::Lora,
];
impl Face {
    fn label(self) -> &'static str {
        match self {
            Self::Regular => "Inter Regular",
            Self::Medium => "Inter Medium",
            Self::SemiBold => "Inter SemiBold",
            Self::Bold => "Inter Bold",
            Self::ExtraBold => "Inter ExtraBold",
            Self::Mono => "JetBrains Mono",
            Self::MonoSemiBold => "Mono SemiBold",
            Self::Lora => "Lora Variable",
        }
    }
    fn font(self, px: f32) -> FontId {
        match self {
            Self::Regular => theme::font_regular(px),
            Self::Medium => theme::font_medium(px),
            Self::SemiBold => theme::font_semibold(px),
            Self::Bold => theme::font_bold(px),
            Self::ExtraBold => theme::font_extrabold(px),
            Self::Mono => theme::font_mono(px),
            Self::MonoSemiBold => theme::font_mono_semibold(px),
            Self::Lora => FontId::new(px, egui::FontFamily::Name("reading".into())),
        }
    }

    #[cfg(test)]
    pub fn svg(self) -> (&'static str, u16) {
        let family = if self == Self::Lora {
            "Lora, serif"
        } else if matches!(self, Self::Mono | Self::MonoSemiBold) {
            "JetBrains Mono, monospace"
        } else {
            "Inter, sans-serif"
        };
        (
            family,
            match self {
                Self::Regular | Self::Mono | Self::Lora => 400,
                Self::Medium => 500,
                Self::SemiBold | Self::MonoSemiBold => 600,
                Self::Bold => 700,
                Self::ExtraBold => 800,
            },
        )
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Left,
    #[default]
    Center,
    Right,
}
impl Alignment {
    fn next(self) -> Self {
        match self {
            Self::Left => Self::Center,
            Self::Center => Self::Right,
            Self::Right => Self::Left,
        }
    }
    pub fn anchor(self) -> (&'static str, f32) {
        match self {
            Self::Left => ("start", -0.5),
            Self::Center => ("middle", 0.),
            Self::Right => ("end", 0.5),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub face: Face,
    pub italic: bool,
    pub alignment: Alignment,
}
/// Optional style for a single editable caption phrase. Cue times are relative
/// to the layer start, in seconds. Ordinary text is unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CaptionStyle {
    pub outline_width: f32,
    pub outline_color: [u8; 4],
    pub active_color: [u8; 4],
    pub words: Vec<WordCue>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordCue {
    pub word_index: usize,
    pub start_sec: f32,
    pub end_sec: f32,
}
impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            outline_width: 3.,
            outline_color: [0, 0, 0, 255],
            active_color: [255, 225, 0, 255],
            words: Vec::new(),
        }
    }
}
impl CaptionStyle {
    pub const MAX_WORDS: usize = 128;
    pub fn validate(&self, text: &str) -> Result<(), String> {
        if !self.outline_width.is_finite() || !(0. ..=20.).contains(&self.outline_width) {
            return Err("caption outline_width must be in 0..=20 project pixels".into());
        }
        if self.words.len() > Self::MAX_WORDS {
            return Err("caption supports at most 128 timed words per phrase".into());
        }
        let count = text.split_whitespace().count();
        let mut end = 0.;
        for cue in &self.words {
            if cue.word_index >= count
                || !cue.start_sec.is_finite()
                || !cue.end_sec.is_finite()
                || cue.start_sec < end
                || cue.end_sec <= cue.start_sec
                || cue.end_sec > 86400.
            {
                return Err("caption words require valid word_index and ordered, nonoverlapping start_sec/end_sec cues in 0..=86400".into());
            }
            end = cue.end_sec;
        }
        Ok(())
    }
    fn active_at(&self, time: f32) -> Option<usize> {
        self.words
            .iter()
            .take(Self::MAX_WORDS)
            .find(|cue| cue.start_sec <= time && time < cue.end_sec)
            .map(|cue| cue.word_index)
    }
    pub(crate) fn outline_effect(&self, opacity: f32) -> Option<exomotion_shared::project::Effect> {
        if !self.outline_width.is_finite() || self.outline_width <= 0. || self.outline_color[3] == 0
        {
            return None;
        }
        let [r, g, b, a] = self.outline_color;
        let a = (a as f32 * opacity.clamp(0., 1.)).round() as u8;
        if a == 0 {
            return None;
        }
        Some(exomotion_shared::project::Effect {
            id: "native-caption-outline".into(),
            effect_type: "outline".into(),
            enabled: true,
            strength: 1.,
            parameters: [
                (
                    "radius".into(),
                    serde_json::json!(self.outline_width.min(20.)),
                ),
                (
                    "color".into(),
                    serde_json::json!(format!("#{a:02X}{r:02X}{g:02X}{b:02X}")),
                ),
                ("style".into(), serde_json::json!(0)),
            ]
            .into_iter()
            .collect(),
            keyframes: Default::default(),
        })
    }
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Panel {
    #[default]
    Entry,
    Fonts,
    Size,
    Color,
    Caption,
}

#[derive(Default)]
pub struct Tools {
    id: String,
    panel: Panel,
    focus: bool,
    query: String,
}
pub fn editing(s: &EditorState) -> bool {
    s.inspector_open
        && s.tab == InspectorTab::EditShape
        && !s.is_multi()
        && s.selected().is_some_and(|l| l.kind == LayerKind::Text)
}
pub(crate) fn supports_font_weight(s: &EditorState, l: &Layer) -> bool {
    l.kind == LayerKind::Text
        && l.custom_font.as_deref().map_or_else(
            || l.text_style.face == Face::Lora,
            |name| crate::fonts::custom_weight(s, name),
        )
}

pub(super) fn layout(
    p: &egui::Painter,
    l: &Layer,
    size: Vec2,
    color: Color32,
    frame: f32,
    fps: f32,
) -> std::sync::Arc<egui::Galley> {
    let px = (size.y * 0.36).clamp(3., 512.);
    let font = l
        .custom_font
        .as_deref()
        .and_then(|n| crate::fonts::font(p.ctx(), n, px))
        .unwrap_or_else(|| l.text_style.face.font(px));
    let mut extra_letter_spacing = 0.;
    let mut word_gap = 0.;
    let mut line_height = None;
    for e in l
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && crate::motion_effects::key(e) == "textspacing")
    {
        let mix = e.strength.min(1.);
        extra_letter_spacing +=
            px * mix * crate::motion_effects::value(e, "letterspacing", frame, 0.);
        word_gap += px * mix * crate::motion_effects::value(e, "wordspacing", frame, 0.);
        let height = crate::motion_effects::value(e, "linespacing", frame, 1.);
        if height != 1. {
            let normal = p.ctx().fonts_mut(|fonts| fonts.row_height(&font));
            line_height = Some((normal * (1. + mix * (height - 1.))).max(0.1));
        }
    }
    // Let the shaper and rasterizer see the same axis before measuring advances.
    // Static fonts have no weight axis, and keep their original glyphs.
    let mut coords = egui::epaint::text::VariationCoords::default();
    if crate::motion_effects::active(l, "fontweight").is_some() {
        let axis = p.ctx().fonts(|fonts| {
            let definitions = fonts.definitions();
            let name = definitions.families.get(&font.family)?.first()?;
            crate::fonts::weight_axis(definitions.font_data.get(name)?)
        });
        if let Some(axis) = axis {
            let mut weight = axis.default;
            for effect in l.effects.iter().filter(|e| {
                e.enabled && e.strength > 0. && crate::motion_effects::key(e) == "fontweight"
            }) {
                let target = crate::motion_effects::value(effect, "weight", frame, 400.);
                weight += (axis.range.clamp(target) - weight) * effect.strength.min(1.);
            }
            coords.push("wght", weight);
        }
    }
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat {
        font_id: font,
        coords,
        extra_letter_spacing,
        line_height,
        italics: l.text_style.italic,
        color,
        ..Default::default()
    };
    if let Some((style, active)) = l
        .caption_style
        .as_ref()
        .and_then(|s| s.active_at(frame / fps.max(0.001)).map(|a| (s, a)))
    {
        // Retain whitespace and logical indices. Only the active word changes color.
        let mut word = 0;
        let mut offset = 0;
        while offset < l.text.len() {
            let rest = &l.text[offset..];
            let ws = rest.chars().next().unwrap().is_whitespace();
            let length = rest
                .char_indices()
                .find(|(_, c)| c.is_whitespace() != ws)
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            let part = &rest[..length];
            let mut f = format.clone();
            if ws {
                if word_gap != 0. {
                    for ch in part.chars() {
                        f.extra_letter_spacing =
                            format.extra_letter_spacing + if ch == ' ' { word_gap } else { 0. };
                        job.append(ch.encode_utf8(&mut [0; 4]), 0., f.clone());
                    }
                } else {
                    job.append(part, 0., f);
                }
            } else {
                if word == active {
                    let [r, g, b, a] = style.active_color;
                    f.color = Color32::from_rgba_unmultiplied(
                        r,
                        g,
                        b,
                        (a as f32 * color.a() as f32 / 255.).round() as u8,
                    );
                }
                job.append(part, 0., f);
                word += 1;
            }
            offset += length;
        }
    } else if word_gap == 0. {
        job.append(&l.text, 0., format);
    } else {
        // Retain a single logical text string and glyph indices for selectors.
        for part in l.text.split_inclusive(' ') {
            let word = part.strip_suffix(' ').unwrap_or(part);
            if !word.is_empty() {
                job.append(word, 0., format.clone());
            }
            if word.len() != part.len() {
                let mut space = format.clone();
                space.extra_letter_spacing += word_gap;
                job.append(" ", 0., space);
            }
        }
    }
    job.wrap.max_width = size.x.max(1.);
    job.halign = match l.text_style.alignment {
        Alignment::Left => egui::Align::LEFT,
        Alignment::Center => egui::Align::Center,
        Alignment::Right => egui::Align::RIGHT,
    };
    p.layout_job(job)
}

pub fn paint(
    p: &egui::Painter,
    l: &Layer,
    center: Pos2,
    size: Vec2,
    color: Color32,
    frame: f32,
    metrics: (f32, f32),
    guide: Option<&crate::viewport::paths::Guide>,
    canvas: Vec2,
) {
    let mut galley = layout(p, l, size, color, frame, metrics.0);
    let x = l.text_style.alignment.anchor().1 * size.x;
    let center_local = Pos2::new(-x, galley.size().y * 0.5);
    crate::glyph_effects::apply(&mut galley, l, frame, metrics, center_local, guide, canvas);
    let angle = l.rotation.to_radians();
    let anchor = center + egui::emath::Rot2::from_angle(angle) * Vec2::new(x, 0.);
    let origin = anchor - egui::emath::Rot2::from_angle(angle) * Vec2::Y * (galley.size().y * 0.5);
    p.add(egui::Shape::Text(
        egui::epaint::TextShape::new(origin, galley, color).with_angle(angle),
    ));
}

fn show_fonts(ui: &mut egui::Ui, s: &mut EditorState, area: Rect) {
    let p = theme::palette();
    let before = s.edit_snapshot(ui);
    let style = s.selected().unwrap().text_style;
    let mut face = None;
    let selected = s.selected().unwrap().custom_font.clone();
    let mut select_custom = None;

    ui.scope_builder(egui::UiBuilder::new().max_rect(area.shrink(6.)), |ui| {
        if ui
            .add_enabled(
                !s.font_picker.busy(),
                egui::Button::new("+ Import font   ·   TTF / OTF")
                    .min_size(Vec2::new(ui.available_width(), 28.)),
            )
            .clicked()
        {
            s.font_picker
                .open(ui.ctx(), s.selected_layer.clone().unwrap());
        }
        let width = ui.available_width() - 8.;
        ui.add(
            egui::TextEdit::singleline(&mut s.text_ui.query)
                .hint_text("Search fonts")
                .desired_width(width),
        );

        ui.add_space(5.);
        let q = s.text_ui.query.trim().to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let columns = if ui.available_width() > 620. { 4 } else { 2 };
            let width = (ui.available_width() - 4. * (columns - 1) as f32) / columns as f32;
            let mut found = false;
            for name in crate::fonts::names(&s.project)
                .into_iter()
                .filter(|name| name.to_lowercase().contains(&q))
            {
                found = true;
                let font = crate::fonts::font(ui.ctx(), &name, 17.)
                    .unwrap_or_else(|| theme::font_regular(17.));
                if ui
                    .add_sized(
                        [ui.available_width(), 38.],
                        egui::Button::new(egui::RichText::new(&name).font(font))
                            .selected(selected.as_ref() == Some(&name)),
                    )
                    .clicked()
                {
                    select_custom = Some(name);
                }
            }
            let faces: Vec<_> = FACES
                .into_iter()
                .flat_map(|f| {
                    [false, true].map(|it| {
                        (
                            f,
                            it,
                            format!("{}{}", f.label(), if it { " Italic" } else { "" }),
                        )
                    })
                })
                .filter(|(_, _, name)| name.to_lowercase().contains(&q))
                .collect();
            if !found && faces.is_empty() {
                ui.label("No matching fonts");
            }
            for group in faces.chunks(columns) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    for &(f, italic, ref label) in group {
                        let active =
                            selected.is_none() && style.face == f && style.italic == italic;
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(width, 91.), Sense::click());
                        ui.painter().rect_filled(
                            r,
                            3.,
                            if active { p.surface_hover } else { p.card },
                        );
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            "Abcdefg",
                            0.,
                            egui::TextFormat {
                                font_id: f.font((width * 0.17).min(28.)),
                                italics: italic,
                                color: p.text,
                                ..Default::default()
                            },
                        );
                        let galley = ui.painter().layout_job(job);
                        ui.painter().galley(
                            r.center() - galley.size() * 0.5 - Vec2::Y * 9.,
                            galley,
                            p.text,
                        );
                        ui.painter().text(
                            r.center_bottom() - Vec2::Y * 12.,
                            Align2::CENTER_CENTER,
                            label,
                            theme::font_medium(if width < 140. { 9. } else { 11. }),
                            if active { p.mint } else { p.text },
                        );
                        if resp.clicked() {
                            face = Some((f, italic));
                        }
                    }
                });
            }
        });
    });
    if let Some(name) = select_custom {
        s.selected_mut().unwrap().custom_font = Some(name);
        s.text_ui.panel = Panel::Entry;
        s.record_edit(ui, before);
        return;
    }
    if let Some((f, italic)) = face {
        let l = s.selected_mut().unwrap();
        l.custom_font = None;
        l.text_style.italic = italic;
        l.text_style.face = f;
        s.text_ui.panel = Panel::Entry;
        s.text_ui.focus = true;
        s.record_edit(ui, before);
    }
}

fn points(l: &Layer, h: f32) -> f32 {
    l.scale[1].abs() * h * 0.36 * 0.75
}
fn set_size(s: &mut EditorState, pt: f32) {
    let h = s.project.height.max(1) as f32;
    let t = s.playhead_sec;
    let epsilon = 0.5 / s.fps();
    let l = s.selected_mut().unwrap();
    l.scale[1] = pt / (h * 0.36 * 0.75);
    l.update_pose_keys(t, epsilon);
}

pub fn header(ui: &mut egui::Ui, s: &mut EditorState) {
    let p = theme::palette();
    let l = s.selected().unwrap();
    let style = l.text_style;
    let font_label = l
        .custom_font
        .as_deref()
        .unwrap_or(style.face.label())
        .to_owned();
    let id = l.id.clone();
    let color = l.color32();
    let pt = points(l, s.project.height as f32);
    if s.text_ui.id != id {
        s.text_ui = Tools {
            id,
            focus: true,
            ..Default::default()
        };
    }
    let panel = s.text_ui.panel;
    let a = ui.available_rect_before_wrap().shrink2(Vec2::new(0., 4.));
    if panel == Panel::Fonts {
        ui.painter().text(
            a.center(),
            Align2::CENTER_CENTER,
            "All Fonts",
            theme::font_medium(14.),
            p.text,
        );
        let r = Rect::from_min_size(a.min, Vec2::splat(34.));
        if crate::widgets::transport_button(
            ui,
            r,
            crate::widgets::Icon::ArrowLeft,
            19.,
            false,
            "Back to text",
        )
        .clicked()
        {
            s.text_ui.panel = Panel::Entry;
            s.text_ui.focus = true;
        }
        return;
    }
    let box_at =
        |x: f32, w: f32| Rect::from_min_size(a.min + Vec2::X * x, Vec2::new(w, a.height()));
    let unit = if a.width() < 300. { 31. } else { 38. };
    let font_width = (a.width() - unit * 5.5).max(24.);
    let align = box_at(0., unit);
    let face = box_at(unit, font_width);
    let size = box_at(unit + font_width, unit * 1.5);
    let caption = box_at(a.width() - unit * 3., unit);
    let swatch = box_at(a.width() - unit * 2., unit);
    let done = box_at(a.width() - unit, unit);
    for (r, on) in [
        (align, false),
        (face, false),
        (size, panel == Panel::Size),
        (swatch, panel == Panel::Color),
        (caption, panel == Panel::Caption),
    ] {
        ui.painter().rect_filled(
            r.shrink(1.),
            3.,
            if on { p.surface_hover } else { p.surface },
        );
    }
    for i in 0..5 {
        let w = if i % 2 == 0 { 15. } else { 10. };
        let x = align.center().x + (15. - w) * style.alignment.anchor().1;
        ui.painter().hline(
            x - w / 2.0..=x + w / 2.0,
            align.center().y - 7. + i as f32 * 3.5,
            Stroke::new(1.4, p.text),
        );
    }
    let click = |r: Rect, tip: &str| {
        ui.interact(r, ui.make_persistent_id(tip), Sense::click())
            .on_hover_text(tip)
            .clicked()
    };
    if click(align, "Text alignment") {
        s.record_history();
        s.selected_mut().unwrap().text_style.alignment = style.alignment.next();
        s.dirty = true;
    }
    for (r, name, target) in [
        (
            face,
            format!(
                "{}{}",
                font_label,
                if style.italic { " Italic" } else { "" }
            ),
            Panel::Fonts,
        ),
        (size, format!("{pt:.0}pt"), Panel::Size),
    ] {
        ui.painter_at(r).text(
            r.center() - Vec2::X * 4.,
            Align2::CENTER_CENTER,
            &name,
            theme::font_medium(
                ((r.width() - 14.) * 1.85 / name.len() as f32)
                    .clamp(8., if unit < 35. { 10. } else { 12. }),
            ),
            if panel == target { p.mint } else { p.text },
        );
        let c = r.right_center() - Vec2::X * 8.;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                c + Vec2::new(-4., -2.),
                c + Vec2::new(4., -2.),
                c + Vec2::Y * 2.,
            ],
            p.text,
            Stroke::NONE,
        ));
        if click(r, name.as_str()) {
            s.text_ui.panel = if panel == target {
                Panel::Entry
            } else {
                target
            };
        }
    }
    ui.painter().rect(
        Rect::from_center_size(swatch.center(), Vec2::splat(20.)),
        2.,
        color,
        Stroke::new(1., p.text),
        egui::StrokeKind::Inside,
    );
    if click(swatch, "Text color") {
        s.text_ui.panel = if panel == Panel::Color {
            Panel::Entry
        } else {
            Panel::Color
        };
    }
    ui.painter().text(
        caption.center(),
        Align2::CENTER_CENTER,
        "CC",
        theme::font_medium(13.),
        if panel == Panel::Caption {
            p.mint
        } else {
            p.text
        },
    );
    if click(caption, "Caption styling and word timing") {
        s.text_ui.panel = if panel == Panel::Caption {
            Panel::Entry
        } else {
            Panel::Caption
        };
    }
    let c = done.center();
    ui.painter().add(egui::Shape::line(
        vec![
            c + Vec2::new(-8., 0.),
            c + Vec2::new(-3., 5.),
            c + Vec2::new(8., -6.),
        ],
        Stroke::new(1.8, p.text),
    ));
    if click(done, "Done") {
        ui.memory_mut(|m| m.stop_text_input());
        s.text_ui = Default::default();
        s.tab = InspectorTab::LayerActions;
    }
}

fn text_name(text: &str) -> String {
    let first: String = text
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(40)
        .collect();
    if first.trim().is_empty() {
        "Text 1".into()
    } else {
        first
    }
}

fn has_text_name(layer: &Layer) -> bool {
    layer.name == text_name(&layer.text)
        || (layer.text.is_empty()
            && layer
                .name
                .strip_prefix("Text ")
                .is_some_and(|n| n.parse::<u32>().is_ok()))
}

fn caption_controls(ui: &mut egui::Ui, l: &mut Layer) -> bool {
    let mut enabled = l.caption_style.is_some();
    let mut changed = ui.checkbox(&mut enabled, "Caption styling").changed();
    if enabled && l.caption_style.is_none() {
        l.caption_style = Some(Default::default());
        l.color = [255; 4];
        l.text_style.face = Face::Bold;
        l.text_style.alignment = Alignment::Center;
    } else if !enabled {
        l.caption_style = None;
        return changed;
    }
    let Some(style) = &mut l.caption_style else {
        return changed;
    };
    ui.small("Outlined text • no background • layer-relative timing");
    changed |= ui
        .add(
            egui::Slider::new(&mut style.outline_width, 0. ..=20.)
                .suffix(" px")
                .text("Outline"),
        )
        .changed();
    ui.horizontal(|ui| {
        ui.label("Outline");
        changed |= ui
            .color_edit_button_srgba_unmultiplied(&mut style.outline_color)
            .changed();
        ui.label("Active word");
        changed |= ui
            .color_edit_button_srgba_unmultiplied(&mut style.active_color)
            .changed();
    });
    let words: Vec<_> = l
        .text
        .split_whitespace()
        .take(CaptionStyle::MAX_WORDS + 1)
        .collect();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !words.is_empty()
                    && words.len() <= CaptionStyle::MAX_WORDS
                    && l.end_sec > l.start_sec,
                egui::Button::new("Draft even timing"),
            )
            .clicked()
        {
            let step = (l.end_sec - l.start_sec) / words.len() as f32;
            style.words = (0..words.len())
                .map(|i| WordCue {
                    word_index: i,
                    start_sec: i as f32 * step,
                    end_sec: (i + 1) as f32 * step,
                })
                .collect();
            changed = true;
        }
        if ui.button("Clear timing").clicked() {
            style.words.clear();
            changed = true;
        }
    });
    // A person can author arbitrary cue lists, not only the even-spacing
    // draft. Choose a word from the exact same index set accepted by MCP.
    let last_end = style.words.last().map(|c| c.end_sec).unwrap_or(0.);
    let available_end = (l.end_sec - l.start_sec).min(86400.);
    if ui
        .add_enabled(
            !words.is_empty()
                && style.words.len() < CaptionStyle::MAX_WORDS
                && available_end > last_end,
            egui::Button::new("+ Add cue"),
        )
        .clicked()
    {
        let word_index = (0..words.len())
            .find(|i| !style.words.iter().any(|c| c.word_index == *i))
            .unwrap_or(0);
        style.words.push(WordCue {
            word_index,
            start_sec: last_end,
            end_sec: (last_end + 0.5).min(available_end),
        });
        changed = true;
    }
    let mut remove = None;
    if style.words.is_empty() {
        ui.small(
            "No active highlight until word timing is added. Draft timing is not speech alignment.",
        );
    } else {
        ui.small("Adjust Start / End in seconds");
        for i in 0..style.words.len().min(CaptionStyle::MAX_WORDS) {
            let prev = if i == 0 {
                0.
            } else {
                style.words[i - 1].end_sec
            };
            let next = style
                .words
                .get(i + 1)
                .map(|c| c.start_sec)
                .unwrap_or(86400.);
            let cue = &mut style.words[i];
            let original = cue.clone();
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt(("caption-word", &l.id, i))
                    .width((ui.available_width() - 70.).clamp(70., 200.))
                    .selected_text(words.get(cue.word_index).copied().unwrap_or("Missing word"))
                    .show_ui(ui, |ui| {
                        for (index, word) in words.iter().enumerate() {
                            ui.selectable_value(&mut cue.word_index, index, *word);
                        }
                    });
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
            ui.horizontal_wrapped(|ui| {
                let max_start = (cue.end_sec - 0.001).max(prev);
                ui.add(
                    egui::DragValue::new(&mut cue.start_sec)
                        .range(prev..=max_start)
                        .speed(0.01)
                        .fixed_decimals(3)
                        .prefix("Start "),
                );
                let min_end = (cue.start_sec + 0.001).min(next);
                ui.add(
                    egui::DragValue::new(&mut cue.end_sec)
                        .range(min_end..=next)
                        .speed(0.01)
                        .fixed_decimals(3)
                        .prefix("End "),
                );
            });
            if cue.start_sec >= cue.end_sec {
                *cue = original.clone();
            }
            changed |= *cue != original;
        }
    }
    if let Some(index) = remove {
        style.words.remove(index);
        changed = true;
    }
    changed
}

pub fn phone(ui: &mut egui::Ui, s: &mut EditorState) {
    let a = ui.available_rect_before_wrap();
    if s.text_ui.panel == Panel::Fonts {
        show_fonts(ui, s, a);
        return;
    }
    let p = theme::palette();
    let (view, entry) = a.split_top_bottom_at_y(a.bottom() - (a.height() * 0.14).clamp(56., 72.));
    ui.scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
        ui.set_clip_rect(view);
        crate::viewport::draw(ui, s);
    });
    if !editing(s) {
        return;
    }
    let before = s.edit_snapshot(ui);
    let mut changed = false;
    let panel = s.text_ui.panel;
    ui.painter().rect_filled(entry, 0., p.panel);
    let focus = std::mem::take(&mut s.text_ui.focus);
    let l = s.selected_mut().unwrap();
    let auto_name = has_text_name(l);
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(entry.shrink(6.)), |ui| {
            ui.set_clip_rect(entry);
            egui::ScrollArea::vertical()
                .id_salt(("text-scroll", &l.id))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut l.text)
                            .id_salt(("text-entry", &l.id))
                            .desired_width(ui.available_width() - 8.)
                            .desired_rows(2)
                            .hint_text("Enter your text here.")
                            .font(theme::font_regular(16.)),
                    )
                })
                .inner
        })
        .inner;
    if focus && panel == Panel::Entry {
        response.request_focus();
    }
    if response.changed() {
        if let Some(style) = &mut l.caption_style {
            style.words.clear();
        }
        if auto_name {
            l.name = text_name(&l.text);
        }
        changed = true;
    }
    if response.clicked() {
        s.text_ui.panel = Panel::Entry;
    }
    match panel {
        Panel::Caption => {
            ui.scope_builder(egui::UiBuilder::new().max_rect(view.shrink(6.)), |ui| {
                egui::Frame::new()
                    .fill(p.card)
                    .inner_margin(8.)
                    .show(ui, |ui| {
                        ui.set_width((view.width() - 28.).max(1.));
                        egui::ScrollArea::vertical()
                            .id_salt("caption-controls-phone")
                            .max_height((view.height() * 0.55).max(80.))
                            .show(ui, |ui| {
                                changed |= caption_controls(ui, s.selected_mut().unwrap());
                            });
                    });
            });
        }
        Panel::Color => {
            let size = Vec2::new(
                (a.width() * 0.78).clamp(245., 340.).min(a.width()),
                (a.width() * 0.36).clamp(112., 140.).min(view.height()),
            );
            let rect = Rect::from_min_size(view.right_top() - Vec2::X * size.x, size);
            egui::Area::new(egui::Id::unique("text-color-overlay"))
                .order(egui::Order::Foreground)
                .fixed_pos(rect.min)
                .show(ui.ctx(), |ui| {
                    let r = Rect::from_min_size(ui.cursor().min, size);
                    ui.allocate_rect(r, Sense::hover());
                    ui.painter().rect_filled(r, 4., p.card);
                    let mut color = s.selected().unwrap().color;
                    if crate::inspector::compact::palette_grid(ui, r.shrink(6.), &mut color) {
                        s.sample_color = true;
                        s.text_ui.panel = Panel::Entry;
                    }
                    if s.selected().unwrap().color != color {
                        let t = s.playhead_sec;
                        let color_fps = s.fps();
                        let l = s.selected_mut().unwrap();
                        l.color = color;
                        l.write_color_key(t, color_fps, false);
                        changed = true;
                    }
                });
        }
        Panel::Size => {
            let r = Rect::from_min_size(view.min, Vec2::new(view.width(), 46.));
            ui.painter().rect_filled(r, 0., p.card);
            let track = r.shrink2(Vec2::new(16., 0.));
            let response = ui.interact(
                r,
                ui.make_persistent_id("text-size"),
                Sense::click_and_drag(),
            );
            // Logarithmic scale gives small point sizes more room on narrow phones.
            let min = 4.0_f32;
            let span = (288. / min).ln();
            if let Some(pos) = response
                .interact_pointer_pos()
                .filter(|_| response.clicked() || response.dragged())
            {
                let t = ((pos.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
                set_size(s, (min * (t * span).exp()).round());
                changed = true;
            }
            let pt = points(s.selected().unwrap(), s.project.height as f32);
            let t = ((pt / min).ln() / span).clamp(0., 1.);
            let knob = track.left_center().lerp(track.right_center(), t);
            ui.painter().line_segment(
                [track.left_center(), track.right_center()],
                Stroke::new(2., p.input_bg),
            );
            ui.painter()
                .line_segment([track.left_center(), knob], Stroke::new(2., p.mint));
            ui.painter().circle_filled(knob, 6., p.mint);
        }
        _ => {}
    }
    if changed {
        s.record_edit(ui, before);
    }
}

pub fn wide(ui: &mut egui::Ui, s: &mut EditorState) {
    if ui
        .add_enabled(
            !s.font_picker.busy(),
            egui::Button::new("+ Import font   ·   TTF / OTF"),
        )
        .clicked()
    {
        s.font_picker
            .open(ui.ctx(), s.selected_layer.clone().unwrap());
    }
    let custom = crate::fonts::names(&s.project);
    let before = s.edit_snapshot(ui);
    let h = s.project.height as f32;
    let l = s.selected_mut().unwrap();
    let auto_name = has_text_name(l);
    let mut changed = ui
        .add(
            egui::TextEdit::multiline(&mut l.text)
                .desired_width(ui.available_width())
                .desired_rows(3),
        )
        .changed();
    if changed {
        if let Some(style) = &mut l.caption_style {
            style.words.clear();
        }
        if auto_name {
            l.name = text_name(&l.text);
        }
    }
    let old = l.text_style;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("face")
            .selected_text(
                l.custom_font
                    .as_deref()
                    .unwrap_or(l.text_style.face.label()),
            )
            .show_ui(ui, |ui| {
                for name in custom {
                    if ui
                        .selectable_label(l.custom_font.as_ref() == Some(&name), &name)
                        .clicked()
                    {
                        l.custom_font = Some(name);
                        changed = true;
                    }
                }
                for f in FACES {
                    if ui
                        .selectable_label(
                            l.custom_font.is_none() && l.text_style.face == f,
                            f.label(),
                        )
                        .clicked()
                    {
                        l.custom_font = None;
                        l.text_style.face = f;
                        changed = true;
                    }
                }
            });
        ui.toggle_value(
            &mut l.text_style.italic,
            egui::RichText::new("Italic").italics(),
        );
    });
    ui.horizontal_wrapped(|ui| {
        for (a, label) in [
            (Alignment::Left, "Left"),
            (Alignment::Center, "Center"),
            (Alignment::Right, "Right"),
        ] {
            ui.selectable_value(&mut l.text_style.alignment, a, label);
        }
    });
    changed |= l.text_style != old;
    ui.separator();
    egui::CollapsingHeader::new("Caption styling and word timing")
        .default_open(l.caption_style.is_some())
        .show(ui, |ui| {
            changed |= caption_controls(ui, l);
        });
    let mut pt = points(l, h);
    if ui
        .add(egui::Slider::new(&mut pt, 4.0..=288.).suffix("pt"))
        .changed()
    {
        set_size(s, pt);
        changed = true;
    }
    if changed {
        s.record_edit(ui, before);
    }
}
