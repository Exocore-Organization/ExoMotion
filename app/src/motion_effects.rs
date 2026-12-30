//! Small CPU effects evaluated identically when scrubbing, rendering and exporting.
use crate::{
    state::{EditorState, Layer},
    theme, widgets,
};
use eframe::egui::{self, Vec2};
use exomotion_shared::effects::EffectParam;
use exomotion_shared::project::{Effect, Interpolation, Keyframe};

pub(crate) fn curve(k: &Keyframe) -> crate::animation::Curve {
    use crate::animation::Curve;
    use crate::state::BorderShadowEasing;
    if k.interpolation == Interpolation::Hold {
        return Curve::Hold;
    }
    k.curve
        .as_ref()
        .and_then(|v| serde::Deserialize::deserialize(v).ok())
        .unwrap_or_else(|| match k.interpolation {
            Interpolation::Bezier => Curve::Cubic([1. / 3., 0., 2. / 3., 1.]),
            _ => Curve::Preset(BorderShadowEasing::Linear),
        })
}
fn ease(k: &Keyframe, t: f32) -> f32 {
    if k.curve.is_some() {
        curve(k).sample(t)
    } else if k.interpolation == Interpolation::Bezier {
        t * t * (3. - 2. * t)
    } else {
        t
    }
}

pub fn key(effect: &Effect) -> &str {
    if effect
        .effect_type
        .starts_with(crate::custom_effects::PREFIX)
    {
        return &effect.effect_type;
    }
    exomotion_shared::effects::resolve_key(&effect.effect_type)
}

pub fn active<'a>(layer: &'a Layer, name: &str) -> Option<&'a Effect> {
    layer
        .effects
        .iter()
        .find(|e| e.enabled && e.strength > 0. && key(e) == name)
}

pub fn value(e: &Effect, id: &str, frame: f32, default: f32) -> f32 {
    sample(e, id, frame, default, |v| {
        v.as_f64()
            .map(|x| x as f32)
            .or_else(|| v.as_bool().map(|b| u8::from(b) as f32))
    })
}

fn sample(
    e: &Effect,
    id: &str,
    frame: f32,
    default: f32,
    read: impl Fn(&serde_json::Value) -> Option<f32>,
) -> f32 {
    let number = |v: &serde_json::Value| read(v).filter(|x| x.is_finite()).unwrap_or(default);
    let base = e.parameters.get(id).map_or(default, &number);
    let Some(keys) = e.keyframes.get(id).filter(|keys| !keys.is_empty()) else {
        return base;
    };
    let next = keys.partition_point(|k| k.frame as f32 <= frame);
    let a = &keys[next.saturating_sub(1)];
    let from = number(&a.value);
    let Some(b) = keys.get(next) else { return from };
    if a.frame >= b.frame || a.interpolation == Interpolation::Hold {
        return from;
    }
    let to = number(&b.value);
    let t = ((frame - a.frame as f32) / (b.frame - a.frame) as f32).clamp(0., 1.);
    let t = ease(a, t);
    from + (to - from) * t
}

/// Sample an SDK numeric array using the same outgoing easing as scalar tracks.
pub(crate) fn component(e: &Effect, id: &str, frame: f32, i: usize, default: f32) -> f32 {
    sample(e, id, frame, default, |v| {
        v.get(i)?.as_f64().map(|n| n as f32)
    })
}

pub fn pair(e: &Effect, id: &str, frame: f32, default: [f32; 2]) -> [f32; 2] {
    [0, 1].map(|i| {
        sample(e, id, frame, default[i], |v| {
            v[i].as_f64().map(|v| v as f32)
        })
    })
}
pub fn wheel(e: &Effect, id: &str, frame: f32, default: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| {
        sample(e, id, frame, default[i], |v| {
            v[i].as_f64().map(|v| v as f32)
        })
    })
}
/// Unit orientation on a shortest arc. XYZ rotation uses separate, unwrapped
/// degree tracks so artists can explicitly animate multiple revolutions.
pub fn orientation(e: &Effect, id: &str, frame: f32) -> [f32; 4] {
    let identity = [0., 0., 0., 1.];
    let normalize = |a: [f32; 4]| {
        let len = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        if len.is_finite() && len > 1e-8 {
            a.map(|x| x / len)
        } else {
            identity
        }
    };
    let read = |v: &serde_json::Value| {
        normalize(std::array::from_fn(|i| {
            v[i].as_f64().unwrap_or(identity[i] as f64) as f32
        }))
    };
    let Some(keys) = e.keyframes.get(id).filter(|k| !k.is_empty()) else {
        return e.parameters.get(id).map_or(identity, read);
    };
    let n = keys.partition_point(|k| k.frame as f32 <= frame);
    let start = &keys[n.saturating_sub(1)];
    let a = read(&start.value);
    let Some(end) = keys.get(n) else { return a };
    if end.frame <= start.frame || start.interpolation == Interpolation::Hold {
        return a;
    }
    let t = ((frame - start.frame as f32) / (end.frame - start.frame) as f32).clamp(0., 1.);
    let t = ease(start, t);
    let mut b = read(&end.value);
    let mut dot = a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    if dot < 0. {
        dot = -dot;
        b = b.map(|x| -x);
    }
    let (l, r) = if dot > 0.9995 {
        (1. - t, t)
    } else {
        let angle = dot.acos();
        (((1. - t) * angle).sin(), (t * angle).sin())
    };
    normalize(std::array::from_fn(|i| a[i] * l + b[i] * r))
}

