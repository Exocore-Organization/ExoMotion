//! Procedural starters for the native Studio model. Geometry remains editable:
//! each named part uses the same mesh, pivot, hierarchy and keyframe system as imports.
use super::*;
use std::f32::consts::{PI, TAU};

pub(crate) const PRESETS: &[&str] = &[
    "house",
    "person",
    "courtyard",
    "park",
    "tree",
    "bench",
    "lamp",
    "crate",
];

#[derive(Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Palette {
    primary: [u8; 3],
    secondary: [u8; 3],
    accent: [u8; 3],
    skin: [u8; 3],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            primary: [236, 218, 190],
            secondary: [61, 83, 91],
            accent: [174, 79, 53],
            skin: [181, 126, 91],
        }
    }
}
type Rgb = [u8; 3];

/// Local starter geometry stays within ±0.45 for compatibility with older archives.
/// Placement of the completed group uses its transform instead of baking vertices.
#[derive(Clone, Copy)]
struct Place {
    origin: Point,
    size: f32,
}
impl Place {
    const ID: Self = Self {
        origin: [0.; 3],
        size: 1.,
    };
    fn map(self, p: Point) -> Point {
        std::array::from_fn(|i| self.origin[i] + self.size * p[i])
    }
    fn nested(self, origin: Point, size: f32) -> Self {
        Self {
            origin: self.map(origin),
            size: self.size * size,
        }
    }
}

