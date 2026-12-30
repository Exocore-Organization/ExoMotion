//! CPU effects on premultiplied layer pixels. The viewport and raster exporter
//! use the same projection, texture coordinates, light and clip-relative time.
use crate::{
    motion_effects as fx,
    state::{Layer, LayerKind},
};
use eframe::egui::{self, ColorImage, TextureId};
use exomotion_shared::project::Effect;
use image::{Rgba, RgbaImage};
type V = [f32; 3];
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: V) -> V {
    let length = dot(v, v).sqrt().max(1.0e-6);
    v.map(|x| x / length)
}
fn rgb(e: &Effect, key: &str, frame: f32) -> V {
    let [r, g, b, _] = fx::tint(e, key, frame, 0xffffffff);
    [r, g, b]
}
fn shade(mut pixel: Rgba<u8>, light: V, gain: f32) -> Rgba<u8> {
    for i in 0..3 {
        pixel[i] = (pixel[i] as f32 * light[i] * gain)
            .clamp(0., pixel[3] as f32)
            .round() as u8;
    }
    pixel
}

fn bump(src: &RgbaImage, e: &Effect, frame: f32) -> RgbaImage {
    let val = |key, d| fx::value(e, key, frame, d);
    let (sin, cos) = val("angle", 135.).to_radians().sin_cos();
    let light = unit([cos, -sin, 0.7]);
    let height = val("height", 4.) / 255.;
    let ambient = val("ambient", 0.4);
    let shine = val("shine", 0.3);
    let tint = rgb(e, "light", frame);
    let (w, h) = src.dimensions();
    let luma = |x: u32, y: u32| {
        let [r, g, b, _] = src[(x.min(w - 1), y.min(h - 1))].0;
        (r as f32 * 0.299 + g as f32 * 0.587 + b as f32 * 0.114) * height
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let n = unit([
            luma(x.saturating_sub(1), y) - luma(x + 1, y),
            luma(x, y.saturating_sub(1)) - luma(x, y + 1),
            1.,
        ]);
        let d = dot(n, light).max(0.);
        shade(src[(x, y)], tint, ambient + d + shine * d.powi(12))
    })
}

