//! Compact dope sheet. Imported motion is sampled data, not editable keys.
use super::*;
use crate::{
    theme,
    widgets::{self, Icon},
};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Filter {
    #[default]
    All,
    Motion,
    Selected,
}

#[derive(Default)]
pub(super) struct Lanes {
    filter: Filter,
    pub expanded: bool,
    pub pinching: bool,
    pub hold_consumed: bool,
    // Keep following a vertical drag even after its key scrolls off screen.
    pub key_scroll_origin: Option<f32>,
    pub scroll_y: f32,
    rows: Vec<usize>,
    imported: std::collections::HashMap<String, shot::Activity>,
}

impl Studio {
    pub(super) fn track_header(&mut self, ui: &mut egui::Ui, r: Rect, left: f32) {
        let p = theme::palette();
        let filter = self.lanes.filter;
        let title = match filter {
            Filter::All => "All",
            Filter::Motion => "Motion",
            Filter::Selected => "Solo",
        };
        let box_rect = Rect::from_min_size(r.min, Vec2::new(left - 59., r.height()));
        let menu = ui.interact(
            box_rect,
            ui.make_persistent_id("scene-track-list"),
            Sense::click(),
        );
        let c = box_rect.center();
        ui.painter().rect_filled(
            box_rect.shrink(1.),
            6.,
            if filter == Filter::All {
                p.panel
            } else {
                p.accent_soft
            },
        );
        let color = if filter == Filter::All {
            p.text
        } else {
            p.accent
        };
        ui.painter().text(
            c - Vec2::X * 6.,
            Align2::CENTER_CENTER,
            title,
            theme::font_semibold(11.),
            color,
        );
        let arrow = box_rect.right_center() - Vec2::X * 10.;
        ui.painter().add(egui::Shape::line(
            vec![
                arrow - Vec2::new(3., 1.5),
                arrow + Vec2::Y * 1.5,
                arrow + Vec2::new(3., -1.5),
            ],
            Stroke::new(1.4, color),
        ));
        egui::Popup::menu(&menu).show(|ui| {
            ui.set_width(164.);
            for (kind, title) in [
                (Filter::All, "All tracks"),
                (Filter::Motion, "Animated tracks"),
                (Filter::Selected, "Selected track"),
            ] {
                if ui
                    .add_sized([164., 35.], egui::Button::selectable(kind == filter, title))
                    .clicked()
                {
                    self.lanes.filter = kind;
                    self.track_reveal = true;
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .add_sized(
                    [164., 35.],
                    egui::Button::new(if self.lanes.expanded {
                        "Restore timeline"
                    } else {
                        "Expand timeline"
                    }),
                )
                .clicked()
            {
                self.toggle_tracks();
                ui.close();
            }
        });
        let total = self.seq.last - self.seq.first;
        let max_zoom = (total as f32 / 4.).max(1.);
        for (i, (name, factor)) in [("Zoom timeline out", 0.5), ("Zoom timeline in", 2.)]
            .into_iter()
            .enumerate()
        {
            let rect = Rect::from_min_size(
                box_rect.right_top() + Vec2::X * (1. + 29. * i as f32),
                Vec2::new(29., r.height()),
            );
            let resp = ui
                .interact(rect, ui.make_persistent_id(name), Sense::click())
                .on_hover_text(name);
            let target = (self.seq.zoom * factor).clamp(1., max_zoom);
            let ink = if target == self.seq.zoom {
                p.text_dim
            } else {
                p.text
            };
            let center = rect.center();
            if resp.hovered() {
                ui.painter().rect_filled(rect.shrink(1.), 5., p.card_hover);
            }
            ui.painter().hline(
                center.x - 5. ..=center.x + 5.,
                center.y,
                Stroke::new(1.5, ink),
            );
            if i == 1 {
                ui.painter().vline(
                    center.x,
                    center.y - 5. ..=center.y + 5.,
                    Stroke::new(1.5, ink),
                );
            }
            if resp.clicked() && target != self.seq.zoom {
                self.seq.zoom = target;
                self.seq.view_start =
                    (self.seq.frame - (total as f32 / target / 2.) as i64).max(self.seq.first);
            }
        }
    }

    pub(crate) fn toggle_tracks(&mut self) {
        self.lanes.expanded ^= true;
        self.track_reveal = true;
    }

    pub(super) fn visible_rows(&mut self) -> &[usize] {
        let active = if self.seq.camera { 0 } else { self.active + 1 };
        let rows = &mut self.lanes.rows;
        rows.clear();
        for row in 0..=self.model.parts.len() {
            if if row == 0 {
                self.kit.level.is_some()
            } else {
                self.model.parts[row - 1].owner != self.kit.level
            } {
                continue;
            }
            let show = match self.lanes.filter {
                Filter::All => true,
                Filter::Selected => row == active,
                Filter::Motion => {
                    let (name, keys) = if row == 0 {
                        (None, &self.seq.camera_keys)
                    } else {
                        let part = &self.model.parts[row - 1];
                        (Some(part.name.as_str()), &part.keys)
                    };
                    !keys.is_empty() || self.lanes.imported.contains_key(name.unwrap_or_default())
                }
            };
            if show {
                rows.push(row);
            }
        }
        rows
    }
}

pub(super) fn track_label(
    ui: &egui::Ui,
    line: Rect,
    label: Rect,
    name: &str,
    icon: Icon,
    selecting: bool,
    active: bool,
    hidden: bool,
    tint: Color32,
) {
    let p = theme::palette();
    let paint = ui.painter();
    let ink = if active {
        p.accent
    } else if hidden {
        p.text_dim
    } else {
        p.text
    };
    if active {
        paint.rect_filled(line, 5., p.accent_soft);
        paint.rect_filled(
            Rect::from_center_size(label.left_center() + Vec2::X * 2., Vec2::new(3., 19.)),
            2.,
            p.accent,
        );
    }
    let c = label.left_center() + Vec2::X * 16.;
    if selecting {
        paint.circle_stroke(c, 8., Stroke::new(1.4, ink));
        if active {
            paint.circle_filled(c, 8., p.accent);
            paint.line_segment(
                [c + Vec2::new(-4., 0.), c + Vec2::new(-1., 3.)],
                Stroke::new(1.6, p.surface),
            );
            paint.line_segment(
                [c + Vec2::new(-1., 3.), c + Vec2::new(4., -3.)],
                Stroke::new(1.6, p.surface),
            );
        }
    } else {
        widgets::paint_icon(
            paint,
            icon,
            Rect::from_center_size(c, Vec2::splat(15.)),
            if active { ink } else { tint },
        );
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        if active {
            theme::font_semibold(12.)
        } else {
            FontId::proportional(12.)
        },
        ink,
    );
    job.wrap.max_width = (label.width() - 32.).max(10.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = paint.layout_job(job);
    paint.galley(
        label.left_center() + Vec2::new(28., -galley.size().y * 0.5),
        galley,
        ink,
    );
}

impl Lanes {
    pub(super) fn show_all(&mut self) {
        self.filter = Filter::All;
    }
    pub(super) fn prepare(&mut self, model: &Model) {
        if let Some(shot) = &model.shot {
            for name in
                std::iter::once(None).chain(model.parts.iter().map(|p| Some(p.name.as_str())))
            {
                let bands = shot.activity(name);
                if !bands.spans.is_empty() {
                    self.imported
                        .insert(name.unwrap_or_default().to_owned(), bands);
                }
            }
        }
    }
    pub(super) fn activity(&self, name: Option<&str>) -> Option<&shot::Activity> {
        self.imported.get(name.unwrap_or_default())
    }
    pub(super) fn rows(&self) -> &[usize] {
        &self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_keep_the_real_object_indices() {
        let mut st = Studio::new("Test".into(), Model::figure());
        st.select(3);
        st.lanes.filter = Filter::Motion;
        assert!(st.visible_rows().is_empty());
        st.record(true);
        assert_eq!(st.visible_rows(), [4]);
        st.select_camera();
        st.record(true);
        assert_eq!(st.visible_rows(), [0, 4]);
        st.lanes.filter = Filter::Selected;
        assert_eq!(st.visible_rows(), [0]);
        st.select(2);
        assert_eq!(st.visible_rows(), [3]);
        st.lanes.filter = Filter::All;
        assert_eq!(st.visible_rows().len(), 8);
    }
}