pub fn tint(e: &Effect, id: &str, frame: f32, default: u32) -> [f32; 4] {
    [1, 2, 3, 0].map(|i| {
        sample(e, id, frame, default.to_be_bytes()[i] as f32 / 255., |v| {
            let s = v.as_str()?.strip_prefix('#')?;
            let mut c = u32::from_str_radix(s, 16).ok()?;
            if s.len() == 6 {
                c |= 0xff000000;
            }
            Some(c.to_be_bytes()[i] as f32 / 255.)
        })
    })
}
pub fn frame(state: &EditorState, layer: &Layer) -> f32 {
    ((state.playhead_sec - layer.start_sec) * state.fps()).max(0.)
}

/// Parameter keys are relative to the layer start, including when the clip
/// has been dragged to a non-frame-aligned position.
pub struct ParameterTime {
    pub frame: i64,
    pub jump: Option<u64>,
}

fn number(
    ui: &mut egui::Ui,
    e: &mut Effect,
    time: &mut ParameterTime,
    id: &str,
    label: &str,
    default: f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let frame = time.frame.max(0) as u64;
    let mut v = value(e, id, frame as f32, default);
    let mut changed = false;
    let has = e
        .keyframes
        .get(id)
        .is_some_and(|ks| ks.iter().any(|k| k.frame == frame));
    ui.horizontal_wrapped(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.), egui::Sense::hover());
        let key = widgets::transport_button(
            ui,
            rect,
            widgets::Icon::Keyframe,
            16.,
            has,
            "Toggle parameter key",
        )
        .clicked();
        ui.label(egui::RichText::new(label).size(11.));
        let step = ((*range.end() - *range.start()) / 300.).clamp(0.001, 1.);
        let edit = ui
            .add(
                egui::DragValue::new(&mut v)
                    .range(range)
                    .speed(step)
                    .max_decimals(3),
            )
            .changed();
        if let Some(keys) = e.keyframes.get(id).filter(|ks| !ks.is_empty()) {
            let previous = keys.iter().rev().find(|k| (k.frame as i64) < time.frame);
            let next = keys.iter().find(|k| (k.frame as i64) > time.frame);
            for (target, back) in [(previous, true), (next, false)] {
                if let Some(k) = target {
                    let label = if back {
                        format!("‹ {}f", k.frame)
                    } else {
                        format!("{}f ›", k.frame)
                    };
                    let button = egui::Button::new(egui::RichText::new(label).size(11.))
                        .min_size(Vec2::new(40., 28.));
                    if ui
                        .add(button)
                        .on_hover_text(if back {
                            "Previous parameter key"
                        } else {
                            "Next parameter key"
                        })
                        .clicked()
                    {
                        time.jump = Some(k.frame);
                    }
                }
            }
        }
        if key || edit {
            edit_number(e, id, frame, v, key);
            changed = true;
        }
    });
    changed
}

pub fn edit_number(e: &mut Effect, id: &str, frame: u64, v: f32, key: bool) {
    edit_value(e, id, frame, v.into(), key)
}
pub fn edit_value(e: &mut Effect, id: &str, frame: u64, v: serde_json::Value, key: bool) {
    let has = e
        .keyframes
        .get(id)
        .is_some_and(|ks| ks.iter().any(|k| k.frame == frame));
    let animated = e.keyframes.get(id).is_some_and(|k| !k.is_empty());
    if key || animated {
        let keys = e.keyframes.entry(id.into()).or_default();
        if key && has {
            keys.retain(|k| k.frame != frame);
            if keys.is_empty() {
                e.parameters.insert(id.into(), v);
                e.keyframes.remove(id);
            }
        } else if let Some(k) = keys.iter_mut().find(|k| k.frame == frame) {
            k.value = v;
        } else {
            keys.push(Keyframe {
                curve: None,
                frame,
                value: v,
                interpolation: Interpolation::Linear,
            });
            keys.sort_by_key(|k| k.frame);
        }
    } else {
        e.parameters.insert(id.into(), v);
    }
}

fn choice(
    ui: &mut egui::Ui,
    e: &mut Effect,
    id: &str,
    title: &str,
    options: &[&str],
    default: usize,
) -> bool {
    let old = e
        .parameters
        .get(id)
        .and_then(|v| v.as_u64())
        .unwrap_or(default as u64) as usize;
    let mut index = old.min(options.len() - 1);
    ui.horizontal_wrapped(|ui| {
        ui.small(title);
        egui::ComboBox::from_id_salt(id)
            .selected_text(options[index])
            .width(77.)
            .show_ui(ui, |ui| {
                for (i, v) in options.iter().enumerate() {
                    ui.selectable_value(&mut index, i, *v);
                }
            });
    });
    if index != old {
        e.parameters.insert(id.into(), index.into());
        true
    } else {
        false
    }
}