fn legacy_project(src: &RgbaImage, e: &Effect, frame: f32) -> RgbaImage {
    let get = |k, d| fx::value(e, k, frame, d);
    let pair = |id| fx::pair(e, id, frame, [0.; 2]);
    let pyramid = fx::key(e) == "pyramid";
    let axis = get("axis", 0.);
    let rot = [
        (0, 1, axis),
        (2, 0, get("rotY", 0.)),
        (1, 2, get("rotX", 0.)),
        (0, 1, get("rotZ", 0.) - axis),
        (2, 0, get("orientY", 0.)),
        (1, 2, get("orientX", 0.)),
        (0, 1, get("orientZ", 0.)),
    ]
    .map(|(a, b, angle)| (a, b, (-angle.to_radians()).sin_cos()));
    let rotate = |mut p: V| {
        for &(i, j, (s, c)) in &rot {
            (p[i], p[j]) = (c * p[i] - s * p[j], s * p[i] + c * p[j]);
        }
        p
    };
    let (w, h) = src.dimensions();
    let [px, py] = pair("position");
    let size = get("scale", 1.).max(0.01);
    let base = get("base", 0.75).max(0.01);
    let height = get("height", 1.3).max(0.01);
    let slope = base / height;
    let norm = (1. + slope * slope).sqrt();
    let precision = get("precision", 60.).clamp(10., 120.) as usize;
    let perspective = get("perspective", 0.5).clamp(0., 1.) * 0.35;
    let (sa, ca) = get("light", 135.).to_radians().sin_cos();
    let elevation = get("alElev", 100.) * get("lightHeight", 3.) / 300.;
    let light = rotate(unit([ca, -sa, -elevation]));
    let tint = rgb(e, "lightColor", frame);
    let ambient = get("ambient", 0.1);
    let diffuse = get("shading", 0.6);
    let shine = get("shine", 0.3);
    let gloss = get("glossiness", 15.).max(1.);
    let mode = get("lighting", 0.);
    let repeat = [get("texRepeatX", 1.), get("texRepeatY", 1.)];
    let offset = pair("texOffset");
    let mirror = get("texMirror", 0.) > 0.;
    let squeeze = get("squeeze", 0.);
    let crop = get("texCrop", 1.).max(0.05);
    let anchor = if get("texAnchor", 0.) == 0. { 0.5 } else { 0. };
    let (ts, tc) = get("texAngle", 0.).to_radians().sin_cos();
    let tex_mode = get("texMode", 0.);
    let back = get("back", 0.);
    let back_color = rgb(e, "backColor", frame);
    let blank = Rgba([0; 4]);
    let map = |uv: [f32; 2]| {
        let [u, v] = uv.map(|x| x - anchor);
        let uv = [tc * u - ts * v, ts * u + tc * v];
        let tex = [0, 1].map(|i| {
            let t = uv[i] * repeat[i] / crop + offset[i] + anchor;
            if tex_mode == 0. {
                t.clamp(0., 1.)
            } else if mirror {
                1. - (t.rem_euclid(2.) - 1.).abs()
            } else {
                t.rem_euclid(1.)
            }
        });
        src[(
            ((w - 1) as f32 * tex[0]).round() as u32,
            ((h - 1) as f32 * tex[1]).round() as u32,
        )]
    };
    RgbaImage::from_fn(w, h, |i, j| {
        let x = ((2. * (i as f32 + 0.5 - px) / w as f32) - 1.) / size;
        let y = ((2. * (j as f32 + 0.5 - py) / h as f32) - 1.) / size;
        let origin = rotate([x, y, 0.]);
        let ray = rotate([x * perspective, y * perspective, 1.]);
        if !pyramid {
            if ray[2].abs() < 0.0001 || (ray[2] < 0. && back == 0.) {
                return blank;
            }
            let t = -origin[2] / ray[2];
            let u = origin[0] + ray[0] * t;
            let v = origin[1] + ray[1] * t;
            if u.abs() > 1. || v.abs() > 1. || t * perspective <= -1. {
                return blank;
            }
            let mut pixel = map([u * 0.5 + 0.5, v * 0.5 + 0.5]);
            if ray[2] < 0. && back == 2. {
                for k in 0..3 {
                    pixel[k] = (back_color[k] * pixel[3] as f32) as u8;
                }
            }
            return shade(
                pixel,
                tint,
                1. - diffuse * (1. - rotate([0., 0., 1.])[2].abs()),
            );
        }
        // The maximum of the five signed plane distances is a conservative
        // step to a square pyramid. Precision bounds both steps and tolerance.
        let dir = unit(ray);
        let bound = (base * 2. + height).max(1.);
        let mut t = -bound;
        let epsilon = 0.05 / precision as f32;
        for _ in 0..precision {
            let [x, y, z] = [0, 1, 2].map(|i| origin[i] + dir[i] * t);
            let v = (y + height * 0.5) / height;
            let side = (x.abs().max(z.abs()) - base * v) / norm;
            let floor = y - height * 0.5;
            let d = side.max(floor);
            if d <= epsilon {
                let (uv, n) = if floor > side {
                    ([x / (2. * base) + 0.5, z / (2. * base) + 0.5], [0., 1., 0.])
                } else {
                    let (u, n) = if x.abs() > z.abs() {
                        (-z * x.signum(), [x.signum(), -slope, 0.])
                    } else {
                        (x * (-z.signum()), [0., -slope, z.signum()])
                    };
                    let width = if tex_mode == 2. { v.max(0.01) } else { 1. };
                    (
                        [
                            0.5 + u / (2. * base * width) * (1. + squeeze * (2. * v - 1.)),
                            v,
                        ],
                        unit(n),
                    )
                };
                let d = dot(n, light).max(0.);
                let diffuse_light = if mode == 1. {
                    d.sqrt()
                } else if mode == 2. {
                    d * d
                } else {
                    d
                };
                return shade(
                    map(uv),
                    tint,
                    (1. - diffuse) + ambient + diffuse * diffuse_light + shine * d.powf(gloss),
                );
            }
            t += d;
            if t > bound {
                break;
            }
        }
        blank
    })
}