#[derive(Default)]
struct Build {
    model: Model,
}
impl Build {
    fn group(&mut self, label: &str, parent: Option<usize>, pivot: Point) -> usize {
        let i = self.model.parts.len();
        let mut part = Part::new(self.model.faces.len(), label);
        part.group = true;
        part.owner = parent;
        part.parent = parent;
        part.pivot = pivot;
        self.model.parts.push(part);
        i
    }
    fn part(
        &mut self,
        label: &str,
        owner: usize,
        parent: usize,
        pivot: Point,
        place: Place,
        faces: impl IntoIterator<Item = Face>,
    ) -> usize {
        let i = self.model.parts.len();
        let mut part = Part::new(self.model.faces.len(), label);
        part.owner = Some(owner);
        part.parent = Some(parent);
        part.pivot = place.map(pivot);
        self.model.parts.push(part);
        self.model
            .faces
            .extend(faces.into_iter().map(|(v, c)| (v.map(|p| place.map(p)), c)));
        i
    }
    fn cuboid(
        &mut self,
        place: Place,
        owner: usize,
        parent: usize,
        name: &str,
        center: Point,
        half: Point,
        pivot: Point,
        rgb: Rgb,
    ) -> usize {
        let mut faces = Vec::with_capacity(12);
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let v = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]| {
                    let mut p = center;
                    p[axis] += sign * half[axis];
                    p[(axis + 1) % 3] += x * half[(axis + 1) % 3];
                    p[(axis + 2) % 3] += y * half[(axis + 2) % 3];
                    p
                });
                for tri in if sign > 0. {
                    [[0, 1, 2], [0, 2, 3]]
                } else {
                    [[0, 2, 1], [0, 3, 2]]
                } {
                    faces.push((tri.map(|i| v[i]), rgb));
                }
            }
        }
        self.part(name, owner, parent, pivot, place, faces)
    }
    // Thin colored panels, doors and legs still have physical depth.
    fn block(&mut self, p: Place, g: usize, label: &str, c: Point, half: Point, rgb: Rgb) -> usize {
        self.cuboid(p, g, g, label, c, half, c, rgb)
    }
    fn ellipsoid(
        &mut self,
        p: Place,
        owner: usize,
        parent: usize,
        label: &str,
        center: Point,
        radius: Point,
        pivot: Point,
        rgb: Rgb,
    ) -> usize {
        let segments = 12;
        let rings = 6;
        let at = |r: usize, j: usize| {
            let a = PI * r as f32 / rings as f32;
            let b = TAU * (j % segments) as f32 / segments as f32;
            let (s, c) = a.sin_cos();
            [
                center[0] + radius[0] * s * b.cos(),
                center[1] - radius[1] * c,
                center[2] + radius[2] * s * b.sin(),
            ]
        };
        let mut faces = Vec::with_capacity(2 * segments * (rings - 1));
        for r in 0..rings {
            for j in 0..segments {
                if r > 0 {
                    faces.push(([at(r, j), at(r + 1, j), at(r, j + 1)], rgb));
                }
                if r + 1 < rings {
                    faces.push(([at(r, j + 1), at(r + 1, j), at(r + 1, j + 1)], rgb));
                }
            }
        }
        self.part(label, owner, parent, pivot, p, faces)
    }
    fn cylinder(
        &mut self,
        p: Place,
        g: usize,
        label: &str,
        center: Point,
        r: f32,
        h: f32,
        rgb: Rgb,
    ) -> usize {
        let ring = |i: usize, y: f32| {
            let a = TAU * (i % 12) as f32 / 12.;
            [center[0] + r * a.cos(), y, center[2] + r * a.sin()]
        };
        let top = center[1] - h;
        let bottom = center[1] + h;
        let mut faces = Vec::with_capacity(48);
        for i in 0..12 {
            let (a, b, c, d) = (
                ring(i, top),
                ring(i + 1, top),
                ring(i + 1, bottom),
                ring(i, bottom),
            );
            faces.extend([
                ([a, b, c], rgb),
                ([a, c, d], rgb),
                ([[center[0], top, center[2]], b, a], rgb),
                ([[center[0], bottom, center[2]], d, c], rgb),
            ]);
        }
        self.part(label, g, g, center, p, faces)
    }
    fn house(&mut self, p: Place, root: usize, c: Palette) {
        let g = self.group("House", Some(root), p.map([0., 0.30, 0.]));
        self.block(
            p,
            g,
            "Concrete foundation",
            [0., 0.305, 0.],
            [0.33, 0.035, 0.26],
            [111, 111, 107],
        );
        self.block(
            p,
            g,
            "Wall shell",
            [0., 0.075, 0.],
            [0.30, 0.195, 0.23],
            c.primary,
        );
        let v = [
            [-0.35, -0.13, -0.28],
            [0.35, -0.13, -0.28],
            [0., -0.38, -0.28],
            [-0.35, -0.13, 0.28],
            [0.35, -0.13, 0.28],
            [0., -0.38, 0.28],
        ];
        let tris = [
            [0, 2, 1],
            [3, 4, 5],
            [0, 3, 5],
            [0, 5, 2],
            [2, 5, 4],
            [2, 4, 1],
            [0, 1, 4],
            [0, 4, 3],
        ];
        self.part(
            "Pitched roof",
            g,
            g,
            [0., -0.19, 0.],
            p,
            tris.map(|t| (t.map(|i| v[i]), c.accent)),
        );
        self.block(
            p,
            g,
            "Roof ridge",
            [0., -0.371, 0.],
            [0.018, 0.009, 0.285],
            c.secondary,
        );
        let d = self.cuboid(
            p,
            g,
            g,
            "Hinged entry door",
            [0., 0.152, 0.241],
            [0.060, 0.117, 0.010],
            [-0.06, 0.152, 0.241],
            c.secondary,
        );
        self.cuboid(
            p,
            g,
            d,
            "Brass handle",
            [0.038, 0.15, 0.254],
            [0.007, 0.012, 0.006],
            [0.038, 0.15, 0.254],
            [210, 181, 103],
        );
        self.block(
            p,
            g,
            "Entry steps",
            [0., 0.306, 0.276],
            [0.095, 0.022, 0.052],
            [169, 160, 144],
        );
        for (x, label) in [(-0.18, "Left"), (0.18, "Right")] {
            self.block(
                p,
                g,
                &format!("{label} glass window"),
                [x, 0.02, 0.235],
                [0.071, 0.065, 0.009],
                [82, 140, 160],
            );
            self.block(
                p,
                g,
                &format!("{label} window vertical frame"),
                [x, 0.02, 0.246],
                [0.006, 0.068, 0.005],
                [243, 237, 215],
            );
            self.block(
                p,
                g,
                &format!("{label} window horizontal frame"),
                [x, 0.02, 0.246],
                [0.074, 0.006, 0.005],
                [243, 237, 215],
            );
            self.block(
                p,
                g,
                &format!("{label} sill"),
                [x, 0.091, 0.253],
                [0.080, 0.007, 0.022],
                c.secondary,
            );
        }
        self.block(
            p,
            g,
            "Side window",
            [0.306, 0.026, -0.035],
            [0.009, 0.062, 0.079],
            [82, 140, 160],
        );
        self.block(
            p,
            g,
            "Side window crossbar",
            [0.317, 0.026, -0.035],
            [0.005, 0.005, 0.082],
            [243, 237, 215],
        );
        self.block(
            p,
            g,
            "Side window mullion",
            [0.317, 0.026, -0.035],
            [0.005, 0.065, 0.005],
            [243, 237, 215],
        );
        self.block(
            p,
            g,
            "Back window",
            [0.12, 0.025, -0.236],
            [0.08, 0.065, 0.009],
            [82, 140, 160],
        );
    }
    fn person(&mut self, p: Place, root: usize, c: Palette) {
        let g = self.group("Person • rigid joints", Some(root), p.map([0., 0.06, 0.]));
        let shirt = c.secondary;
        let pants = [67, 73, 85];
        let hair = [47, 33, 28];
        let torso = self.ellipsoid(
            p,
            g,
            g,
            "Torso",
            [0., -0.061, 0.],
            [0.100, 0.138, 0.064],
            [0., 0.057, 0.],
            shirt,
        );
        let neck = self.cuboid(
            p,
            g,
            torso,
            "Neck",
            [0., -0.194, 0.],
            [0.032, 0.042, 0.03],
            [0., -0.173, 0.],
            c.skin,
        );
        let head = self.ellipsoid(
            p,
            g,
            neck,
            "Head",
            [0., -0.276, 0.012],
            [0.072, 0.090, 0.061],
            [0., -0.205, 0.],
            c.skin,
        );
        self.ellipsoid(
            p,
            g,
            head,
            "Hair",
            [0., -0.324, -0.011],
            [0.077, 0.050, 0.065],
            [0., -0.324, -0.011],
            hair,
        );
        for (side, x) in [("L", -1.), ("R", 1.)] {
            self.ellipsoid(
                p,
                g,
                head,
                &format!("Ear {side}"),
                [x * 0.069, -0.268, 0.005],
                [0.012, 0.023, 0.016],
                [x * 0.069, -0.268, 0.005],
                c.skin,
            );
            self.ellipsoid(
                p,
                g,
                head,
                &format!("Eye {side}"),
                [x * 0.025, -0.282, 0.066],
                [0.012, 0.007, 0.006],
                [x * 0.025, -0.282, 0.066],
                [239, 231, 211],
            );
            self.ellipsoid(
                p,
                g,
                head,
                &format!("Pupil {side}"),
                [x * 0.025, -0.282, 0.071],
                [0.0045, 0.006, 0.003],
                [x * 0.025, -0.282, 0.071],
                [53, 38, 30],
            );
            let upper = self.ellipsoid(
                p,
                g,
                torso,
                &format!("Upper arm {side}"),
                [x * 0.116, -0.067, 0.],
                [0.031, 0.080, 0.034],
                [x * 0.111, -0.132, 0.],
                shirt,
            );
            let lower = self.ellipsoid(
                p,
                g,
                upper,
                &format!("Forearm {side}"),
                [x * 0.128, 0.060, 0.],
                [0.023, 0.068, 0.029],
                [x * 0.128, 0.005, 0.],
                c.skin,
            );
            self.ellipsoid(
                p,
                g,
                lower,
                &format!("Hand {side}"),
                [x * 0.129, 0.131, 0.003],
                [0.028, 0.032, 0.025],
                [x * 0.129, 0.109, 0.003],
                c.skin,
            );
            let thigh = self.ellipsoid(
                p,
                g,
                torso,
                &format!("Thigh {side}"),
                [x * 0.046, 0.142, 0.],
                [0.044, 0.105, 0.047],
                [x * 0.046, 0.070, 0.],
                pants,
            );
            let shin = self.ellipsoid(
                p,
                g,
                thigh,
                &format!("Shin {side}"),
                [x * 0.046, 0.276, 0.004],
                [0.033, 0.094, 0.039],
                [x * 0.046, 0.206, 0.004],
                pants,
            );
            self.ellipsoid(
                p,
                g,
                shin,
                &format!("Shoe {side}"),
                [x * 0.046, 0.365, 0.035],
                [0.039, 0.027, 0.058],
                [x * 0.046, 0.350, 0.012],
                [43, 46, 51],
            );
        }
        self.ellipsoid(
            p,
            g,
            head,
            "Nose",
            [0., -0.261, 0.076],
            [0.014, 0.020, 0.018],
            [0., -0.261, 0.076],
            c.skin,
        );
        self.cuboid(
            p,
            g,
            head,
            "Mouth",
            [0., -0.233, 0.066],
            [0.019, 0.0035, 0.004],
            [0., -0.233, 0.066],
            [112, 61, 52],
        );
    }
    fn tree(&mut self, p: Place, root: usize) {
        let g = self.group("Tree", Some(root), p.map([0., 0.34, 0.]));
        self.cylinder(p, g, "Trunk", [0., 0.15, 0.], 0.038, 0.19, [117, 82, 53]);
        self.ellipsoid(
            p,
            g,
            g,
            "Canopy",
            [0., -0.11, 0.],
            [0.19, 0.22, 0.17],
            [0., -0.11, 0.],
            [73, 121, 75],
        );
        self.ellipsoid(
            p,
            g,
            g,
            "Crown left",
            [-0.10, -0.06, 0.02],
            [0.13, 0.14, 0.13],
            [-0.10, -0.06, 0.02],
            [88, 142, 82],
        );
        self.ellipsoid(
            p,
            g,
            g,
            "Crown right",
            [0.095, -0.15, -0.015],
            [0.13, 0.15, 0.13],
            [0.095, -0.15, -0.015],
            [59, 107, 67],
        );
    }
    fn bench(&mut self, p: Place, root: usize, c: Palette) {
        let g = self.group("Bench", Some(root), p.map([0., 0.31, 0.]));
        for x in [-0.20, 0.20] {
            for z in [-0.092, 0.092] {
                self.block(
                    p,
                    g,
                    "Bench leg",
                    [x, 0.198, z],
                    [0.026, 0.125, 0.025],
                    c.secondary,
                );
            }
            self.block(
                p,
                g,
                "Back support",
                [x, 0.003, -0.113],
                [0.021, 0.143, 0.021],
                c.secondary,
            );
        }
        for z in [-0.10, -0.035, 0.035, 0.10] {
            self.block(
                p,
                g,
                "Seat slat",
                [0., 0.063, z],
                [0.28, 0.018, 0.028],
                [162, 110, 65],
            );
        }
        for y in [-0.12, -0.064, -0.008] {
            self.block(
                p,
                g,
                "Back slat",
                [0., y, -0.132],
                [0.28, 0.023, 0.015],
                [162, 110, 65],
            );
        }
    }
    fn lamp(&mut self, p: Place, root: usize, c: Palette) {
        let g = self.group("Street lamp", Some(root), p.map([0., 0.34, 0.]));
        self.cylinder(p, g, "Foot", [0., 0.317, 0.], 0.067, 0.023, c.secondary);
        self.cylinder(p, g, "Post", [0., 0.015, 0.], 0.018, 0.28, c.secondary);
        self.block(
            p,
            g,
            "Lamp arm",
            [0.071, -0.256, 0.],
            [0.088, 0.014, 0.015],
            c.secondary,
        );
        self.block(
            p,
            g,
            "Shade",
            [0.145, -0.25, 0.],
            [0.058, 0.021, 0.063],
            c.secondary,
        );
        self.block(
            p,
            g,
            "Glass bulb",
            [0.145, -0.219, 0.],
            [0.042, 0.018, 0.047],
            [251, 225, 132],
        );
    }
    fn crate_prop(&mut self, p: Place, root: usize, c: Palette) {
        let g = self.group("Wooden crate", Some(root), p.map([0., 0.26, 0.]));
        self.block(
            p,
            g,
            "Crate body",
            [0., 0., 0.],
            [0.25, 0.23, 0.25],
            c.primary,
        );
        for x in [-0.225, 0.225] {
            for z in [-0.225, 0.225] {
                self.block(
                    p,
                    g,
                    "Corner brace",
                    [x, 0., z],
                    [0.035, 0.25, 0.035],
                    c.secondary,
                );
            }
        }
        for y in [-0.18, 0.18] {
            self.block(
                p,
                g,
                "Front binding",
                [0., y, 0.256],
                [0.25, 0.026, 0.012],
                c.accent,
            );
        }
    }
    fn world(&mut self, p: Place, root: usize, c: Palette, house: bool) {
        self.block(
            p,
            root,
            "Land foundation",
            [0., 0.38, 0.],
            [0.43, 0.045, 0.43],
            [114, 124, 91],
        );
        self.block(
            p,
            root,
            "Grass plot",
            [0., 0.33, 0.],
            [0.42, 0.012, 0.42],
            [102, 145, 83],
        );
        self.block(
            p,
            root,
            "Walkway",
            [0., 0.311, 0.20],
            [0.415, 0.008, 0.064],
            [174, 158, 130],
        );
        self.block(
            p,
            root,
            "Road",
            [0., 0.31, 0.335],
            [0.415, 0.009, 0.072],
            [72, 78, 83],
        );
        for x in [-0.31, -0.10, 0.11, 0.32] {
            self.block(
                p,
                root,
                "Road marking",
                [x, 0.298, 0.335],
                [0.063, 0.002, 0.007],
                [229, 220, 176],
            );
        }
        if house {
            self.house(p.nested([-0.20, 0.145, -0.14], 0.54), root, c);
            self.block(
                p,
                root,
                "Front walkway",
                [-0.20, 0.309, 0.084],
                [0.041, 0.007, 0.104],
                [177, 163, 141],
            );
            self.tree(p.nested([0.263, 0.141, -0.22], 0.55), root);
            for x in [0.05, 0.19, 0.33] {
                self.block(
                    p,
                    root,
                    "Planter edging",
                    [x, 0.305, -0.04],
                    [0.05, 0.018, 0.049],
                    [163, 111, 75],
                );
                self.ellipsoid(
                    p,
                    root,
                    root,
                    "Garden shrub",
                    [x, 0.259, -0.04],
                    [0.049, 0.045, 0.045],
                    [x, 0.259, -0.04],
                    [55, 105, 63],
                );
            }
        } else {
            self.tree(p.nested([-0.26, 0.11, -0.21], 0.64), root);
            self.tree(p.nested([0.26, 0.11, -0.21], 0.64), root);
            self.block(
                p,
                root,
                "Central square",
                [0., 0.309, -0.07],
                [0.145, 0.008, 0.14],
                [184, 174, 149],
            );
            self.cylinder(
                p,
                root,
                "Fountain basin",
                [0., 0.283, -0.08],
                0.097,
                0.029,
                [126, 130, 131],
            );
            self.cylinder(
                p,
                root,
                "Fountain water",
                [0., 0.251, -0.08],
                0.082,
                0.005,
                [68, 154, 186],
            );
            self.cylinder(
                p,
                root,
                "Fountain pedestal",
                [0., 0.205, -0.08],
                0.023,
                0.047,
                [203, 198, 177],
            );
        }
        self.bench(p.nested([0.20, 0.212, 0.09], 0.32), root, c);
        self.lamp(p.nested([-0.36, 0.16, 0.12], 0.44), root, c);
    }
}

