//! Group tracks are identity parents with an empty face range. Mesh and
//! animation data stay on the original parts, in their original order.
use super::*;
use crate::widgets::{self, Icon};

impl Model {
    /// Wrap an imported assembly in one identity group track without baking
    /// vertices, flattening the character, or changing any authored keys.
    pub(crate) fn as_group(mut self, name: &str) -> Result<Self, String> {
        if self.parts.is_empty() || self.faces.is_empty() || !self.valid_parts() {
            return Err("An empty or invalid model cannot be grouped".into());
        }
        self.migrate_members();
        let roots = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.owner.is_none())
            .collect::<Vec<_>>();
        if roots.len() == 1 && roots[0].1.group {
            return Ok(self); // Preserve existing native groups; no redundant wrapper.
        }
        if self.parts.len() >= MAX_PARTS {
            return Err("No spare track for a model group (256 track scene limit). Import separate parts instead.".into());
        }
        let mut group = Part::new(0, &format!("{name} Group"));
        group.group = true;
        group.pivot = std::array::from_fn(|axis| {
            roots.iter().map(|(_, p)| p.center()[axis]).sum::<f32>() / roots.len() as f32
        });
        for p in &mut self.parts {
            p.owner = Some(p.owner.map_or(0, |i| i + 1));
            p.parent = Some(p.parent.map_or(0, |i| i + 1));
        }
        self.parts.insert(0, group);
        debug_assert!(self.valid_parts());
        Ok(self)
    }

    /// Joint guides are allowed across collapsed group boundaries. The
    /// ownership tree scopes what is shown, but never removes real joints.
    pub(super) fn editable_joints(&self, level: Option<usize>) -> Vec<usize> {
        let visible = self.targets(level);
        let hidden = self.group_styles().0;
        self.parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                // Unlinked imported meshes still have authored editable
                // pivots; draw their dots without inventing parent links.
                (!p.group && !p.hidden && !hidden[i] && visible[i] != u16::MAX).then_some(i)
            })
            .collect()
    }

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
    pub(super) fn select_joint(&mut self, part: usize) {
        let owner = self.model.parts[part].owner;
        if owner != self.kit.level {
            self.change_level(owner, part);
        } else {
            self.select(part);
        }
        self.tool = Tool::Rotate;
    }

    /// A drag on a descendant joint edits its native local Z channel while
    /// leaving the collapsed group selected in the timeline. A tap can enter
    /// the group for direct access to the individual joint's other tracks.
    pub(super) fn rotate_joint(&mut self, part: usize, delta: f32) {
        if part >= self.model.parts.len() || !delta.is_finite() {
            return;
        }
        let active = self.active;
        self.active = part;
        self.model.parts[part].angles[2] =
            (self.model.parts[part].angles[2] + delta).clamp(-360., 360.);
        self.record(false);
        self.active = active;
    }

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
        self.kit.rig = true;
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
        self.joint_drag = None;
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
    fn optional_import_group_preserves_meshes_poses_and_keys_without_duplicate_wrapper() {
        let mut st = Studio::new("Character".into(), Model::figure());
        st.select(3);
        st.record(true);
        st.seek(12);
        st.model.parts[3].angles[2] = 35.;
        st.record(true);
        let original = st.model;
        let m = original.clone().as_group("Traveler").unwrap();
        assert_eq!(m.parts.len(), original.parts.len() + 1);
        assert!(m.parts[0].group);
        assert_eq!(m.parts[0].name, "Traveler Group");
        assert_eq!(m.faces, original.faces);
        for (i, part) in original.parts.iter().enumerate() {
            let grouped = &m.parts[i + 1];
            assert_eq!(grouped.owner, Some(0));
            assert_eq!(grouped.parent, Some(part.parent.map_or(0, |p| p + 1)));
            assert_eq!(grouped.pivot, part.pivot);
            assert_eq!(grouped.keys, part.keys);
        }
        for t in [0., 0.2, 0.4] {
            let a = original.transforms(Some(t));
            let b = m.transforms(Some(t));
            for (i, v) in a.iter().enumerate() {
                assert_eq!(
                    v.point([0.01, -0.02, 0.03]),
                    b[i + 1].point([0.01, -0.02, 0.03])
                );
            }
            let a = original.raster_at(Projection::new([0.; 3], 1.), 128, None, Some(t));
            let b = m.raster_at(Projection::new([0.; 3], 1.), 128, None, Some(t));
            assert_eq!(a, b);
        }
        let saved = kit::decode(&serde_json::to_vec(&m).unwrap()).unwrap();
        let again = saved.as_group("Do not duplicate").unwrap();
        assert_eq!(again.parts, m.parts);
        assert_eq!(again.editable_joints(None).len(), original.parts.len());
        assert_eq!(original.editable_joints(None).len(), original.parts.len());
        assert_eq!(Model::cube().editable_joints(None), vec![0]);
    }

    #[test]
    fn actual_collapsed_group_yellow_joint_drag_and_archive_roundtrip() {
        use exomotion_shared::project::{FrameRate, Project};
        let size = Vec2::new(390., 740.);
        let mut project = Project::new(
            "yellow-joints",
            "Yellow joints",
            390,
            740,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        );
        project.duration_frames = 90;
        let mut state = EditorState::new(project, None);
        open_import(
            &mut state,
            "Character".into(),
            Model::figure().as_group("Character").unwrap(),
        );
        let arm = state
            .studio
            .as_ref()
            .unwrap()
            .model
            .parts
            .iter()
            .position(|p| p.name == "Arm L")
            .unwrap();
        let studio = state.studio.as_mut().unwrap();
        studio.select(arm);
        studio.record(true);
        studio.select(0);
        assert!(studio.kit.rig);
        let mut controls = FlyControls::default();
        let ctx = egui::Context::default();
        ctx.set_os(egui::os::OperatingSystem::Android);
        crate::theme::apply(&ctx);
        let frame = |ctx: &egui::Context,
                     state: &mut EditorState,
                     controls: &mut FlyControls,
                     events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ui| workspace(ui, state, controls),
            )
        };
        let out = frame(&ctx, &mut state, &mut controls, vec![]);
        let circles = out
            .shapes
            .iter()
            .filter_map(|sh| match &sh.shape {
                egui::Shape::Circle(c)
                    if c.fill == Color32::YELLOW && (c.radius == 5. || c.radius == 7.) =>
                {
                    Some(c.center)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let indices = state.studio.as_ref().unwrap().model.editable_joints(None);
        assert_eq!(
            circles.len(),
            indices.len(),
            "actual yellow guides on collapsed group"
        );
        let pos = circles[indices.iter().position(|&i| i == arm).unwrap()];
        if let Some(dir) = std::env::var_os("EXO_GROUPED_OUT") {
            let mut textures = std::collections::HashMap::new();
            for (&id, del) in &out.textures_delta.set {
                let egui::ImageData::Color(image) = &del[0].image;
                textures.insert(id, image.clone());
            }
            let meshes = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
            let mut pixels = image::RgbaImage::new(size.x as u32, size.y as u32);
            exomotion_raster::compose(&mut pixels, [0, 0, 0, 255], &meshes, &textures).unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            image::DynamicImage::ImageRgba8(pixels)
                .to_rgb8()
                .save(std::path::PathBuf::from(dir).join("grouped-yellow-joints.jpg"))
                .unwrap();
        }
        out.drop_without_applying_deltas();
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            &ctx,
            &mut state,
            &mut controls,
            vec![egui::Event::PointerMoved(pos), button(pos, true)],
        )
        .drop_without_applying_deltas();
        let goal = pos + Vec2::new(28., 0.);
        frame(
            &ctx,
            &mut state,
            &mut controls,
            vec![egui::Event::PointerMoved(goal)],
        )
        .drop_without_applying_deltas();
        frame(&ctx, &mut state, &mut controls, vec![button(goal, false)])
            .drop_without_applying_deltas();
        let st = state.studio.as_mut().unwrap();
        assert_eq!(
            st.active, 0,
            "group track remains selected after joint drag"
        );
        assert_eq!(st.kit.level, None);
        assert!(
            st.model.parts[arm].angles[2].abs() > 1.,
            "real yellow joint drag changes original part"
        );
        assert_eq!(st.model.parts[arm].keys.len(), 1);
        assert_eq!(
            st.model.parts[arm].keys[0].pose.angles,
            st.model.parts[arm].angles
        );
        assert_eq!(st.model.parts[0].angles, [0.; 3]);
        let angle = st.model.parts[arm].angles[2];
        // One native editable scene layer, with one group and the same real arm key.
        let mut st = state.studio.take().unwrap();
        st.commit_to_main(&mut state).unwrap();
        assert_eq!(state.layers.len(), 1);
        state.sync_project().unwrap();
        let archive = crate::archive::zip(&state.project).unwrap();
        let mut reopened = EditorState::new(crate::archive::read(&archive).unwrap(), None);
        let id = reopened.layers[0].id.clone();
        reopened.select_layer(Some(id));
        edit(&mut reopened);
        let st = reopened.studio.as_mut().unwrap();
        assert_eq!(st.model.parts[arm].angles[2], angle);
        assert_eq!(st.model.parts[arm].keys.len(), 1);
        assert!(st.kit.rig);
        st.select_joint(arm);
        assert_eq!(st.kit.level, Some(0));
        assert_eq!(st.active, arm);
        st.leave_group();
        assert_eq!(st.kit.level, None);
        assert_eq!(st.active, 0);
    }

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