pub(crate) mod background;
mod feedback;
pub(crate) mod gpu;
mod grading;
mod hex;
mod kernels;
mod legacy_color;
mod legacy_warp;
mod lighting;
mod matte;
mod motion;
mod panorama;
pub(crate) fn beat(e: &Effect, f: f32, fps: f32) -> f32 {
    legacy_color::beat(e, f, fps)
}
mod generators;
mod ink;
mod optics;
mod solid;

mod patterns;
mod spatial;
pub(crate) mod turbulent;
mod warp;
use exomotion_shared::effect_runtime::{stage, Stage};

fn active(e: &Effect, frame: f32) -> bool {
    let name = fx::key(e);
    if name.starts_with(crate::custom_effects::PREFIX) {
        return e.enabled && e.strength > 0.;
    }
    if !e.enabled || e.strength <= 0. || stage(name) != Some(Stage::Raster) {
        return false;
    }
    let v = |id, d| fx::value(e, id, frame, d);
    match name {
        "polar" => v("amount", 1.) > 0.,
        "turbulentdisplace" => v("strength", 0.25) > 0.,
        "hexagontileshift" => v("strength", 0.1) > 0. || v("maskToLayer", 0.) >= 0.5,
        "hexgrid" => v("alpha", 1.) > 0.,
        "grid" | "stripes" => v("width", 0.5) > 0.,
        "tileshift" | "innerbulge" | "circularripple" | "rgbsplit" => v("strength", 0.1) != 0.,
        "noise" | "blocknoise" => v("amount", 0.25) > 0.,
        "fractalridges" => v("alpha", 1.) > 0.,
        "stretch" => v("stretch", 10.) > 0.,
        "offset" => fx::pair(e, "offset", frame, [0.; 2]) != [0.; 2] || v("feather", 0.) != 0.,
        "smoothedges" => v("strength", 0.02) > 0.,
        "rastertransform" => {
            v("scale", 1.) != 1.
                || v("angle", 0.).rem_euclid(360.) != 0.
                || fx::pair(e, "offset", frame, [0.; 2]) != [0.; 2]
                || v("mask", 0.) > 0.
                || v("alpha", 1.) != 1.
                || v("fill", 0.) > 0.
        }
        "stretchaxis" => v("scale", 1.) != 1.,
        "wavewarp" => v("m2", 4.) != 0.,
        "warpblur" => v("intensity", 0.25) > 0.,
        "motionblur" => v("tune", 1.) > 0.,
        "chromaticzoomblur"
        | "chromaticvortexblur"
        | "boxblur"
        | "gaussianblur"
        | "feather"
        | "innerblur"
        | "directionalblur"
        | "radialblur"
        | "linearstreaks"
        | "zoomstreaks"
        | "lensblur"
        | "vortexblur"
        | "twirl"
        | "bulge"
        | "gradientdisplace"
        | "sharpen"
        | "unsharpmask" => v("strength", 0.15) != 0.,
        "spinblur" | "spinstreaks" => v("angle", 5.) != 0.,
        "hueshift" => v("hue", 0.).rem_euclid(360.) != 0.,
        "exposure" => v("exposure", 0.) != 0. || v("gamma", 1.) != 1. || v("offset", 0.) != 0.,
        "rgbgamma" => ["redGamma", "greenGamma", "blueGamma"]
            .iter()
            .any(|id| v(id, 1.) != 1.),
        "saturationvibrance" => v("saturation", 0.) != 0. || v("vibrance", 1.) != 1.,
        "squeeze" => v("strength", 0.) != 0.,
        "invert" => v("amount", 1.) != 0. || v("invert_alpha", 0.) != 0.,
        "dissolve" | "blockdissolve" => v("amount", 0.75) > 0.,
        _ => true,
    }
}
// Keep raster allocation, padding and dispatch in sync with the contour path.
fn stack(layer: &Layer, frame: f32) -> impl Iterator<Item = &Effect> {
    let outline = turbulent::outline(layer, frame);
    layer.effects.iter().filter(move |e| {
        e.enabled && e.strength > 0. && !outline.is_some_and(|first| std::ptr::eq(*e, first))
    })
}

pub fn needed(layer: &Layer, frame: f32) -> bool {
    !background::needed(layer) && stack(layer, frame).any(|e| active(e, frame))
}