pub fn controls(
    ui: &mut egui::Ui,
    e: &mut Effect,
    time: &mut ParameterTime,
    params: &[EffectParam],
) -> bool {
    if let Some(id) = e.effect_type.strip_prefix(crate::custom_effects::PREFIX) {
        let Ok(source) = crate::custom_effects::lookup_cached(id) else {
            ui.colored_label(
                theme::palette().danger,
                "Missing Effect: import its source to restore",
            );
            return false;
        };
        let mut changed = false;
        ui.small("Custom WGSL · GPU");
        for p in &source.manifest.parameters {
            ui.push_id(&p.id, |ui| {
                if p.animatable && matches!(p.kind.as_str(), "float" | "angle" | "percentage") {
                    changed |= number(
                        ui,
                        e,
                        time,
                        &p.id,
                        &p.name,
                        p.default.as_f64().unwrap_or(0.) as f32,
                        p.min..=p.max,
                    );
                } else {
                    let mut v = e.parameters.get(&p.id).unwrap_or(&p.default).clone();
                    let edited = match p.kind.as_str() {
                        "boolean" => {
                            let mut n = v.as_bool().unwrap_or(false);
                            let c = ui.checkbox(&mut n, &p.name).changed();
                            if c {
                                v = n.into()
                            }
                            c
                        }
                        "enum" => {
                            let old = v.clone();
                            egui::ComboBox::from_label(&p.name)
                                .selected_text(
                                    p.options
                                        .get(v.as_u64().unwrap_or(0) as usize)
                                        .cloned()
                                        .unwrap_or_default(),
                                )
                                .show_ui(ui, |ui| {
                                    for (i, o) in p.options.iter().enumerate() {
                                        ui.selectable_value(&mut v, (i as u64).into(), o);
                                    }
                                });
                            old != v
                        }
                        _ if v.is_array() => {
                            let mut c = false;
                            ui.label(&p.name);
                            if let Some(xs) = v.as_array_mut() {
                                for x in xs {
                                    let mut n = x.as_f64().unwrap_or(0.) as f32;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut n)
                                                .range(p.min..=p.max)
                                                .speed(p.step),
                                        )
                                        .changed()
                                    {
                                        *x = n.into();
                                        c = true
                                    }
                                }
                            }
                            c
                        }
                        _ => {
                            let mut n = v.as_f64().unwrap_or(0.) as f32;
                            let c = ui
                                .add(
                                    egui::Slider::new(&mut n, p.min..=p.max)
                                        .text(&p.name)
                                        .step_by(p.step as f64),
                                )
                                .changed();
                            if c {
                                v = if p.kind == "integer" {
                                    (n.round() as i64).into()
                                } else {
                                    n.into()
                                };
                            }
                            c
                        }
                    };
                    if edited && p.check(&v).is_ok() {
                        e.parameters.insert(p.id.clone(), v);
                        changed = true;
                    }
                }
            });
        }
        return changed;
    }
    let mut changed = false;
    let mut slider = |ui: &mut egui::Ui,
                      e: &mut Effect,
                      id: &str,
                      label: &str,
                      d: f32,
                      range: std::ops::RangeInclusive<f32>| {
        ui.push_id(id, |ui| number(ui, e, time, id, label, d, range))
            .inner
    };
    match key(e) {
        "scaleassist" => {
            changed |= choice(ui, e, "axis", "Axis", &["X", "Y", "X,Y", "X,-Y"], 3);
            changed |= slider(ui, e, "scale", "Scale", 1., 0.01..=4.);
            changed |= slider(ui, e, "damp", "Damping", 1., 0.0..=3.);
        }
        _ => {
            let note = if exomotion_shared::effect_runtime::stage(key(e)).is_some() {
                "Live preview and export"
            } else {
                "Settings only · no preview"
            };
            ui.colored_label(theme::palette().effect_text_muted, note);
            for param in params.iter().filter(|p| !p.hidden) {
                changed |= ui
                    .push_id(&param.id, |ui| parameter(ui, e, time, param))
                    .inner;
            }
        }
    }
    changed
}

