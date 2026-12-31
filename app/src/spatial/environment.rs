//! Native distant scene sky. World-space camera rays sample a bounded procedural
//! panorama; no standalone media layer, billboard, disk asset or external service.
use super::{Point, Projection};
use eframe::egui::{self, Color32};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

const PANORAMA: [u32; 2] = [768, 384];
const MAX_VIEW: usize = 384;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Environment {
    pub preset: String,
    pub rotation: f32,
    pub ambient: f32,
}
impl Default for Environment {
    fn default() -> Self {
        Self {
            preset: crate::sky::PRESETS
                .first()
                .map(|p| p.id)
                .unwrap_or("")
                .to_owned(),
            rotation: 0.,
            ambient: 0.24,
        }
    }
}
impl Environment {
    pub(crate) fn validate(self) -> Result<Self, String> {
        if !crate::sky::PRESETS.iter().any(|p| p.id == self.preset) {
            return Err("Unknown sky preset; use scene_shader_presets to discover IDs".into());
        }
        if !(-360. ..=360.).contains(&self.rotation) || !(0. ..=1.).contains(&self.ambient) {
            return Err("Sky rotation must be finite −360…360°, ambient 0…1".into());
        }
        Ok(self)
    }
}

struct Panorama {
    image: RgbaImage,
    color: [f32; 3],
}
static CACHE: OnceLock<Mutex<VecDeque<(String, Arc<Panorama>)>>> = OnceLock::new();

fn panorama(preset: &str) -> Option<Arc<Panorama>> {
    if !crate::sky::PRESETS.iter().any(|p| p.id == preset) {
        return None;
    }
    let cache = CACHE.get_or_init(|| Mutex::new(VecDeque::new()));
    if let Ok(mut c) = cache.lock() {
        if let Some(i) = c.iter().position(|(key, _)| key == preset) {
            let pair = c.remove(i)?;
            let result = pair.1.clone();
            c.push_front(pair);
            return Some(result);
        }
    }
    // Generate without holding the lock. Two cached panoramas, approximately
    // 2.25 MiB total, never an unbounded per-scene/per-frame image cache.
    let image = crate::sky::render_sky(preset, PANORAMA[0], PANORAMA[1]).ok()?;
    let color = crate::sky::ambient_color(preset)?.map(|x| x * 255.);
    let result = Arc::new(Panorama { image, color });
    if let Ok(mut c) = cache.lock() {
        c.retain(|(key, _)| key != preset);
        c.push_front((preset.to_owned(), result.clone()));
        c.truncate(2);
    }
    Some(result)
}