#[derive(Clone, Copy)]
pub struct Grid {
    // Composition size and position of the intermediate's first pixel, in samples.
    pub canvas: egui::Vec2,
    pub origin: egui::Vec2,
    pub unit: f32,
    pub fps: f32,
    pub content: egui::Rect,
}
const FLIP_PROJECTION: &[&str] = &[
    "angle",
    "crop",
    "zdist",
    "solid",
    "solidColor",
    "thickness",
    "enableLight",
    "lightIntensity",
    "spec",
    "lightDir",
    "lightDepth",
];
pub fn padding(
    layer: &Layer,
    frame: f32,
    canvas: egui::Vec2,
    fps: f32,
    size: egui::Vec2,
    unit: f32,
) -> egui::Vec2 {
    let mut pad = egui::Vec2::ZERO;
    for e in stack(layer, frame) {
        let strength = fx::value(e, "strength", frame, 0.15).clamp(0., 2.);
        pad += match fx::key(e) {
            key if key.starts_with(crate::custom_effects::PREFIX) => {
                egui::Vec2::splat(28. * unit.max(0.25))
            }
            "flip"
                if FLIP_PROJECTION
                    .iter()
                    .any(|&k| e.parameters.contains_key(k) || e.keyframes.contains_key(k)) =>
            {
                (solid::flip_margin(e, frame, size, unit, canvas) - pad).max(egui::Vec2::ZERO)
            }
            "videofeedback" => {
                feedback::padding(layer, e, frame, canvas, fps, unit, size * 0.5 + pad)
            }
            "turbulentdisplace" => turbulent::padding(e, frame, size, pad, unit, layer.rotation),
            "blur" | "smear" | "beatglow" | "beatrgbsplit" | "beatblur" | "deepglow"
            | "dropshadow" => legacy_color::padding(e, frame, unit, canvas),
            "shutterblur" => motion::velocity(layer, e, frame, fps, canvas, unit).margin(size),
            "glow" | "outline" | "edgeglow" | "contourlines" | "contourgradient"
            | "electricedges" | "glowscan" => egui::Vec2::splat(ink::padding(e, frame, unit)),
            "bend" if fx::value(e, "amount", frame, 0.) != 0. => {
                egui::Vec2::splat(size.max_elem() * 0.75)
            }
            "curl" => egui::Vec2::splat(size.max_elem() * 0.6),
            "smoothedges" if fx::value(e, "mask", frame, 0.) < 0.5 => {
                egui::Vec2::splat((strength * canvas.min_elem() * 0.3).ceil())
            }
            "rastertransform" if fx::value(e, "mask", frame, 0.) < 0.5 => {
                // Transform accumulated padding too, including earlier blur fringes.
                let half = size * 0.5 + pad;
                let (s, c) = fx::value(e, "angle", frame, 0.).to_radians().sin_cos();
                let projected = (half * c.abs() + egui::vec2(half.y, half.x) * s.abs())
                    * fx::value(e, "scale", frame, 1.);
                let offset = egui::Vec2::from(fx::pair(e, "offset", frame, [0.; 2])).abs() * unit;
                (projected + offset - half).max(egui::Vec2::ZERO)
            }
            "stretchaxis" if fx::value(e, "contentOnly", frame, 0.) < 0.5 => {
                let axis = egui::Vec2::angled(fx::value(e, "angle", frame, 0.).to_radians()).abs();
                axis * (axis.dot(size) * 0.5 * (fx::value(e, "scale", frame, 1.) - 1.).abs())
            }
            "motionblur" => motion::velocity(layer, e, frame, fps, canvas, unit).margin(size),
            "warpblur" => egui::Vec2::splat(
                canvas.min_elem() * 0.1 * fx::value(e, "intensity", frame, 0.25).clamp(0., 2.5),
            ),
            "rgbsplit" => {
                let (sn, cs) = fx::value(e, "angle", frame, 0.).to_radians().sin_cos();
                egui::vec2(cs.abs(), sn.abs())
                    * canvas.min_elem()
                    * 0.1
                    * fx::value(e, "strength", frame, 0.15).abs()
            }
            "stretch" => egui::Vec2::splat(fx::value(e, "stretch", frame, 10.) * unit * 0.5),
            "wavewarp" => egui::Vec2::splat(fx::value(e, "m2", frame, 4.) * unit * 2.),
            "longshadow" | "radialshadow" => egui::Vec2::splat(
                canvas.min_elem() * fx::value(e, "size", frame, 0.15).clamp(0., 1.),
            ),
            "rays" => egui::Vec2::splat(canvas.min_elem() * strength.min(1.)),
            "softglow" => egui::Vec2::splat(canvas.min_elem() * strength * 0.18),
            "boxblur" => canvas * (0.1 * strength),
            "gaussianblur" | "feather" => egui::Vec2::splat(canvas.length() * 0.1 * strength),
            "directionalblur" | "linearstreaks" => {
                let (s, c) = fx::value(e, "angle", frame, 0.).to_radians().sin_cos();
                egui::vec2(c.abs(), s.abs())
                    * canvas.y
                    * strength
                    * if fx::key(e) == "linearstreaks" {
                        1.
                    } else {
                        0.5
                    }
            }
            _ => egui::Vec2::ZERO,
        }
    }
    pad.min(canvas)
}
pub fn process(src: &mut RgbaImage, layer: &Layer, frame: f32, grid: Grid) {
    apply_stack(src, layer, frame, grid, None, 32)
}
pub(crate) fn process_live(
    src: &mut RgbaImage,
    layer: &Layer,
    frame: f32,
    grid: Grid,
    samples: usize,
) {
    apply_stack(src, layer, frame, grid, None, samples.clamp(3, 32))
}