pub(crate) fn parameter(
    ui: &mut egui::Ui,
    e: &mut Effect,
    time: &mut ParameterTime,
    p: &EffectParam,
) -> bool {
    if let Some((name, visible)) = &p.show_when {
        if let Some(v) = e
            .parameters
            .get(name)
            .and_then(|v| v.as_i64().or_else(|| v.as_bool().map(i64::from)))
        {
            if !visible.contains(&v) {
                return false;
            }
        }
    }
    let mut current = e.parameters.get(&p.id).unwrap_or(&p.default).clone();
    let changed = match p.kind.as_str() {
        "float" | "angle" => {
            return number(
                ui,
                e,
                time,
                &p.id,
                &p.label,
                p.default.as_f64().unwrap_or_default() as f32,
                p.min..=p.max,
            )
        }
        "choice" if !p.options.is_empty() => {
            let options: Vec<_> = p.options.iter().map(String::as_str).collect();
            return choice(
                ui,
                e,
                &p.id,
                &p.label,
                &options,
                p.default.as_u64().unwrap_or(0) as usize,
            );
        }
        "switch" => {
            let mut on = current
                .as_bool()
                .unwrap_or_else(|| current.as_f64().unwrap_or_default() != 0.);
            let edited = ui.checkbox(&mut on, &p.label).changed();
            current = on.into();
            edited
        }
        "color" => {
            let Some(hex) = current.as_str().and_then(|v| v.strip_prefix('#')) else {
                return false;
            };
            let Ok(mut argb) = u32::from_str_radix(hex, 16) else {
                return false;
            };
            if hex.len() == 6 {
                argb |= 0xff000000;
            }
            let [a, r, g, b] = argb.to_be_bytes();
            let mut rgba = [r, g, b, a];
            let edited = ui
                .horizontal_wrapped(|ui| {
                    ui.small(&p.label);
                    ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed()
                })
                .inner;
            let [r, g, b, a] = rgba;
            current = format!("#{a:02x}{r:02x}{g:02x}{b:02x}").into();
            edited
        }
        "text" => {
            ui.small(&p.label);
            let mut text = current.as_str().unwrap_or_default().to_owned();
            let edited = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()))
                .changed();
            current = text.into();
            edited
        }
        "point" | "wheel" | "xyz" | "quaternion" => {
            let Some(values) = current.as_array_mut() else {
                return false;
            };
            let mut edited = false;
            ui.horizontal_wrapped(|ui| {
                ui.small(&p.label);
                for component in values {
                    let mut v = component.as_f64().unwrap_or_default();
                    if ui
                        .add(egui::DragValue::new(&mut v).speed(p.step.max(0.001)))
                        .changed()
                    {
                        *component = v.into();
                        edited = true;
                    }
                }
            });
            edited
        }
        _ => false,
    };
    if changed {
        e.parameters.insert(p.id.clone(), current);
    }
    changed
}

#[cfg(test)]
pub(crate) fn is_color(key: &str) -> bool {
    matches!(
        key,
        "brightnesscontrast"
            | "exposure"
            | "invert"
            | "saturationvibrance"
            | "hueshift"
            | "posterize"
    )
}

// Apply the bundled color equations in straight sRGB before layer opacity.
// Keep the layer's original fill intact for edits, reordering and undo.
#[cfg(test)]
pub fn fill(layer: &Layer, frame: f32) -> [u8; 4] {
    if layer.fill_mode != crate::state::FillMode::Solid
        || !matches!(
            layer.kind,
            crate::state::LayerKind::Shape | crate::state::LayerKind::Text
        )
    {
        return layer.color;
    }
    let mut rgba = layer.color.map(|v| v as f32 / 255.);
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && is_color(key(e)))
    {
        let [r, g, b, alpha] = rgba;
        let rgb = [r, g, b];
        let mut a = alpha;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let get = |id, d| value(e, id, frame, d);
        let next = match key(e) {
            "brightnesscontrast" => {
                let contrast = get("contrast", 0.3);
                let brightness = get("brightness", 0.1);
                let keep = get("style", 0.) > 0.5;
                rgb.map(|v| v + brightness + contrast * ((if keep { luma } else { v }) - 0.5))
            }
            "exposure" => {
                let gamma = get("gamma", 1.).max(0.001);
                let offset = get("offset", 0.);
                let gain = get("exposure", 0.).exp2();
                rgb.map(|v| (v + offset).max(0.).powf(1. / gamma) * gain)
            }
            "invert" => {
                let amount = get("amount", 1.);
                if get("invert_alpha", 0.) == 1. {
                    a = 1. - alpha;
                }
                std::array::from_fn(|i| {
                    rgb[i] + (1. - 2. * rgb[i]) * amount * get(["red", "green", "blue"][i], 1.)
                })
            }
            "saturationvibrance" | "hueshift" => {
                let u = -0.14713 * r - 0.28886 * g + 0.436 * b;
                let v = 0.615 * r - 0.51499 * g - 0.10001 * b;
                if key(e) == "hueshift" {
                    let (sin, cos) = (-get("hue", 0.)).to_radians().sin_cos();
                    let (u, v) = (u * cos - v * sin, u * sin + v * cos);
                    [
                        luma + 1.13983 * v,
                        luma - 0.39465 * u - 0.5806 * v,
                        luma + 2.03211 * u,
                    ]
                } else {
                    let gain = 1.
                        + (get("vibrance", 1.) - 1.).clamp(-1., 1.)
                            * (1. - 2.52 * u.hypot(v)).max(0.);
                    let sat = (get("saturation", 0.) + 1.).max(0.);
                    rgb.map(|c| luma + (c - luma) * gain * sat)
                }
            }
            "posterize" => {
                let style = get("style", 0.) > 0.5;
                let n = get("levels", 10.);
                let offset = get("offset", 0.) + if style { 0.0075 * n + 0.057 } else { 0. };
                if style && n <= 0. {
                    [0.; 3]
                } else {
                    let n = if style { n } else { n.max(1.) };
                    rgb.map(|v| ((v * n + offset).floor() - offset) / n)
                }
            }
            _ => continue,
        };
        let target = [next[0], next[1], next[2], a];
        for i in 0..4 {
            rgba[i] += (target[i].clamp(0., 1.) - rgba[i]) * e.strength.clamp(0., 1.);
        }
    }
    rgba.map(|v| (v * 255.).round() as u8)
}

