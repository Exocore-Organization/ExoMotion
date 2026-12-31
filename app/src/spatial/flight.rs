//! A world-space eye with yaw about the vertical axis and local pitch.
//! Compose the camera with each instance once, before traversing its faces.
use super::*;

pub(super) struct FlightView {
    pub eye: Point,
    pub right: Point,
    pub down: Point,
    pub back: Point,
    pub focal: f32,
}
impl FlightView {
    pub fn new(eye: Point, [pitch, yaw, lens]: Point, [x, y]: [f32; 2]) -> Self {
        let (s, c) = yaw.to_radians().sin_cos();
        let (p, q) = pitch.to_radians().sin_cos();
        let right = [c, 0., s];
        let down = [s * p, q, -c * p];
        let back = [-s * q, p, c * q];
        Self {
            eye: std::array::from_fn(|i| eye[i] + right[i] * x + down[i] * y),
            right,
            down,
            back,
            focal: 0.8 * (lens / 100.).clamp(-8., 8.).exp2(),
        }
    }
    pub fn point(&self, u: f32, v: f32, d: f32) -> Point {
        std::array::from_fn(|i| {
            self.eye[i] + d * ((u * self.right[i] + v * self.down[i]) / self.focal - self.back[i])
        })
    }
    pub fn apply(&self, world: &mut [motion::Matrix]) -> Projection {
        let mut proj = Projection::new([0.; 3], 1.);
        proj.lens = 16.;
        proj.zoom = self.focal * proj.lens;
        let mut m = motion::Matrix(std::array::from_fn(|i| {
            if i < 3 {
                [self.right[i], self.down[i], self.back[i]]
            } else {
                [0.; 3]
            }
        }));
        let o = m.vector(self.eye);
        m.0[3] = [-o[0], -o[1], 1. / proj.lens - o[2]];
        proj.world_to_view = Some(m);
        for part in world {
            *part = m.child(*part);
        }
        proj
    }
}

impl Model {
    pub fn camera_aspect(&self) -> f32 {
        self.camera_frame.map_or_else(
            || self.native_aspect(false),
            |[w, h]| (w.max(1) as f32 / h.max(1) as f32).clamp(0.0625, 16.),
        )
    }
    fn native_aspect(&self, fly: bool) -> f32 {
        if !fly && self.shot.is_some() {
            16. / 9.
        } else {
            1.
        }
    }
    pub fn camera_uv(&self, fly: bool) -> Rect {
        let ratio = self.camera_aspect() / self.native_aspect(fly);
        Rect::from_center_size(
            Pos2::new(0.5, 0.5),
            Vec2::new(ratio.min(1.), ratio.recip().min(1.)),
        )
    }
    pub(super) fn at_time(&self, local: f32, sample: bool) -> Vec<motion::Matrix> {
        let mut world = self.transforms(sample.then_some(local));
        if let Some(shot) = &self.shot {
            let frame = shot.sample(local);
            for (m, part) in world.iter_mut().zip(&self.parts) {
                if let Some(track) = shot.placement(&part.name, frame) {
                    *m = track.child(*m);
                }
            }
        }
        world
    }
}