// Only clip pointwise filters and one shutter pass. A subsequent mapping
// or convolution can pull arbitrarily distant texels into the visible area.
pub(crate) fn visible_padding(
    layer: &Layer,
    frame: f32,
    canvas: egui::Vec2,
    unit: f32,
    fps: f32,
    size: egui::Vec2,
) -> Option<egui::Vec2> {
    let mut halo = egui::Vec2::ZERO;
    let mut shutter = false;
    for e in stack(layer, frame).filter(|e| active(e, frame)) {
        match fx::key(e) {
            "brightnesscontrast" | "lightsweep" | "exposure" | "invert" => {}
            "motionblur" if !shutter => {
                let velocity = motion::velocity(layer, e, frame, fps, canvas, unit);
                halo = velocity.margin(size);
                // Keep a conservative inverse-sampling margin. Extreme scale
                // changes and large rotations retain the original full bounds.
                if halo.max_elem() > size.length() * 0.1 {
                    return None;
                }
                halo = egui::Vec2::splat(halo.max_elem() * 3.);
                shutter = true;
            }
            _ => return None,
        }
    }
    Some(halo)
}

pub(crate) fn stationary_shutter(
    layer: &Layer,
    frame: f32,
    canvas: egui::Vec2,
    unit: f32,
    fps: f32,
    size: egui::Vec2,
) -> bool {
    stack(layer, frame).filter(|e| active(e, frame)).all(|e| {
        fx::key(e) == "motionblur"
            && motion::velocity(layer, e, frame, fps, canvas, unit)
                .margin(size)
                .max_elem()
                == 0.
    })
}