pub fn stretch(e: &Effect, frame: f32) -> [f32; 2] {
    let a = value(e, "scale", frame, 1.).clamp(0.01, 1000.);
    let damping = value(e, "damp", frame, 1.).clamp(0., 10.);
    let axes = match value(e, "axis", frame, 3.) as i32 {
        0 => [a, 1.],
        1 => [1., a],
        2 => [a, a],
        _ => [a, 1. / (1. + (a - 1.) * damping).max(0.01)],
    };
    axes.map(|v| 1. + (v - 1.) * e.strength.clamp(0., 1.))
}

pub fn inheritance(l: &Layer, frame: f32, lock: bool) -> [f32; 3] {
    let mut result = [1., if lock { 0. } else { 1. }, 1.];
    if let Some(e) = active(l, "parenthelper") {
        let mix = e.strength.clamp(0., 1.);
        for (i, mode, weight) in [
            (1, "rotateMode", "rotateWeight"),
            (2, "scaleMode", "scaleWeight"),
        ] {
            if i == 1 && lock {
                continue;
            }
            let weight = match value(e, mode, frame, 0.) as i32 {
                1 => 0.,
                2 => value(e, weight, frame, 1.).clamp(-10., 10.),
                _ => 1.,
            };
            result[i] += mix * (weight - 1.);
        }
        if value(e, "followPosition", frame, 1.) < 0.5 {
            result[0] -= mix;
        }
    }
    result
}

pub(crate) mod particles;

pub(crate) fn noise(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b) ^ seed;
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    ((h ^ (h >> 16)) >> 8) as f32 / 16777216.
}

fn count(text: &str, scale: f64, offset: f64) -> String {
    let mut out = String::new();
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if !c.is_ascii_digit() && !(c == '-' && it.peek().is_some_and(char::is_ascii_digit)) {
            out.push(c);
            continue;
        }
        let mut n = c.to_string();
        while it.peek().is_some_and(char::is_ascii_digit) {
            n.push(it.next().unwrap());
        }
        let mut decimals = 0;
        if it.peek() == Some(&'.') && it.clone().nth(1).is_some_and(|c| c.is_ascii_digit()) {
            n.push(it.next().unwrap());
            while it.peek().is_some_and(char::is_ascii_digit) {
                n.push(it.next().unwrap());
                decimals += 1;
            }
        }
        let x = n.parse::<f64>().unwrap_or(0.) * scale + offset;
        if x.is_finite() {
            out.push_str(&format!("{x:.decimals$}"));
        } else {
            out.push_str(&n);
        }
    }
    out
}

/// Freeze visual sampling only. Timeline boundaries, audio, timecode and the
/// quantizer's own animation continue to use the unsnapped playhead.
pub(crate) fn visual_time(layer: &Layer, time: f32, fps: f32) -> f32 {
    if time <= layer.start_sec {
        return time;
    }
    let original = time - layer.start_sec;
    let mut local = original;
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && key(e) == "timequant")
    {
        let rate = value(e, "stepsPerSecond", (time - layer.start_sec) * fps, 5.).clamp(1., 120.);
        if rate >= fps {
            continue;
        }
        let held = (local.mul_add(rate, 1e-5).floor() / rate).min(local);
        local += (held - local) * e.strength.min(1.);
    }
    if local == original {
        time
    } else {
        layer.start_sec + local
    }
}

