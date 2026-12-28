//! Grunge uses a common procedural grain for masks and displacement maps.
use super::*;

struct Texture {
    region: i32,
    grain: u32,
    scale: f32,
    axis: Vec2,
    offset: Vec2,
    gamma: f32,
    contrast: f32,
    alpha: f32,
    ink: Ink,
    burn: f32,
    spread: f32,
    choke: f32,
    invert: bool,
    light: Option<Vec2>,
    mode: i32,
    displacement: Vec2,
    centered: bool,
}

impl Texture {
    fn new(l: &Layer, prefix: &str) -> Option<Self> {
        let value = |id: &str, d| l.v(&format!("{prefix}{id}"), d);
        let pair = |id: &str| l.pair(&format!("{prefix}{id}"), [0.; 2]) * l.g.unit;
        let displace = prefix.starts_with('d');
        if value("active", 0.) < 0.5 {
            return None;
        }
        Some(Self {
            region: value("region", 0.) as i32,
            grain: value("grain", 1.).round().clamp(1., 16.) as u32,
            scale: (value("scale", 1.) * l.v("scale", 60.) * l.g.unit).max(0.01),
            axis: Vec2::angled(value("angle", 0.).to_radians()),
            offset: pair(if displace { "toffset" } else { "offset" }),
            gamma: value("gamma", 1.).max(0.01).recip(),
            contrast: 2f32.powf(value("contrast", 0.) * 4.),
            alpha: value("alpha", 1.),
            ink: l.tint(&format!("{prefix}color"), 0xffff5566),
            burn: value("burn", 0.),
            spread: value("spread", 0.),
            choke: value("choke", 0.),
            invert: value("invert", 0.) >= 0.5,
            light: (value("light", 0.) >= 0.5)
                .then(|| Vec2::angled(value("lightAngle", 0.).to_radians()) * l.g.unit),
            mode: value("blendMode", 0.) as i32,
            displacement: pair("offset"),
            centered: displace && value("fromctr", 1.) >= 0.5,
        })
    }

    fn mask(&self, p: Vec2, edge: f32, seed: u32) -> f32 {
        let t = (p - self.offset) / self.scale;
        let x = t.dot(self.axis);
        let y = t.dot(self.axis.rot90());
        let seed = seed ^ self.grain.wrapping_mul(0xd32e879d);
        let frequency = 1. + ((self.grain - 1) / 4) as f32 * 1.7;
        let noise = |u, v| smooth_noise3(u, v, 0., seed);
        let grain = match self.grain % 4 {
            0 => noise(x * frequency * 8., y * frequency),
            1 => 0.6 * noise(x * frequency, y * frequency) + 0.4 * noise(x * 19., y * 19.),
            2 => (2. * noise(x * frequency, y * frequency) - 1.).abs(),
            _ => ramp(noise(x * frequency * 3., y * frequency * 3.) - 0.71, 0.2),
        };
        let grain = if self.invert { 1. - grain } else { grain };
        let region = match self.region {
            0 => edge,
            1 => 1. - edge,
            3 => 4. * edge * (1. - edge),
            _ => 1.,
        };
        let value = (grain.powf(self.gamma) - 0.5) * self.contrast + 0.5;
        let amount = (value + self.spread - self.choke).clamp(0., 1.);
        region
            * if self.centered {
                2. * amount - 1.
            } else {
                amount
            }
    }
}

pub(super) fn render(l: &Layer) -> RgbaImage {
    let strength = l.v("strength", 1.);
    if strength <= 0. {
        return l.src.clone();
    }
    let seed = l.seed();
    let tint = l.tint("color", 0xffa8683a);
    let tint_amount = l.v("tint", 0.15);
    let grain = l.v("grain", 0.6);
    let dirt = l.v("blotches", 0.6);
    let scale = (l.v("scale", 60.) * l.g.unit).max(0.01);
    let burn = l.v("burn", 0.6);
    let solid = l.tint("fillColor", 0xff777777);
    let solid_amount = if l.yes("c1active") {
        l.v("fillColorBlend", 0.)
    } else {
        0.
    };
    let textures: Vec<_> = (1..=8)
        .filter_map(|i| Texture::new(l, &format!("t{i}")))
        .collect();
    let displacements: Vec<_> = (1..=2)
        .filter_map(|i| Texture::new(l, &format!("d{i}")))
        .collect();
    let reach = (strength * l.side * 0.18).max(1.);
    l.draw(false, |p, original| {
        let border = (l.g.content.size() * 0.5 - p.abs()).min_elem();
        let mut edge = ramp(reach * 0.5 - border, reach);
        let point = p + l.center - Vec2::splat(0.5);
        // Include the interior edge of non-rectangular artwork and cutouts.
        for dir in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
            let neighbor = sample(l.src, point + dir * reach * 0.45);
            edge = edge.max((original[3] - neighbor[3] / 255.).max(0.));
        }
        let mut shift = Vec2::ZERO;
        for d in &displacements {
            shift += d.displacement * d.mask(p, edge, seed);
        }
        let mut source = original;
        if shift != Vec2::ZERO {
            let s = sample(l.src, point + shift);
            source = map_rgb(original, |_, i| s[i] / s[3].max(1.));
        }
        let q = p / scale;
        let rough = smooth_noise3(q.x, q.y, 0., seed);
        let flecks = fx::noise(
            (p.x / l.g.unit).floor() as i32,
            (p.y / l.g.unit).floor() as i32,
            seed,
        );
        let stains = ramp(rough - 0.66, 0.25) * dirt;
        let mut c = map_rgb(source, |x, _| {
            (x * (1. - stains * 0.7) * (1. - burn * edge) + (flecks - 0.5) * grain * 0.38)
                .clamp(0., 1.)
        });
        c = paint(c, tint, tint_amount, 0);
        for t in &textures {
            let mask = t.mask(p, edge, seed);
            let shade = t
                .light
                .map_or(0., |v| 2. * (mask - t.mask(p + v, edge, seed)));
            let ink = map_rgb(t.ink, |x, _| x * (1. - t.burn * 0.5) + shade);
            let opacity = mask * t.alpha;
            c = match t.mode {
                3 => paint(c, ink, opacity, 12),
                4 => gradient(c, original, opacity),
                mode => paint(c, ink, opacity, mode),
            };
        }
        gradient(original, paint(c, solid, solid_amount, 0), strength)
    })
}