fn ray(proj: Projection, x: f32, y: f32) -> Point {
    // Same perspective as MeshView: projected x = .5 + offset +
    // x * zoom / (1 - lens*z). At infinity z = -R and denominator
    // tends to lens*R. Orbit translation (eye_xy), and the free-flight
    // affine translation, cannot move a distant environment.
    let slope = if proj.lens.abs() < 1e-6 {
        0.32
    } else {
        proj.lens.abs()
    } / proj.zoom.max(1e-5);
    let local = [
        (x - 0.5 - proj.raster_offset.x) * slope,
        (y - 0.5 - proj.raster_offset.y) * slope,
        -1.,
    ];
    if let Some(m) = proj.world_to_view {
        // FlightView stores world-to-view basis columns. Transpose only
        // its rotation for directions: no eye translation in the sky.
        std::array::from_fn(|i| m.0[i][0] * local[0] + m.0[i][1] * local[1] + m.0[i][2] * local[2])
    } else {
        proj.inverse_rotate(local)
    }
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

fn texture_sample(image: &RgbaImage, u: f32, v: f32) -> [f32; 3] {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return [0.; 3];
    }
    let x = u.clamp(0., 1.) * (w - 1) as f32;
    let y = v.clamp(0., 1.) * (h - 1) as f32;
    let x0 = x as u32;
    let y0 = y as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let p = |p: &Rgba<u8>| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])];
    lerp(
        lerp(
            p(image.get_pixel(x0, y0)),
            p(image.get_pixel(x1, y0)),
            x - x0 as f32,
        ),
        lerp(
            p(image.get_pixel(x0, y1)),
            p(image.get_pixel(x1, y1)),
            x - x0 as f32,
        ),
        y - y0 as f32,
    )
}
fn sky_color(map: &RgbaImage, dir: Point, rotation: f32) -> [f32; 3] {
    let [x, y, z] = dir;
    let r = (x * x + y * y + z * z).sqrt().max(1e-6);
    let longitude = x.atan2(-z);
    let elevation = (-y / r).clamp(-1., 1.).asin();
    // The presets are original single-view sky illustrations, not measured
    // equirectangular HDRI photographs. Repeat the seamless illustration over
    // four azimuth tiles so the native camera's narrow legacy optics still
    // see cloud structure instead of a 40-pixel-wide color strip.
    let u = (0.5 + longitude / std::f32::consts::TAU * 4. + rotation / 360. * 4.).rem_euclid(1.);
    // The generated panorama occupies the hemisphere as an infinite color
    // environment; below-horizon views sample its lower atmosphere.
    let v = (0.60 - elevation / std::f32::consts::FRAC_PI_2 * 1.65).clamp(0., 1.);
    let base = texture_sample(map, u, v);
    // A procedural illustration need not have perfectly identical left/right
    // borders. Seam feathering keeps a 360° camera yaw continuous.
    const SEAM: f32 = 0.06;
    if u < SEAM {
        lerp(base, texture_sample(map, 1. - u, v), 0.5 * (1. - u / SEAM))
    } else if u > 1. - SEAM {
        lerp(
            base,
            texture_sample(map, 1. - u, v),
            0.5 * (1. - (1. - u) / SEAM),
        )
    } else {
        base
    }
}