pub(crate) fn animated(layer: &Layer, time: f32, fps: f32, canvas: Vec2) -> Option<Layer> {
    use exomotion_shared::effect_runtime::{stage, Stage};
    let t = (time - layer.start_sec).max(0.);
    let f = t * fps;
    let mut result = None;
    for e in layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0.)
    {
        let key = key(e);
        if !matches!(
            stage(key),
            Some(Stage::Text | Stage::Opacity | Stage::Transform | Stage::Stroke)
        ) {
            continue;
        }
        if matches!(
            key,
            "facetrack"
                | "stabilizer"
                | "textspacing"
                | "textpath"
                | "fontweight"
                | "textblips"
                | "texttransform"
                | "textshake"
                | "movealongpath"
                | "stroketaper"
        ) {
            continue;
        }
        if stage(key) == Some(Stage::Text) && layer.kind != crate::state::LayerKind::Text {
            continue;
        }
        let l = result.get_or_insert_with(|| layer.clone());
        let gain = e.strength.clamp(0., 1.);
        let v = |id, d| value(e, id, f, d);
        let phase = t * v("freq", 2.) + v("phase", 0.);
        let wave = |cycle: f32| {
            if v("type", 0.) >= 0.5 {
                1. - 4. * ((cycle + 0.25).rem_euclid(1.) - 0.5).abs()
            } else {
                (cycle * std::f32::consts::TAU).sin()
            }
        };
        let osc = |a: f32, b: f32| a + (b - a) * (wave(phase) + 1.) * 0.5;
        let mut opacity = 1.;
        match key {
            "fade" => {
                let ramp = |x: f32, d: f32| if d <= 0. { 1. } else { (x / d).clamp(0., 1.) };
                let a = ramp(t, v("fadeIn", 0.5));
                let b = ramp(l.end_sec - time, v("fadeOut", 0.5));
                opacity = if v("style", 1.) == 0. {
                    a * b
                } else {
                    a.min(b)
                };
            }
            "blink" => opacity = if phase.fract() < 0.5 { 1. } else { 0. },
            "pulseopacity" => opacity = 1. - v("strength", 1.) * osc(0., 1.),
            "flicker" => {
                let tick = if v("basis", 0.) > 0. {
                    Vec2::from(l.position).length()
                } else {
                    t
                };
                opacity = 1.
                    - noise(
                        (tick * v("freq", 7.)).floor() as i32,
                        0,
                        v("seed", 0.).to_bits(),
                    ) * v("mag", 0.75);
            }
            "spin" | "swing" | "pulsesize" | "oscillate" | "randomdisplace" | "randomjitter"
            | "autoshake" => {
                let mut pose = PoseDelta::default();
                pose.add(e, t, fps, canvas);
                l.rotation += pose.rotation;
                l.position = (Vec2::from(l.position) + Vec2::from(pose.position)).into();
                l.scale = [l.scale[0] * pose.scale[0], l.scale[1] * pose.scale[1]];
                l.z += pose.z;
            }
            "beatzoom" | "beatshake" | "beatrotate" => {
                let pulse = crate::pixel_effects::beat(e, f, fps) * gain;
                let tick = ((t - v("offset", 0.)) * v("bpm", 120.) / 60.).floor() as i32;
                match key {
                    "beatzoom" => l.scale = l.scale.map(|x| x * (1. + v("strength", 0.15) * pulse)),
                    "beatrotate" => {
                        let sign = if v("alternate", 1.) > 0.5 && tick % 2 != 0 {
                            -1.
                        } else {
                            1.
                        };
                        let angle = v("strength", 6.) * pulse * sign;
                        l.rotation += angle;
                        if v("cover", 1.) > 0.5 {
                            let (s, c) = angle.to_radians().sin_cos();
                            let aspect = (canvas.x * l.scale[0]).abs()
                                / (canvas.y * l.scale[1]).abs().max(0.1);
                            let factor =
                                c.abs() + s.abs() * aspect.max(1. / aspect.max(0.001)).min(20.);
                            l.scale = l.scale.map(|x| x * factor);
                        }
                    }
                    _ => {
                        let phase = t * v("frequency", 14.) * std::f32::consts::TAU;
                        let delta = Vec2::new(phase.cos(), (phase * 1.375).sin())
                            * pulse
                            * v("strength", 0.04);
                        l.position = (Vec2::from(l.position) + delta).into();
                    }
                }
            }
            "strokecolor" => {
                let c = tint(e, "color", f, 0xff2d1ef6);
                let recolor = |rgba: &mut [u8; 4]| {
                    for (v, t) in rgba.iter_mut().zip(c) {
                        *v = (*v as f32 * (1. - gain) + 255. * t * gain).round() as u8;
                    }
                };
                recolor(&mut l.stroke_color);
                if l.kind == crate::state::LayerKind::Drawing {
                    recolor(&mut l.color);
                    for stroke in &mut l.strokes {
                        recolor(&mut stroke.color);
                    }
                }
            }
            "drawingprogress" => {
                let start = v("start", 0.) * gain;
                let end = 1. - gain * (1. - v("end", 1.));
                l.stroke_start = 100. * start;
                l.stroke_end = 100. * end;
                let length =
                    |a: [f32; 2], b: [f32; 2]| ((Vec2::from(b) - Vec2::from(a)) * canvas).length();
                let path_length = |s: &crate::state::LayerStroke| {
                    s.points.windows(2).map(|w| length(w[0], w[1])).sum::<f32>()
                };
                let total = l.strokes.iter().map(path_length).sum::<f32>();
                let mut offset = 0.;
                let each = v("style", 1.) == 0.;
                for stroke in &mut l.strokes {
                    let extent = if each {
                        offset = 0.;
                        path_length(stroke)
                    } else {
                        total
                    };
                    let (a, b) = (start * extent, end * extent);
                    let mut out = Vec::new();
                    for segment in stroke.points.windows(2) {
                        let (p, q) = (Vec2::from(segment[0]), Vec2::from(segment[1]));
                        let len = length(segment[0], segment[1]);
                        if len > 0. && a < b && offset + len > a && offset < b {
                            let at = |distance: f32| {
                                <[f32; 2]>::from(
                                    p + (q - p) * ((distance - offset) / len).clamp(0., 1.),
                                )
                            };
                            if out.is_empty() {
                                out.push(at(a));
                            }
                            out.push(at(b));
                        }
                        offset += len;
                    }
                    if stroke.points.len() > 1 || offset < a || offset >= b {
                        stroke.points = out;
                    }
                }
            }
            "countupdown" => l.text = count(&l.text, v("scale", 1.) as f64, v("offset", 0.) as f64),
            "timecode" => {
                let seconds = if v("rel", 0.) >= 0.5 { t } else { time };
                let frames = (seconds * fps).round() as u64;
                let rate = fps.round().max(1.) as u64;
                let s = frames / rate;
                l.text = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
                if v("frames", 1.) >= 0.5 {
                    l.text.push_str(&format!(":{:02}", frames % rate));
                }
            }
            "textprogress" | "textrandomizer" => {
                let n = l.text.chars().count() as f32;
                let start = (v("start", 0.) * n).round() as usize;
                let end = (v("end", 1.) * n).round() as usize;
                if key == "textprogress" {
                    let mut text: String = l
                        .text
                        .chars()
                        .skip(start)
                        .take(end.saturating_sub(start))
                        .collect();
                    if v("blink", 0.) < 0.5 || t.fract() < 0.5 {
                        text.push_str(
                            ["", "_", "█", "▌", "▁", "▏", "▕", "▯", "▎"]
                                .get(v("cursor", 0.) as usize)
                                .unwrap_or(&""),
                        );
                    }
                    l.text = text;
                } else {
                    let set=match v("charset",0.) as usize{
                        0=>"ABCDEFGHIJKLMNOPQRSTUVWXYZ",1=>"abcdefghijklmnopqrstuvwxyz",
                        2=>"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz",3=>"0123456789",
                        4=>"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz",
                        5=>l.text.as_str(),6=>"*",7=>"•",8=>"_",9=>" ",10=>"♦",11=>"-",
                        12=>"!@#$%^&*?~",13=>"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*?~",
                        _=>"∞∑∏πθδφβεΔЖ☀★☁✦∂▨╬░",
                    }.chars().collect::<Vec<_>>();
                    let seed = v("seed", 0.).to_bits();
                    let step = (v("evo", 0.) * 100.).floor() as i32;
                    let amount = v("amount", 0.);
                    let preserve = v("preserveSpace", 1.) > 0.;
                    l.text = l
                        .text
                        .chars()
                        .enumerate()
                        .map(|(i, c)| {
                            if !(start..end).contains(&i)
                                || (preserve && c.is_whitespace())
                                || noise(i as i32, step, seed) >= amount
                            {
                                return c;
                            }
                            set[(noise(i as i32, step, seed ^ 0x51f3) * set.len() as f32) as usize]
                        })
                        .collect();
                }
            }
            _ => {}
        }
        l.opacity *= 1. - (1. - opacity.clamp(0., 1.)) * gain;
    }
    result
}

