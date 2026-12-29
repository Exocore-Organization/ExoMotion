//! Group tracks are identity parents with an empty face range. Mesh and
//! animation data stay on the original parts, in their original order.
use super::*;
use crate::widgets::{self, Icon};

impl Model {
    // Older projects stored only the group transform, without an explicit
    // selection. Preserve the old linked assembly for these files.
    pub(super) fn migrate_members(&mut self) {
        if !self.parts.iter().any(|p| p.group) || self.parts.iter().any(|p| p.owner.is_some()) {
            return;
        }
        for i in 0..self.parts.len() {
            let owner = self
                .ancestors(i)
                .skip(1)
                .find(|&j| self.parts[j].group && j != i);
            self.parts[i].owner = owner;
        }
    }
    pub(super) fn members_path(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(i), |&j| self.parts.get(j)?.owner)
            .take(self.parts.len().min(MAX_PARTS))
            .take_while(|&j| j < self.parts.len())
    }
    // Resolve picking once per part, never traverse the hierarchy per pixel.
    pub(super) fn targets(&self, level: Option<usize>) -> [u16; MAX_PARTS] {
        let mut map = [u16::MAX; MAX_PARTS];
        for (i, target) in map.iter_mut().take(self.parts.len()).enumerate() {
            if let Some(j) = self.members_path(i).find(|&j| self.parts[j].owner == level) {
                *target = j as u16;
            }
        }
        map
    }

    pub(in crate::spatial) fn group_styles(
        &self,
    ) -> ([bool; MAX_PARTS], [Option<[u8; 3]>; MAX_PARTS]) {
        let mut hidden = [false; MAX_PARTS];
        let mut colors = [None; MAX_PARTS];
        if self
            .parts
            .iter()
            .any(|p| p.group && (p.hidden || p.color.is_some()))
        {
            let legacy = self.parts.iter().all(|part| part.owner.is_none());
            for (i, h) in hidden.iter_mut().take(self.parts.len()).enumerate() {
                let mut current = Some(i);
                for _ in 0..self.parts.len().min(MAX_PARTS) {
                    let Some(j) = current.filter(|&j| j < self.parts.len()) else {
                        break;
                    };
                    current = if legacy {
                        self.parts[j].parent
                    } else {
                        self.parts[j].owner
                    };
                    let group = &self.parts[j];
                    if group.group {
                        *h |= group.hidden;
                        colors[i] = group.color.or(colors[i]);
                    }
                }
            }
        }
        (hidden, colors)
    }
    pub(super) fn ancestors(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(index), |&i| self.parts.get(i)?.parent)
            .take(self.parts.len().min(MAX_PARTS))
            .take_while(|&i| i < self.parts.len())
    }
}