fn backdrop(map: &Panorama, proj: Projection, side: usize, rotation: f32) -> Vec<Color32> {
    let mut out = Vec::with_capacity(side * side);
    let inv = 1. / side as f32;
    for y in 0..side {
        for x in 0..side {
            let direction = ray(proj, (x as f32 + 0.5) * inv, (y as f32 + 0.5) * inv);
            let rgb =
                sky_color(&map.image, direction, rotation).map(|v| v.round().clamp(0., 255.) as u8);
            out.push(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        }
    }
    out
}

fn sample_backdrop(bg: &[Color32], side: usize, x: usize, y: usize, n: usize) -> [u8; 3] {
    if side == n {
        let [r, g, b, _] = bg[y * n + x].to_array();
        return [r, g, b];
    }
    let u = ((x as f32 + 0.5) * side as f32 / n as f32 - 0.5).clamp(0., (side - 1) as f32);
    let v = ((y as f32 + 0.5) * side as f32 / n as f32 - 0.5).clamp(0., (side - 1) as f32);
    let ix = u as usize;
    let iy = v as usize;
    let nx = (ix + 1).min(side - 1);
    let ny = (iy + 1).min(side - 1);
    let p = |i: usize| {
        let [r, g, b, _] = bg[i].to_array();
        [f32::from(r), f32::from(g), f32::from(b)]
    };
    lerp(
        lerp(p(iy * side + ix), p(iy * side + nx), u - ix as f32),
        lerp(p(ny * side + ix), p(ny * side + nx), u - ix as f32),
        v - iy as f32,
    )
    .map(|v| v.round().clamp(0., 255.) as u8)
}

/// Apply sky hue to visible scene pixels (an optional ambient color grade,
/// not HDR/PBR illumination), then composite the distant opaque sky behind
/// geometry/media alpha. Existing depth and object hit buffers are untouched.
pub(super) fn compose(image: &mut egui::ColorImage, proj: Projection, setting: &Environment) {
    let Some(map) = panorama(&setting.preset) else {
        return;
    };
    let [w, h] = image.size();
    if w == 0 || w != h {
        return;
    }
    let side = w.min(MAX_VIEW).max(1);
    let rotation = if setting.rotation.is_finite() {
        setting.rotation.clamp(-360., 360.)
    } else {
        0.
    };
    let ambient = if setting.ambient.is_finite() {
        setting.ambient.clamp(0., 1.)
    } else {
        0.
    };
    let mean = map.color[0] * 0.2126 + map.color[1] * 0.7152 + map.color[2] * 0.0722;
    // Limit the scene color shift: a dusk preset should still retain material
    // details while softly changing warmth and brightness.
    let exposure = (0.74 + mean / 255. * 0.35).clamp(0.74, 1.09);
    let factor = map
        .color
        .map(|v| ((v + 48.) / (mean + 48.) * exposure).clamp(0.56, 1.29));
    let condition = crate::sky::condition(&setting.preset);
    let daylight_reference = 0.65;
    let sky_level = (mean / 255.).clamp(0., 1.);
    let loss = (1. - (sky_level + 0.08) / (daylight_reference + 0.08)).clamp(0., 1.);
    let shoulder = condition.ambient_shoulder() * ambient * loss.powf(0.90);
    let bg = backdrop(&map, proj, side, rotation);
    for (i, pixel) in image.pixels_mut().iter_mut().enumerate() {
        let [r, g, b, a] = pixel.to_array();
        let fg = [r, g, b];
        // Color32 RGB is premultiplied; compute relative surface luma in
        // straight color before applying the monotone highlight shoulder.
        // Pure sky pixels and depth/pick buffers remain untouched.
        let surface_luma = if a > 0 {
            (r as f32 * 0.2126 + g as f32 * 0.7152 + b as f32 * 0.0722) / a as f32
        } else {
            0.
        };
        let highlight_gain = if shoulder <= f32::EPSILON {
            1.
        } else {
            0.76 / (1. + shoulder * 0.48) + 0.24 / (1. + shoulder * surface_luma)
        };
        let rgb = std::array::from_fn::<u8, 3, _>(|k| {
            (fg[k] as f32 * (1. + (factor[k] - 1.) * ambient) * highlight_gain)
                .round()
                .clamp(0., a as f32) as u8
        });
        if a == 255 {
            *pixel = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            continue;
        }
        let sky = sample_backdrop(&bg, side, i % w, i / w, w);
        let out = std::array::from_fn::<u8, 3, _>(|k| {
            (u32::from(rgb[k]) + (u32::from(sky[k]) * u32::from(255 - a) + 127) / 255).min(255)
                as u8
        });
        *pixel = Color32::from_rgb(out[0], out[1], out[2]);
    }
}

pub(super) fn controls(ui: &mut egui::Ui, sky: &mut Option<Environment>) -> bool {
    let before = sky.clone();
    let mut selected = sky.as_ref().map(|s| s.preset.clone()).unwrap_or_default();
    let mut enabled = sky.is_some();
    if ui.checkbox(&mut enabled, "Sky environment").changed() {
        *sky = enabled.then(Environment::default);
        selected = sky.as_ref().map(|s| s.preset.clone()).unwrap_or_default();
    }
    let id = ui.scope_id().with("native-3d-sky");
    if crate::sky::picker(ui, &mut selected, id) {
        if selected.is_empty() || selected == "none" {
            *sky = None;
        } else if crate::sky::PRESETS.iter().any(|p| p.id == selected) {
            let mut env = sky.clone().unwrap_or_default();
            env.preset = selected;
            *sky = Some(env);
        }
    }
    if let Some(s) = sky.as_mut() {
        ui.add(
            egui::Slider::new(&mut s.rotation, -180. ..=180.)
                .text("Sky rotation")
                .suffix("°"),
        );
        ui.add(egui::Slider::new(&mut s.ambient, 0. ..=1.).text("Ambient match"));
        if ui.small_button("Clear sky").clicked() {
            *sky = None;
        }
    }
    ui.small("The sky is an infinite environment behind native geometry; camera rotation changes the view. Ambient is a subtle optional color grade, not HDR illumination.");
    before != *sky
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spatial::{FlightView, Model};
    #[test]
    fn scene_sky_camera_world_direction_and_translation() {
        let env = Environment::default();
        let map = panorama(&env.preset).expect("procedural sky preset");
        let p = Projection::new([0., 0., 50.], 1.);
        let a = backdrop(&map, p, 80, 0.);
        assert_eq!(a, backdrop(&map, p.translated([0.34, -0.2]), 80, 0.));
        assert_ne!(
            a,
            backdrop(&map, Projection::new([0., 85., 50.], 1.), 80, 0.)
        );
        assert_ne!(
            a,
            backdrop(&map, Projection::new([-55., 0., 50.], 1.), 80, 0.)
        );
        let f0 = FlightView::new([0., 0., 1.], [12., 20., 0.], [0., 0.]).apply(&mut []);
        let f1 = FlightView::new([0.4, 0.2, 0.1], [12., 20., 0.], [0.3, -0.4]).apply(&mut []);
        assert_eq!(backdrop(&map, f0, 80, 0.), backdrop(&map, f1, 80, 0.));
    }
    #[test]
    fn scene_sky_ambient_match_reduces_night_highlights_without_blackout() {
        let p = Projection::new([0., 20., 0.], 1.);
        let mut source = egui::ColorImage::filled([96, 96], Color32::TRANSPARENT);
        source.pixels_mut()[96 * 40 + 40] = Color32::from_rgb(235, 230, 215);
        source.pixels_mut()[96 * 40 + 41] = Color32::from_rgb(38, 44, 52);
        let mut base = source.clone();
        let mut day = source.clone();
        let mut night = source.clone();
        let config = Environment {
            preset: "night-starlit".into(),
            rotation: 0.,
            ambient: 0.24,
        };
        compose(
            &mut base,
            p,
            &Environment {
                ambient: 0.,
                ..config.clone()
            },
        );
        compose(&mut night, p, &config);
        compose(
            &mut day,
            p,
            &Environment {
                preset: "essential-clear".into(),
                ..config
            },
        );
        assert_eq!(
            base.pixels()[0],
            night.pixels()[0],
            "Ambient match must not change the sky itself"
        );
        assert_eq!(base.pixels()[96 * 40 + 40], source.pixels()[96 * 40 + 40]);
        let l =
            |px: Color32| 0.2126 * px.r() as f32 + 0.7152 * px.g() as f32 + 0.0722 * px.b() as f32;
        let high = l(night.pixels()[96 * 40 + 40]) / l(day.pixels()[96 * 40 + 40]);
        let low = l(night.pixels()[96 * 40 + 41]) / l(day.pixels()[96 * 40 + 41]);
        assert!(
            (0.30..0.85).contains(&high),
            "Night highlights should be distinctly subdued: {high}"
        );
        assert!(
            low > high && low > 0.5,
            "Shadow texture should stay readable: {low}"
        );
    }
    #[test]
    fn scene_sky_preserves_geometry_ids_and_roundtrips() {
        let mut m = Model::default();
        let [a, b, c, d] = [
            [-0.3, -0.3, 0.],
            [0.3, -0.3, 0.],
            [0.3, 0.3, 0.],
            [-0.3, 0.3, 0.],
        ];
        m.faces = vec![([a, b, c], [190, 205, 230]), ([a, c, d], [190, 205, 230])].into();
        m.parts.push(super::super::Part::new(0, "Sky test object"));
        let mut ids_a = vec![u16::MAX; 96 * 96];
        let base = m.raster(Projection::new([0., 20., 0.], 1.), 96, Some(&mut ids_a));
        assert_eq!(base.pixels()[0].a(), 0);
        m.sky = Some(Environment {
            ambient: 0.,
            ..Default::default()
        });
        let mut ids_b = vec![u16::MAX; 96 * 96];
        let result = m.raster(Projection::new([0., 20., 0.], 1.), 96, Some(&mut ids_b));
        assert_eq!(ids_a, ids_b);
        assert!(result.pixels().iter().all(|p| p.a() == 255));
        for (i, p) in base.pixels().iter().enumerate() {
            if p.a() == 255 {
                assert_eq!(*p, result.pixels()[i]);
            }
        }
        let reopened: Model = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(m.sky, reopened.sky);
        assert_eq!(result, reopened.render([0., 20., 0.], 96));
        assert!(Environment {
            preset: "missing-sky".to_owned(),
            ..Default::default()
        }
        .validate()
        .is_err());
        assert!(Environment {
            ambient: 1.2,
            ..Default::default()
        }
        .validate()
        .is_err());
    }
}
