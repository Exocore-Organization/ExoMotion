//! Editable text meshes. Triangulate the winding contours into front and back
//! caps, then join each contour (including counters) with a wall.
use super::*;
#[derive(Default)]
struct Outline {
    paths: Vec<Vec<Pos2>>,
    x: f32,
}
impl Outline {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(x + self.x, -y)
    }
    fn curve(&mut self, b: Pos2, c: Option<Pos2>, d: Pos2) {
        let path = self.paths.last_mut().unwrap();
        let a = *path.last().unwrap();
        for n in 1..=6 {
            let t = n as f32 / 6.;
            let p = a.lerp(b, t);
            path.push(if let Some(c) = c {
                let q = b.lerp(c, t);
                p.lerp(q, t).lerp(q.lerp(c.lerp(d, t), t), t)
            } else {
                p.lerp(b.lerp(d, t), t)
            });
        }
    }
}
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.paths.push(vec![self.at(x, y)]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.paths.last_mut().unwrap().push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.curve(self.at(x1, y1), None, self.at(x, y));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.curve(self.at(x1, y1), Some(self.at(x2, y2)), self.at(x, y));
    }
    fn close(&mut self) {}
}
pub(super) fn make(text: &str, depth: f32) -> Result<Model, String> {
    build(text, depth, false)
}
pub(super) fn build(text: &str, depth: f32, split: bool) -> Result<Model, String> {
    with_face(text, depth, split, None)
}
pub(super) fn with_face(
    text: &str,
    depth: f32,
    split: bool,
    face: Option<&str>,
) -> Result<Model, String> {
    use base64::Engine;
    let decoded;
    let bytes: &[u8] = match face {
        Some("Inter") => include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
        Some("Mono") => include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
        Some("Lora") => include_bytes!("../../assets/fonts/Lora-Variable.ttf"),
        Some(encoded) if encoded.len() <= crate::fonts::MAX * 2 => {
            decoded = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| "Invalid font")?;
            &decoded
        }
        Some(_) => return Err("Font too large".into()),
        None => include_bytes!("../../assets/fonts/Inter-ExtraBold.ttf"),
    };
    if text.chars().count() > 32 || text.trim().is_empty() {
        return Err("Enter 1–32 characters".into());
    }
    let font = ttf_parser::Face::parse(bytes, 0).map_err(|_| "Cannot load font")?;
    let z = font.units_per_em() as f32 * depth / 2.;
    let mut m = Model::default();
    let mut x = 0.;
    for ch in text.chars() {
        let start = m.faces.len();
        let id = font
            .glyph_index(ch)
            .ok_or_else(|| format!("Unsupported character {ch}"))?;
        let mut outline = Outline {
            x,
            ..Default::default()
        };
        font.outline_glyph(id, &mut outline);
        x += font.glyph_hor_advance(id).unwrap_or_default() as f32;
        let mut quad = |q: [Point; 4]| {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                if m.faces.len() <= MAX_TRIANGLES {
                    m.faces.push((t, [214, 230, 253]));
                }
            }
        };
        crate::shapes::strips(outline.paths.iter().map(Vec::as_slice), |q| {
            quad(q.map(|p| [p.x, p.y, z]));
            quad(q.map(|p| [p.x, p.y, -z]));
        });
        for path in outline.paths {
            for (a, b) in path.iter().zip(path.iter().cycle().skip(1)) {
                if a != b {
                    quad([[a.x, a.y, z], [b.x, b.y, z], [b.x, b.y, -z], [a.x, a.y, -z]]);
                }
            }
        }
        if split && start < m.faces.len() {
            m.parts.push(Part::new(start, &ch.to_string()));
        }
        if m.faces.len() > MAX_TRIANGLES {
            return Err("Too many triangles. Shorten the text.".into());
        }
    }
    m.normalize()?;
    if split {
        m.centers()?;
        return Ok(m);
    }
    let mut part = Part::new(0, text);
    part.text = Some((text.to_owned(), depth));
    m.parts.push(part);
    Ok(m)
}