fn apply_stack(
    src: &mut RgbaImage,
    layer: &Layer,
    frame: f32,
    grid: Grid,
    back: Option<&RgbaImage>,
    sample_limit: usize,
) {
    for e in stack(layer, frame) {
        if let Some(scene) = back.filter(|_| stage(fx::key(e)) == Some(Stage::Backdrop)) {
            background::filter(src, scene, e, frame, grid);
            continue;
        }
        if !active(e, frame) {
            continue;
        }
        if fx::key(e) == "lightsweep" && e.strength >= 1. {
            ink::sweep(src, e, frame, grid);
            continue;
        }
        let mut next = match fx::key(e) {
            key if key.starts_with(crate::custom_effects::PREFIX) => {
                match crate::custom_effects::lookup_cached(
                    &key[crate::custom_effects::PREFIX.len()..],
                )
                .and_then(|s| {
                    crate::custom_effects::render(
                        &s,
                        src,
                        e,
                        frame,
                        grid.fps,
                        layer.end_sec - layer.start_sec,
                    )
                }) {
                    Ok(image) => image,
                    Err(err) => {
                        crate::custom_effects::report_error(err);
                        continue;
                    }
                }
            }
            "turbulentdisplace" => turbulent::render(src, e, frame, grid, layer.rotation),
            "videofeedback" | "datamosh" => feedback::render(src, layer, e, frame, grid),
            "shutterblur" => legacy_color::shutter(src, layer, e, frame, grid),
            "huesaturation" | "hsl" | "coloradjust" | "duotone" | "levels" | "sepia" | "tint"
            | "retrodither" | "warmglow" | "deepglow" | "dropshadow" | "beatflash" | "beatglow"
            | "beatrgbsplit" | "beatpulse" | "blur" | "smear" | "denoise" | "beatblur" | "crop" => {
                legacy_color::render(src, e, frame, grid)
            }
            "glitch" | "noisedisplace" | "ripple" | "brokenglass" | "beatglitch" | "vhs"
            | "tile" | "puppet" => legacy_warp::render(src, e, frame, grid),
            "scatter3d" | "fracture3d" => solid::render(src, e, frame, grid),

            "pagecurl" | "cube" | "box" | "hollowbox" | "cylinder" | "ellipsoid" | "torus"
            | "ring" | "octahedron" | "hexprism" | "starprism" | "starpolyhedron" | "heart"
            | "cross" | "rasterextrude" | "spherize" | "tunnel" | "triprism" => {
                solid::render(src, e, frame, grid)
            }
            "glow" | "outline" | "innerglow" | "edgeglow" | "contourlines" | "contourgradient"
            | "electricedges" | "glowscan" | "smoothbevel" | "roughenedges" | "halftone"
            | "halftonelines" | "cmykhalftone" | "ascii" | "pixeltiles" | "lightsweep" => {
                ink::render(src, e, frame, grid)
            }
            "ominodiffusion" | "contourstrips" | "ribbon" | "lensflare" | "scanlines" | "star"
            | "dots" | "radialrays" | "lightning" | "energybeam" | "iridescence" | "starfield"
            | "simplestarfield" | "filmgrain" | "grunge" | "turbulence" | "clouds" | "static"
            | "volumetricclouds" => generators::render(src, e, frame, grid),
            "fractalwarp" | "bend" | "curl" => optics::render(src, e, frame, grid),

            "lightglow" | "darkglow" | "softglow" => grading::bloom(src, e, frame, grid),
            "longshadow" | "radialshadow" | "rays" => lighting::cast(src, e, frame, grid),
            "cartoon" => grading::cartoon(src, e, frame, grid),
            "fillbehind" => grading::fill(src, e, frame, grid),
            "motionblur" => {
                let velocity = motion::velocity(layer, e, frame, grid.fps, grid.canvas, grid.unit);
                if velocity.margin(grid.content.size()).max_elem() < 0.01 {
                    continue;
                }
                velocity.integrate(src, grid, sample_limit)
            }
            "tiles" => spatial::tiles(src, e, frame, grid),
            "rastertransform" => spatial::transform(src, e, frame, grid),
            "smoothedges" => spatial::smooth_edges(src, e, frame, grid),
            "voronoicells" => spatial::cells(src, e, frame, grid),
            "offset" | "stretchaxis" => warp::local(src, e, frame, grid),
            "warpblur" => motion::warp(src, e, frame, grid),
            "chromaticzoomblur" | "chromaticvortexblur" => motion::spectral(src, e, frame, grid),
            "hexagontiling" | "hexagontilerotate" | "hexagontileshift" | "hexgrid" => {
                hex::render(src, e, frame, grid)
            }
            "viewer360" | "reorient360" | "vrcombined" => panorama::render(src, e, frame, grid),
            "polar" => warp::polar(src, e, frame, grid),
            "pixelate" | "mirror" | "tileshift" | "tilerotate" | "wavewarp" | "stretch"
            | "circularripple" | "innerbulge" | "rgbsplit" => warp::render(src, e, frame, grid),
            "pyramid" | "flip" => {
                // Legacy projects used different camera, texture and lighting units.
                // Keep those frames intact until a new projection control is supplied.
                let modern: &[&str] = if fx::key(e) == "pyramid" {
                    &[
                        "orient",
                        "rotate",
                        "size",
                        "smooth",
                        "shadingType",
                        "lightIntensity",
                        "spec",
                        "lightDir",
                        "lightDepth",
                        "mirror",
                        "texSqueeze",
                        "texTwirl",
                        "MAX_ITER",
                    ]
                } else {
                    FLIP_PROJECTION
                };
                if modern
                    .iter()
                    .any(|&k| e.parameters.contains_key(k) || e.keyframes.contains_key(k))
                {
                    solid::render(src, e, frame, grid)
                } else {
                    legacy_project(src, e, frame)
                }
            }
            "bumpmap" => bump(src, e, frame),
            _ => {
                if e.strength >= 1. && kernels::in_place(src, e, frame, grid) {
                    continue;
                }
                kernels::render(src, e, frame, grid)
            }
        };
        if e.strength < 1. {
            for (a, b) in src.pixels().zip(next.pixels_mut()) {
                for k in 0..4 {
                    b[k] = (a[k] as f32 + (b[k] as f32 - a[k] as f32) * e.strength).round() as u8;
                }
            }
        }
        *src = next;
    }
}