pub(crate) fn build(a: &Value) -> Result<Model, String> {
    let preset = a["preset"].as_str().ok_or("Missing procedural preset")?;
    if !PRESETS.contains(&preset) {
        return Err("Unknown procedural preset".into());
    }
    let name = label(a["asset_name"].as_str().unwrap_or(preset).to_owned())?;
    let palette = if let Some(v) = a.get("palette") {
        serde_json::from_value(v.clone()).map_err(|_| {
            "Palette must contain RGB byte arrays for primary, secondary, accent or skin"
        })?
    } else {
        Palette::default()
    };
    let pos = if let Some(v) = a.get("position") {
        bounded(
            serde_json::from_value(v.clone()).map_err(|_| "Expected XYZ position")?,
            -1.,
            1.,
        )?
    } else {
        [0.; 3]
    };
    let size = a["scale"].as_f64().unwrap_or(1.) as f32;
    if !(0.05..=2.).contains(&size) {
        return Err("Use a scale between 0.05 and 2".into());
    }
    let mut b = Build::default();
    let root = b.group(&name, None, [0.; 3]);
    let p = Place::ID;
    match preset {
        "house" => b.house(p, root, palette),
        "person" => b.person(p, root, palette),
        "tree" => b.tree(p, root),
        "bench" => b.bench(p, root, palette),
        "lamp" => b.lamp(p, root, palette),
        "crate" => b.crate_prop(p, root, palette),
        "courtyard" => b.world(p, root, palette, true),
        "park" => b.world(p, root, palette, false),
        _ => unreachable!(),
    }
    b.model.parts[root].offset = pos;
    b.model.parts[root].scale = [size; 3];
    if b.model.faces.len() > MAX_TRIANGLES
        || !b.model.valid_parts()
        || b.model.faces.iter().any(|(face, _)| {
            face.iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 0.45)
        })
    {
        return Err("Procedural geometry exceeds native archive bounds".into());
    }
    Ok(b.model)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_native_builders_roundtrip_and_have_editable_parts() {
        for preset in PRESETS {
            let m = build(&json!({"preset":preset,"position":[0.1,0.0,0.0],"scale":0.7}))
                .unwrap_or_else(|e| panic!("{preset}: {e}"));
            assert!(m.faces.len() > 10 && m.parts.len() > 2, "{preset}");
            assert!(m.parts[0].group && m.parts[1..].iter().all(|p| p.owner.is_some()));
            let raw = serde_json::to_vec(&m).unwrap();
            let restored: Model = serde_json::from_slice(&raw).unwrap();
            assert!(restored.valid_parts());
            assert_eq!(m.faces, restored.faces);
            assert_eq!(m.parts, restored.parts);
        }
    }
}
