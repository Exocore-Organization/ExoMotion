//! Fixed-rate rigid animation tracks stored with a mesh. Track transforms
//! map authored (Y-up) vertices to world space. Editor offsets are local.
use super::*;
use std::collections::BTreeMap;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Shot {
    fps: u32,
    lens: Vec<[f32; 8]>,
    sun: Point,
    tracks: BTreeMap<String, Vec<[f32; 12]>>,
    #[serde(default)]
    origin: Point,
    #[serde(default)]
    span: f32,
}
#[derive(Default)]
pub(super) struct Activity {
    pub spans: Vec<(f32, f32)>,
    pub peaks: Vec<(f32, f32)>,
}
impl Shot {
    pub(super) fn sample(&self, t: f32) -> usize {
        ((t * self.fps as f32).round() as usize).min(self.lens.len().saturating_sub(1))
    }
    // Run-length encode actual changes once per draft. Limit the number
    // of bins for long imported clips, keeping gaps between stationary poses.
    pub(super) fn activity(&self, name: Option<&str>) -> Activity {
        fn changes<const N: usize>(samples: &[[f32; N]], fps: u32) -> Activity {
            let mut result = Activity::default();
            if fps == 0 || samples.len() < 2 {
                return result;
            }
            let step = (samples.len() - 1).div_ceil(1024);
            let mut start = None;
            let mut max_change = 0.0_f32;
            for i in (0..samples.len() - 1).step_by(step) {
                let stop = (i + step).min(samples.len() - 1);
                // Relative motion within one track only. A camera sample and
                // a world matrix use different units and are never compared.
                let peak = samples[i..=stop]
                    .windows(2)
                    .map(|v| {
                        (0..N)
                            .map(|j| (v[1][j] - v[0][j]).abs())
                            .fold(0.0_f32, f32::max)
                    })
                    .fold(0.0_f32, f32::max);
                result.peaks.push((i as f32 / fps as f32, peak));
                max_change = max_change.max(peak);
                if peak > 0. {
                    start.get_or_insert(i);
                } else if let Some(begin) = start.take() {
                    result
                        .spans
                        .push((begin as f32 / fps as f32, i as f32 / fps as f32));
                }
            }
            if let Some(begin) = start {
                result.spans.push((
                    begin as f32 / fps as f32,
                    (samples.len() - 1) as f32 / fps as f32,
                ));
            }
            if max_change > 0. {
                for (_, peak) in &mut result.peaks {
                    *peak = (*peak / max_change).sqrt();
                }
            }
            result
        }
        match name {
            None => changes(&self.lens, self.fps),
            Some(key) => self
                .tracks
                .get(key)
                .map(|v| changes(&v[..v.len().min(self.lens.len())], self.fps))
                .unwrap_or_default(),
        }
    }
    // The work view stores normalized Y-down vertices. Apply the same
    // authored rigid track as the render camera and normalize back. Keep
    // untracked geometry (terrain, buildings) in its original basis.
    pub(super) fn placement(&self, name: &str, frame: usize) -> Option<motion::Matrix> {
        let track = self.tracks.get(name)?;
        let a = track.get(frame).or_else(|| track.last())?;
        if !self.span.is_finite() || self.span <= 0. {
            return None;
        }
        let [x, y, z] = self.origin;
        let sign = [1., -1., 1.];
        let mut cols = [[0.; 3]; 4];
        for j in 0..3 {
            for k in 0..3 {
                cols[k][j] = sign[j] * a[4 * j + k] * sign[k];
            }
            let v = a[4 * j] * x - a[4 * j + 1] * y + a[4 * j + 2] * z + a[4 * j + 3];
            cols[3][j] = (sign[j] * v - self.origin[j]) / self.span;
        }
        Some(motion::Matrix(cols))
    }
    pub(super) fn camera_at(&self, frame: usize, orbit: Point, xy: [f32; 2]) -> [f32; 8] {
        let turn = Projection::new(orbit, 1.);
        let mut camera = self
            .lens
            .get(frame)
            .copied()
            .unwrap_or([0., 1., 6., 0., 1., 0., 60., 0.]);
        camera[6] -= orbit[2].clamp(0., 100.) * 0.25;
        for i in 0..3 {
            camera[i] = camera[i + 3] + (camera[i] - camera[i + 3]) / turn.zoom;
        }
        let [_, _, _, right, up] = exomotion_raster::world::camera_axes(camera);
        for i in 0..3 {
            let delta = (right[i] * xy[0] - up[i] * xy[1]) * self.span;
            camera[i] += delta;
            camera[i + 3] += delta;
        }
        camera
    }
    pub(super) fn inspection_point(&self, orbit: Point, p: Point) -> Point {
        let [x, y, z] = Projection::new(orbit, 1.).inverse_rotate(p);
        let v = [x, -y, z];
        std::array::from_fn(|j| (v[j] - self.origin[j]) / self.span.max(1e-6))
    }
    #[cfg(test)]
    pub(super) fn image(
        &self,
        m: &Model,
        frame: usize,
        w: usize,
        orbit: Point,
    ) -> egui::ColorImage {
        self.image_at(
            m,
            frame,
            w,
            orbit,
            Some(frame as f32 / self.fps.max(1) as f32),
            &Pictures::default(),
            [0.; 2],
        )
    }
    pub(super) fn image_at(
        &self,
        m: &Model,
        frame: usize,
        w: usize,
        orbit: Point,
        time: Option<f32>,
        pictures: &Pictures,
        xy: [f32; 2],
    ) -> egui::ColorImage {
        let mut media = Vec::new();
        let mut triangles = Vec::with_capacity(m.faces.len());
        let world = m.transforms(time);
        let turn = Projection::new(orbit, 1.);
        let camera = self.camera_at(frame, orbit, xy);
        // An imported archive may contain overlapping or reversed ranges.
        // Never expand a triangle more than once per frame.
        let mut consumed = 0;
        let (hidden, colors) = m.group_styles();
        for (i, p) in m.parts.iter().take(256).enumerate() {
            if p.hidden || hidden[i] {
                continue;
            }
            let track = self
                .tracks
                .get(&p.name)
                .and_then(|v| v.get(frame).or(v.last()));
            let end = m.parts.get(i + 1).map_or(m.faces.len(), |next| next.start);
            let Some(faces) = m.faces.get(p.start..end) else {
                continue;
            };
            if p.start < consumed {
                continue;
            }
            consumed = end;
            let transform = |v| {
                let q = world[i].point(v);
                let [x, y, z]: Point = std::array::from_fn(|j| self.origin[j] + self.span * q[j]);
                let v = if let Some(a) = track {
                    std::array::from_fn(|j| {
                        a[4 * j] * x - a[4 * j + 1] * y + a[4 * j + 2] * z + a[4 * j + 3]
                    })
                } else {
                    [x, -y, z]
                };
                turn.rotate(v)
            };
            if p.surface.is_some() {
                if let (Some(corners), Some(image)) = (m.quad(p), pictures.frames.get(&i)) {
                    media.push(exomotion_raster::world::Picture {
                        corners: corners.map(transform),
                        image,
                    });
                }
                continue;
            }
            for &(f, c) in faces {
                let face = f.map(transform);
                triangles.push((face, colors[i].or(p.color).unwrap_or(c)));
            }
        }
        let sun = m
            .light
            .map(|[x, y, power]| [x, -y, power])
            .unwrap_or(self.sun);
        exomotion_raster::world::render_media(&triangles, &media, camera, sun, w, w * 9 / 16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{native, Format};
    use exomotion_shared::project::{FrameRate, Project};
    use std::fs;
    #[test]
    fn rigid_animation_roundtrip_and_seek() {
        let pose = |x| [1., 0., 0., x, 0., 1., 0., 0., 0., 0., 1., 0.];
        let model = Model {
            faces: vec![(
                [[-0.3, 0.3, 0.], [0.3, 0.3, 0.], [0., -0.3, 0.]],
                [230, 20, 0],
            )]
            .into(),
            parts: vec![Part::new(0, "Sword")],
            shot: Some(Arc::new(Shot {
                fps: 24,
                lens: vec![[0., 0., 3., 0., 0., 0., 50., 0.]; 2],
                sun: [-0.3, 0.8, 0.2],
                tracks: BTreeMap::from([("Sword".into(), vec![pose(0.), pose(3.)])]),
                origin: [0.; 3],
                span: 3.,
            })),
            ..Model::default()
        };
        let saved = serde_json::to_vec(&model).unwrap();
        let model: Model = serde_json::from_slice(&saved).unwrap();
        let shot = model.shot.as_ref().unwrap();
        assert!(shot.activity(None).spans.is_empty());
        assert_eq!(shot.activity(Some("Sword")).spans, vec![(0., 1. / 24.)]);
        let point = [0.1, -0.2, 0.];
        assert_eq!(shot.placement("Sword", 0).unwrap().point(point), point);
        assert_eq!(
            shot.placement("Sword", 1).unwrap().point(point),
            [1.1, -0.2, 0.]
        );
        assert!(shot.placement("Ground", 1).is_none());
        let center =
            |sec| shot.image(&model, shot.sample(sec), 128, [0.; 3]).pixels()[36 * 128 + 64];
        let first = center(0.);
        assert!(first.r() > first.g() * 2);
        assert_ne!(first, center(1. / 24.));
        assert_eq!(center(10.), center(1. / 24.));
        assert_eq!(center(0.), first);
    }
    #[test]
    #[ignore = "EXO_SHOT points to a local OBJ, MTL and rigid scene tracks"]
    fn render_rigid_shot() {
        let dir = std::path::PathBuf::from(std::env::var_os("EXO_SHOT").unwrap());
        let mut model = Model::default();
        model
            .ufbx(
                &fs::read(dir.join("world.obj")).unwrap(),
                true,
                &fs::read(dir.join("world.mtl")).unwrap(),
            )
            .unwrap();
        let mut shot: Shot =
            serde_json::from_slice(&fs::read(dir.join("motion.json")).unwrap()).unwrap();
        for k in shot.tracks.keys() {
            assert!(model.parts.iter().any(|p| &p.name == k), "Missing {k}");
        }
        let (origin, span) = model.normalize().unwrap();
        model.centers().unwrap();
        shot.origin = origin;
        shot.span = span;
        let frames = shot.lens.len() as u64;
        let fps = shot.fps;
        eprintln!(
            "{} objects, {} triangles, {frames} frames",
            model.parts.len(),
            model.faces.len()
        );
        if let Ok(list) = std::env::var("EXO_STILLS") {
            for n in list.split(',').map(|v| v.parse::<usize>().unwrap()) {
                let im = shot.image(&model, n, 800, [0.; 3]);
                let pixels: Vec<_> = im.pixels().iter().flat_map(|c| c.to_array()).collect();
                image::save_buffer(
                    dir.join(format!("f{n:03}.png")),
                    &pixels,
                    800,
                    450,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            return;
        }
        model.shot = Some(Arc::new(shot));
        let mut project = Project::new(
            "lantern-pass",
            "Lantern Pass",
            1280,
            720,
            FrameRate {
                numerator: fps,
                denominator: 1,
            },
        );
        project.duration_frames = frames;
        let mut s = crate::state::EditorState::new(project, None);
        insert(&mut s, "Lantern Pass / Village", model);
        s.layers[0].scale = [1., 1.];
        s.layers[0].end_sec = frames as f32 / fps as f32;
        crate::audio::insert(
            &mut s,
            "Foley / courtyard",
            fs::read(dir.join("foley.mp3")).unwrap(),
            0,
        )
        .unwrap();
        s.sync_project().unwrap();
        s.project.duration_frames = frames;
        let bytes = crate::archive::zip(&s.project).unwrap();
        let saved = crate::archive::read(&bytes).unwrap();
        fs::write(dir.join("Lantern-Pass.zip"), bytes).unwrap();
        native::write_frames(saved, Format::Mp4, &dir.join("Lantern-Pass.mp4"), |p| {
            if (p * 1000.) as u32 % 50 == 0 {
                eprintln!("{p}");
            }
            Ok(())
        })
        .unwrap();
    }
}