// Retain the same Arc that the decoder sent to egui. A stable texture ID
// must get new source pixels on every upload, including reverse seeks.
type Sources = std::collections::VecDeque<(TextureId, std::sync::Arc<ColorImage>)>;
fn store() -> egui::Id {
    egui::Id::unique("effect-source-images")
}
pub(crate) fn clear_sources(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Sources>(store()));
}
pub fn forget(ctx: &egui::Context, id: TextureId) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Sources>(store())
            .retain(|(i, _)| *i != id)
    });
}
pub fn remember(ctx: &egui::Context, id: TextureId, image: std::sync::Arc<ColorImage>) {
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Sources>(store());
        cache.retain(|(i, _)| *i != id);
        cache.push_front((id, image));
        // Bound retained source memory as well as entry count. Large frames
        // stay valid for their current pass without evicting unrelated assets.
        let mut budget = 16 * 1024 * 1024usize; // pixels
        cache.retain(|(_, image)| {
            let Some(rest) = budget.checked_sub(image.pixels().len()) else {
                return false;
            };
            budget = rest;
            true
        });
        cache.truncate(8);
    });
}

/// Solid geometry references only the atlas white texel. Reuse one pixel
/// instead of cloning the complete font atlas for each projected shape.
pub(crate) fn solid_texture(mesh: &egui::Mesh) -> Option<std::sync::Arc<ColorImage>> {
    static WHITE: std::sync::OnceLock<std::sync::Arc<ColorImage>> = std::sync::OnceLock::new();
    (mesh.texture_id == TextureId::default()
        && mesh.vertices.iter().all(|v| v.uv == egui::epaint::WHITE_UV))
    .then(|| {
        WHITE
            .get_or_init(|| std::sync::Arc::new(ColorImage::filled([1, 1], egui::Color32::WHITE)))
            .clone()
    })
}

pub fn source(
    ctx: &egui::Context,
    layer: &Layer,
    id: TextureId,
) -> Option<std::sync::Arc<ColorImage>> {
    if id == TextureId::default() {
        return Some(std::sync::Arc::new(ctx.fonts(|f| f.image())));
    }
    if let Some(image) = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Sources>(store())
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, v)| v.clone())
    }) {
        return Some(image);
    }

    let src = if layer.kind == LayerKind::Media {
        layer.source.as_deref()
    } else {
        layer.fill_media_source.as_deref()
    }?;
    let im = crate::inspector::decode_fill_source(src).ok()?;
    let im = if let Some([w, h]) = crate::playback::resolution(ctx) {
        let limit = w.max(h);
        if im.width().max(im.height()) > limit {
            im.thumbnail(limit, limit)
        } else {
            im
        }
    } else {
        im
    }
    .into_rgba8();
    let tex = std::sync::Arc::new(ColorImage::from_rgba_unmultiplied(
        [im.width() as usize, im.height() as usize],
        im.as_raw(),
    ));
    remember(ctx, id, tex.clone());
    Some(tex)
}