impl Studio {
    pub(super) fn change_level(&mut self, level: Option<usize>, active: usize) {
        self.kit.level = level;
        self.kit.selected.clear();
        self.lanes.show_all();
        self.seq.playing = None;
        self.seq.graph = false;
        self.search.clear();
        self.select(active);
        self.dirty = true;
        self.track_reveal = true;
    }
    pub(super) fn enter_group(&mut self) {
        let root = self.active;
        if !self.model.parts[root].group {
            return;
        }
        if let Some(i) = self.model.parts.iter().position(|p| p.owner == Some(root)) {
            self.change_level(Some(root), i);
        } else {
            self.message = "This group is empty".into();
        }
    }
    pub(super) fn leave_group(&mut self) {
        if let Some(root) = self.kit.level {
            self.change_level(self.model.parts[root].owner, root);
        }
    }
    pub(super) fn toggle_part(&mut self, i: usize) {
        self.seq.playing = None;
        self.seq.graph = false;
        self.lanes.show_all();
        self.kit.selection_error = "";
        if let Some(pos) = self.kit.selected.iter().position(|&j| j == i) {
            self.kit.selected.remove(pos);
        } else {
            self.kit.selected.push(i);
        }
    }
    pub(super) fn group_selected(&mut self) -> Result<(), &'static str> {
        let parts = &mut self.model.parts;
        if parts.len() >= MAX_PARTS {
            return Err("Scene is full (256 tracks)");
        }
        let mut roots = Vec::new();
        // Don't detach a visor from its head when both are selected.
        for &i in &self.kit.selected {
            if i >= parts.len() || parts[i].owner != self.kit.level {
                return Err("Select the parts again");
            }
            let mut next = parts[i].parent;
            for _ in 0..parts.len() {
                let Some(j) = next else { break };
                if self.kit.selected.contains(&j) {
                    break;
                }
                next = parts.get(j).ok_or("Invalid parent")?.parent;
            }
            if next.is_none() {
                roots.push(i)
            }
        }
        let Some(&at) = roots.iter().min() else {
            return Err("Choose parts to group");
        };
        let parent = parts[at].parent;
        if roots.iter().any(|&i| parts[i].parent != parent) {
            return Err("Select siblings or include their parents");
        }
        let mut number = 1;
        let name = loop {
            let name = format!("Group {number}");
            if !parts.iter().any(|p| p.name == name) {
                break name;
            }
            number += 1;
        };
        let mut group = Part::new(parts[at].start, &name);
        group.group = true;
        group.pivot = std::array::from_fn(|axis| {
            roots.iter().map(|&i| parts[i].center()[axis]).sum::<f32>() / roots.len() as f32
        });
        let shift = |i: usize| i + usize::from(i >= at);
        self.kit.level = self.kit.level.map(shift);
        group.owner = self.kit.level;
        group.parent = parent.map(shift);
        for (i, p) in parts.iter_mut().enumerate() {
            p.owner = if self.kit.selected.contains(&i) {
                Some(at)
            } else {
                p.owner.map(shift)
            };
            p.parent = if roots.contains(&i) {
                Some(at)
            } else {
                p.parent.map(shift)
            };
        }
        parts.insert(at, group);
        self.kit.selected.clear();
        self.select(at);
        self.track_reveal = true;
        self.dirty = true;
        Ok(())
    }

    /// Delete a selection in one history step. Follow group ownership, never
    /// mechanical links to unselected objects outside the group.
    pub(super) fn delete_parts(&mut self) {
        let mut selected = std::mem::take(&mut self.kit.selected);
        if selected.is_empty() {
            if self.seq.camera || self.model.parts.is_empty() {
                return;
            }
            selected.push(self.active);
        }
        let mut picked = [false; MAX_PARTS];
        for i in selected {
            if self
                .model
                .parts
                .get(i)
                .is_some_and(|p| p.owner == self.kit.level)
            {
                picked[i] = true;
            }
        }
        let mut indices = Vec::new();
        let mut keep_mesh = false;
        for (i, part) in self.model.parts.iter().enumerate() {
            if self.model.members_path(i).any(|j| picked[j]) {
                indices.push(i);
            } else if !part.group {
                keep_mesh = true;
            }
        }
        if indices.is_empty() {
            return;
        }
        self.seq.playing = None;
        self.seq.graph = false;
        self.kit.selection_error = "";
        self.axis = None;
        self.adjust = Default::default();
        self.search.clear();
        self.lanes.show_all();
        self.track_reveal = true;
        if keep_mesh {
            for i in indices.into_iter().rev() {
                self.active = i;
                self.remove();
            }
        } else {
            // Only a draft may be empty. Never serialize an invalid empty mesh.
            self.model = Model::default();
            self.include_media();
            self.seek(self.seq.frame);
            self.clear_empty_view();
        }
    }

    pub(super) fn clear_empty_view(&mut self) {
        self.active = 0;
        self.kit.level = None;
        self.seq.camera = false;
        self.seq.camera_view = false;
        self.texture = None;
        self.window = None;
        self.views.release();
        self.pictures.clear();
        self.ids = Vec::new();
        self.focus_point = None;
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
        self.message.clear();
        self.dirty = true;
    }

    pub(super) fn selection_bar(&mut self, ui: &mut egui::Ui) {
        let p = crate::theme::palette();
        let count = self.kit.selected.len();
        egui::Frame::new()
            .fill(p.accent_soft)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if widgets::icon_button(ui, Icon::Close, false, "Cancel selection").clicked() {
                        self.kit.selected.clear();
                    }
                    ui.strong(format!("{count} selected"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                count >= 2,
                                egui::Button::new(
                                    egui::RichText::new("Group").strong().color(p.ink),
                                )
                                .fill(p.mint)
                                .min_size(Vec2::new(65., 36.)),
                            )
                            .clicked()
                        {
                            if let Err(msg) = self.group_selected() {
                                self.kit.selection_error = msg;
                            }
                        }
                        if widgets::icon_button(ui, Icon::Delete, false, "Delete selected parts")
                            .clicked()
                        {
                            self.delete_parts();
                        }
                        if ui.button("All").clicked() {
                            self.kit.selected = (0..self.model.parts.len())
                                .filter(|&i| self.model.parts[i].owner == self.kit.level)
                                .collect();
                            self.kit.selection_error = "";
                        }
                    });
                });
                if !self.kit.selection_error.is_empty() {
                    ui.colored_label(p.danger, self.kit.selection_error);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delete_checked_objects_and_group_contents_without_removing_linked_parts() {
        let mut st = Studio::new("Test".into(), Model::figure());
        let ctx = egui::Context::default();
        let original = st.model.parts.clone();
        st.before_import();
        st.toggle_part(1);
        st.toggle_part(3);
        st.delete_parts();
        st.end_input(&ctx);
        let kept = st.model.parts.clone();
        assert!(st.model.valid_parts());
        assert_eq!(kept.len(), original.len() - 2);
        assert_eq!(kept[1].name, original[2].name);
        assert_eq!(kept[1].parent, Some(0));
        st.restore(false);
        assert_eq!(st.model.parts, original);
        st.toggle_part(1);
        st.toggle_part(3);
        st.group_selected().unwrap();
        st.delete_parts();
        assert_eq!(st.model.parts, kept);
        st.kit.selected = (0..st.model.parts.len()).collect();
        st.delete_parts();
        assert!(st.model.parts.is_empty() && st.model.faces.is_empty());
        st.add(Model::cube());
        assert!(st.model.valid_parts());
        assert_eq!(st.model.parts.len(), 1);
    }

    #[test]
    fn group_visibility_and_tint_follow_only_the_selected_branches() {
        let mut st = Studio::new("Character".into(), Model::figure());
        st.toggle_part(2);
        st.toggle_part(3);
        let initial = st.model.parts.clone();
        assert!(st.group_selected().is_err());
        assert_eq!(initial, st.model.parts);
        st.toggle_part(1);
        st.group_selected().unwrap();
        st.model.parts[st.active].hidden = true;
        st.model.parts[st.active].color = Some([42, 66, 98]);
        let (hidden, colors) = st.model.group_styles();
        assert_eq!(
            &hidden[..8],
            &[false, true, true, true, true, false, false, false]
        );
        assert_eq!(colors[3], Some([42, 66, 98]));
        assert_eq!(colors[5], None);
    }

    #[test]
    fn group_preserves_rig_animation_and_mesh_and_undo() {
        let mut st = Studio::new("Test".into(), Model::figure());
        st.model.parts[1].angles[1] = 30.;
        st.select(1);
        st.record(true);
        let initial = st.model.clone();
        let original = initial.transforms(Some(0.));
        st.before_import();
        for i in [1, 2, 3] {
            st.toggle_part(i);
        }
        st.group_selected().unwrap();
        let ctx = egui::Context::default();
        st.end_input(&ctx);
        let m = &mut st.model;
        assert!(m.valid_parts());
        assert_eq!(m.faces, initial.faces);
        assert_eq!(m.parts[1].parent, Some(0));
        assert_eq!(m.parts[3].parent, Some(2));
        assert_eq!(m.parts[2].keys, initial.parts[1].keys);
        let test = [0.04, 0.03, 0.02];
        let moved = m.transforms(Some(0.));
        for (i, t) in original.iter().enumerate() {
            assert_eq!(t.point(test), moved[i + usize::from(i >= 1)].point(test));
        }
        m.parts[1].offset[0] = 0.15;
        let after = kit::decode(&serde_json::to_vec(&m).unwrap())
            .unwrap()
            .transforms(Some(0.));
        for i in 2..=4 {
            assert!((after[i].point(test)[0] - moved[i].point(test)[0] - 0.15).abs() < 1e-5);
        }
        assert_eq!(after[5].point(test), moved[5].point(test));
        st.restore(false);
        assert_eq!(st.model.parts, initial.parts);
        st.restore(true);
        assert!(st.model.parts[1].group);
        st.remove();
        assert_eq!(st.model.parts, initial.parts);
    }
    #[test]
    fn nested_edit_isolates_render_and_hit_map_after_reload() {
        let mut st = Studio::new("Rig".into(), Model::figure());
        for i in [1, 3] {
            st.toggle_part(i);
        }
        st.group_selected().unwrap();
        let root = st.active;
        st.enter_group();
        assert_eq!(st.kit.level, Some(root));
        let names = |m: &Model, group| {
            m.parts
                .iter()
                .filter(|p| p.owner == group)
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&st.model, Some(root)), ["Head", "Arm L"]);
        let mut picks = vec![u16::MAX; 128 * 128];
        let m = &st.model;
        let proj = Projection::new([0.; 3], 1.);
        let full = m.raster(proj, 128, None);
        let world = m.transforms(None);
        let outer = m.raster_world(proj, 128, Some(&mut picks), &world, Some(&m.targets(None)));
        assert_eq!(full, outer);
        assert!(picks.contains(&(root as u16)));
        assert!(!picks.contains(&2) && !picks.contains(&4));
        picks.fill(u16::MAX);
        let inside = m.raster_world(
            proj,
            128,
            Some(&mut picks),
            &world,
            Some(&m.targets(st.kit.level)),
        );
        assert_ne!(full, inside);
        assert!(picks.contains(&2) && picks.contains(&4));
        assert!(picks.iter().all(|&v| matches!(v, 2 | 4 | u16::MAX)));
        st.before_import();
        for i in [2, 4] {
            st.toggle_part(i);
        }
        st.group_selected().unwrap();
        st.end_input(&egui::Context::default());
        st.restore(false);
        assert_eq!(names(&st.model, st.kit.level), ["Head", "Arm L"]);
        st.restore(true);
        assert_eq!(names(&st.model, st.kit.level), ["Group 2"]);
        st.model = kit::decode(&serde_json::to_vec(&st.model).unwrap()).unwrap();
        st.enter_group();
        assert_eq!(names(&st.model, st.kit.level), ["Head", "Arm L"]);
        st.add(Model::cube());
        assert_eq!(st.model.parts[st.active].owner, st.kit.level);
        st.leave_group();
        st.remove();
        assert_eq!(names(&st.model, st.kit.level), ["Head", "Arm L", "Cube"]);
        st.leave_group();
        assert_eq!(st.active, root);
        assert_eq!(st.kit.level, None);
        st.model.parts[root].owner = Some(root);
        assert!(!st.model.valid_parts());
        st.model.parts[root].owner = Some(usize::MAX);
        assert!(!st.model.valid_parts());
    }
    #[test]
    fn legacy_group_style_survives_before_and_after_opening_studio() {
        let mut st = Studio::new("Rig".into(), Model::figure());
        for i in [1, 3] {
            st.toggle_part(i);
        }
        st.group_selected().unwrap();
        let mut m = st.model;
        m.parts[1].hidden = true;
        for p in &mut m.parts {
            p.owner = None;
        }
        let before = m.group_styles();
        assert!(before.0[2] && before.0[3] && before.0[4] && !before.0[5]);
        m.migrate_members();
        assert_eq!(m.group_styles(), before);
        assert_eq!(m.parts[3].owner, Some(1));
    }
}