/// Keep legacy instances on disk even when no executable operation exists.
pub(crate) fn project_problem(s: &EditorState, key: &str) -> Option<&'static str> {
    let selected = s.selected();
    if let Some(reason) = problem(selected, key) {
        return Some(reason);
    }
    if key == "fontweight" && !crate::text_tool::supports_font_weight(s, selected?) {
        return Some("Choose Lora Variable or import a font with a weight axis");
    }
    if matches!(key, "movealongpath" | "repeatalongpath" | "morphpath") {
        fn below<'a>(layers: &'a [Layer], id: &str) -> Option<&'a Layer> {
            if let Some(i) = layers.iter().position(|layer| layer.id == id) {
                layers.get(i + 1)
            } else {
                layers
                    .iter()
                    .filter(|l| !l.children.is_empty())
                    .find_map(|l| below(&l.children, id))
            }
        }
        if !below(&s.layers, &selected?.id).is_some_and(|l| {
            use crate::state::LayerKind::*;
            match l.kind {
                Drawing => l.strokes.iter().any(|stroke| stroke.points.len() >= 2),
                Camera | Group | Null => false,
                _ if key == "morphpath" => l.kind == Shape,
                _ => !crate::audio::is_audio(l),
            }
        }) {
            return Some(if key == "morphpath" {
                "Place a shape or drawing directly below this layer"
            } else {
                "Place a shape, drawing or visual guide directly below this layer"
            });
        }
    }
    None
}

pub(crate) fn problem(layer: Option<&Layer>, key: &str) -> Option<&'static str> {
    use crate::state::LayerKind;
    use exomotion_shared::effect_runtime::{stage, Stage};
    let Some(op) = stage(key) else {
        return Some("Unavailable · no native renderer for this effect");
    };
    let Some(l) = layer else {
        return Some("Select a layer to use this effect");
    };
    if l.model.is_some() && matches!(op, Stage::Text | Stage::Geometry | Stage::Stroke) {
        return Some("Requires editable text, shape paths or strokes instead of a rendered model");
    }
    // A null has no pixels but its pose still drives attached layers.
    if l.kind == LayerKind::Null && (op == Stage::Rig || controller_motion(key)) {
        return None;
    }
    if l.is_group
        || matches!(
            l.kind,
            LayerKind::Null | LayerKind::Camera | LayerKind::Group
        )
        || crate::audio::is_audio(l)
    {
        return Some("Choose a visual layer inside the composition");
    }
    match op {
        Stage::Transform
            if matches!(key, "stabilizer" | "facetrack")
                && (l.kind != LayerKind::Media || l.shape != "Video") =>
        {
            Some("Requires a video clip with a source timeline")
        }
        Stage::Stroke
            if !(l.kind == LayerKind::Shape && l.stroke_enabled
                || l.kind == LayerKind::Drawing && !l.strokes.is_empty()) =>
        {
            Some("Requires a stroked shape or drawing")
        }
        Stage::Instance if l.kind == LayerKind::Drawing => {
            Some("Repeat supports shapes, text, images and video")
        }
        Stage::Text if l.kind != LayerKind::Text => Some("Requires a text layer"),
        Stage::Geometry if l.kind != LayerKind::Shape => Some("Requires a shape layer"),
        Stage::Raster
            if matches!(key, "viewer360" | "reorient360" | "vrcombined")
                && l.kind != LayerKind::Media =>
        {
            Some("Choose a 360° panorama image or video")
        }
        Stage::Raster
            if matches!(
                key,
                "exposure" | "temperature" | "streakstrips" | "colorwheels"
            ) && l.kind != LayerKind::Media =>
        {
            Some("Requires an image or video layer")
        }
        _ => None,
    }
}

