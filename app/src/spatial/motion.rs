//! Per-object motion uses local seconds. The scene origin moves with its
//! layer, but remains fixed across a trim or split.
use super::*;
use crate::animation::Curve;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Pose {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye: Option<Point>,
    pub offset: Point,
    pub angles: Point,
    pub scale: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Key {
    pub time: f32,
    pub pose: Pose,
    pub curve: Curve,
}
pub(super) fn sample(keys: &[Key], t: f32) -> Option<Pose> {
    let i = keys.partition_point(|k| k.time <= t);
    let a = keys.get(i.saturating_sub(1))?;
    let Some(b) = keys.get(i) else {
        return Some(a.pose);
    };
    if t <= a.time || b.time <= a.time {
        return Some(a.pose);
    }
    let u = a.curve.sample((t - a.time) / (b.time - a.time));
    let mix = |x: Point, y: Point| std::array::from_fn(|j| x[j] + (y[j] - x[j]) * u);
    Some(Pose {
        eye: match (a.pose.eye, b.pose.eye) {
            (Some(x), Some(y)) => Some(mix(x, y)),
            // Keep legacy orbit optics until the first free camera cut.
            (eye, _) => eye,
        },
        offset: mix(a.pose.offset, b.pose.offset),
        angles: mix(a.pose.angles, b.pose.angles),
        scale: mix(a.pose.scale, b.pose.scale),
    })
}

impl Part {
    pub(super) fn pose(&self) -> Pose {
        Pose {
            eye: None,
            offset: self.offset,
            angles: self.angles,
            scale: self.scale,
        }
    }
    pub(super) fn set_pose(&mut self, p: Pose) {
        self.offset = p.offset;
        self.angles = p.angles;
        self.scale = p.scale;
    }
}

// Precompute the affine basis once per part, including the parent's pivot.
// No trigonometry, tree traversal or key lookup inside the triangle loop.
#[derive(Clone, Copy)]
pub(super) struct Matrix(pub(super) [Point; 4]);
impl Matrix {
    pub(super) fn local(pivot: Point, p: Pose) -> Self {
        let mut cols = [[0.; 3]; 4];
        for (j, col) in cols[..3].iter_mut().enumerate() {
            col[j] = p.scale[j];
        }
        for (i, angle) in p.angles.into_iter().enumerate() {
            if angle == 0. {
                continue;
            }
            let (s, c) = angle.to_radians().sin_cos();
            let (a, b) = ((i + 1) % 3, (i + 2) % 3);
            for v in &mut cols[..3] {
                (v[a], v[b]) = (v[a] * c - v[b] * s, v[a] * s + v[b] * c);
            }
        }
        let moved = Self(cols).point(pivot);
        cols[3] = std::array::from_fn(|i| pivot[i] + p.offset[i] - moved[i]);
        Self(cols)
    }
    pub fn vector(self, [x, y, z]: Point) -> Point {
        std::array::from_fn(|i| self.0[0][i] * x + self.0[1][i] * y + self.0[2][i] * z)
    }
    pub fn point(self, v: Point) -> Point {
        let q = self.vector(v);
        std::array::from_fn(|i| q[i] + self.0[3][i])
    }
    pub(super) fn child(self, local: Self) -> Self {
        let [x, y, z, o] = local.0;
        Self([
            self.vector(x),
            self.vector(y),
            self.vector(z),
            self.point(o),
        ])
    }
}
impl Model {
    pub(super) fn transforms(&self, time: Option<f32>) -> Vec<Matrix> {
        let count = self.parts.len().min(studio::MAX_PARTS);
        let mut world: Vec<_> = self
            .parts
            .iter()
            .take(count)
            .map(|p| {
                let pose = time
                    .and_then(|t| sample(&p.keys, t))
                    .unwrap_or_else(|| p.pose());
                Matrix::local(p.pivot, pose)
            })
            .collect();
        let mut done = [false; studio::MAX_PARTS];
        // A corrupt archive can contain cycles or invalid parent indices.
        let mut chain = Vec::new();
        for i in 0..count {
            if done[i] {
                continue;
            }
            chain.clear();
            let mut next = Some(i);
            while let Some(j) = next.filter(|&j| j < count && !done[j]) {
                if chain.contains(&j) {
                    next = None;
                    break;
                }
                chain.push(j);
                next = self.parts[j].parent;
            }
            let mut parent = next.and_then(|j| world.get(j)).copied();
            for &j in chain.iter().rev() {
                if let Some(m) = parent {
                    world[j] = m.child(world[j]);
                }
                done[j] = true;
                parent = Some(world[j]);
            }
        }
        world
    }
}