pub(crate) fn controller_motion(key: &str) -> bool {
    matches!(
        key,
        "spin"
            | "swing"
            | "pulsesize"
            | "oscillate"
            | "randomdisplace"
            | "randomjitter"
            | "autoshake"
    )
}

pub(crate) struct PoseDelta {
    pub rotation: f32,
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub z: f32,
}
impl Default for PoseDelta {
    fn default() -> Self {
        Self {
            rotation: 0.,
            position: [0.; 2],
            scale: [1.; 2],
            z: 0.,
        }
    }
}
impl PoseDelta {
    pub fn add(&mut self, e: &Effect, t: f32, fps: f32, canvas: Vec2) {
        let pose = self;
        let gain = e.strength.clamp(0., 1.);
        let v = |id, d| value(e, id, t * fps, d);
        let phase = t * v("freq", 2.) + v("phase", 0.);
        let wave = |cycle: f32| {
            if v("type", 0.) >= 0.5 {
                1. - 4. * ((cycle + 0.25).rem_euclid(1.) - 0.5).abs()
            } else {
                (cycle * std::f32::consts::TAU).sin()
            }
        };
        let osc = |a: f32, b: f32| a + (b - a) * (wave(phase) + 1.) * 0.5;
        match key(e) {
            "randomdisplace" | "autoshake" | "randomjitter" => {
                let seed = v("seed", 0.).to_bits();
                let angle = Vec2::angled(v("angle", 45.).to_radians());
                let jitter = key(e) == "randomjitter";
                let wander = key(e) == "randomdisplace";
                let mag = v("mag", if jitter { 25. } else { 50. }) * gain;
                let tick = if wander { t * v("speed", 1.) } else { phase } + v("evolution", 0.);
                let sample = |clock: f32, channel: i32, smooth: bool| {
                    let step = clock.floor() as i32;
                    let rand = |i| 2. * noise(i, channel, seed) - 1.;
                    let a = rand(step);
                    if !smooth {
                        return a;
                    }
                    let x = clock.rem_euclid(1.);
                    a + (rand(step.saturating_add(1)) - a) * x * x * (3. - 2. * x)
                };
                let delta = if wander {
                    // The second octave adds detail without raising the displacement limit.
                    let scatter = v("scatter", 0.5);
                    let component =
                        |c| sample(tick, c, true) + scatter * sample(tick * 2.7, c + 2, true);
                    Vec2::new(component(0), component(1)) / (1. + scatter)
                } else {
                    let smooth = !jitter && v("pattern", 1.) > 0.;
                    let depth = if jitter {
                        v("zjitter", 0.)
                    } else {
                        v("zshake", 0.)
                    };
                    pose.z += sample(tick, 3, smooth) * gain * depth;
                    let slack = v("slack", if jitter { 0. } else { 0.25 });
                    angle * sample(tick, 1, smooth)
                        + angle.rot90() * slack * sample(tick, 2, smooth)
                };
                pose.position = (Vec2::from(pose.position)
                    + delta / delta.length().max(1.) * mag / canvas.max(Vec2::splat(1.)))
                .into();
            }
            "spin" => pose.rotation += t * v("rpm", 60.) * 6. * gain,
            "swing" => pose.rotation += osc(v("a1", -30.), v("a2", 30.)) * gain,
            "pulsesize" => {
                let scale = 1. + (osc(v("minsize", 0.9), v("maxsize", 1.1)) - 1.) * gain;
                pose.scale = pose.scale.map(|x| x * scale);
            }
            "oscillate" => {
                let a = Vec2::angled(v("angle", 45.).to_radians());
                let mag = v("mag", 25.) * gain;
                let delta = match v("direction", 0.) as i32 {
                    1 => {
                        pose.z += mag * wave(phase);
                        Vec2::ZERO
                    }
                    2 => a * wave(phase) + a.rot90() * wave(phase + 0.25),
                    _ => a * wave(phase),
                };
                pose.position =
                    (Vec2::from(pose.position) + delta * mag / canvas.max(Vec2::splat(1.))).into();
            }
            _ => {}
        }
    }
}
