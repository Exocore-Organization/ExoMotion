//! Fixed effect header with independently scrolling controls, in both workspace layouts.
use super::*;
use crate::{custom_effects as sdk, motion_effects as fx};
use exomotion_shared::{effects::EffectParam, project::Interpolation};

#[cfg(test)]
mod selectors;

#[derive(Default)]
pub(crate) struct Selection {
    pub(crate) effect: String,
    pub(crate) param: String,
    graph: bool,
    hint_until: f64,
}

const ORIENTATION: [&str; 3] = ["orientX", "orientY", "orientZ"];
const ROTATION: [&str; 3] = ["rotX", "rotY", "rotZ"];

fn section_title(s: &str) -> &str {
    match s {
        "light" => "Light Source",
        "texture" => "Texture Mapping",
        "ray" => "Ray Marching",
        "colorblend" => "Color Blend",
        "advanced" => "Advanced",
        "back" => "Back",
        "palette" => "Palette",
        "transform" => "Transform",
        "range" => "Range",
        "roughness" => "Roughness",
        "randomization" => "Randomization",
        "easing" => "Easing",
        "random" => "Random",
        "visual" => "Visual",
        _ => s,
    }
}

fn parameters(params: &[EffectParam], e: &Effect, frame: f32) -> Vec<EffectParam> {
    let pyramid = fx::key(e) == "pyramid";
    let mut list = vec![];
    for p in params
        .iter()
        .filter(|p| !p.hidden && exomotion_shared::effect_runtime::accepts(fx::key(e), &p.id))
    {
        if let Some((id, values)) = &p.show_when {
            if (e.parameters.contains_key(id) || e.keyframes.contains_key(id))
                && !values.contains(&(fx::value(e, id, frame, 0.) as i64))
            {
                continue;
            }
        }
        if fx::key(e) == "flip" && p.id == "backColor" && fx::value(e, "solid", frame, 0.) >= 0.5 {
            continue;
        }
        if pyramid && p.id == "rotX" {
            // The quaternion and XYZ editors come from the descriptor. This
            // independent offset is retained for the existing canvas gesture.
            let mut orientation = p.clone();
            orientation.id = "orientX".into();
            orientation.label = "Swipe offset".into();
            orientation.default = 0.into();
            list.push(orientation);
        } else {
            list.push(p.clone());
        }
    }
    list
}

// SDK manifests are data-only: keep their IDs, declared ranges and storage
// types intact, while sharing the existing native inspector widgets.
fn custom_parameters(m: &sdk::Manifest) -> Vec<EffectParam> {
    m.parameters
        .iter()
        .map(|p| EffectParam {
            id: p.id.clone(),
            label: p.name.clone(),
            kind: match p.kind.as_str() {
                "boolean" => "switch",
                "enum" => "choice",
                "percentage" => "float",
                "vector2" | "vector3" | "vector4" | "canvas_point" | "color" => "sdk_array",
                other => other,
            }
            .into(),
            default: p.default.clone(),
            min: if p.kind == "integer" {
                p.min.ceil()
            } else {
                p.min
            },
            max: if p.kind == "integer" {
                p.max.floor()
            } else {
                p.max
            },
            step: if p.kind == "integer" {
                p.step.round().max(1.)
            } else {
                p.step
            },
            percent: false,
            hidden: false,
            options: p.options.clone(),
            pixels: false,
            unit: p.unit.clone(),
            layer_time: false,
            after: None,
            legacy_default: None,
            palette: false,
            slow: 0,
            section: None,
            header: false,
            slider: None,
            drag: p.step.max(0.0001),
            show_when: None,
        })
        .collect()
}
fn sdk_param<'a>(m: Option<&'a sdk::Manifest>, id: &str) -> Option<&'a sdk::Parameter> {
    m.and_then(|m| m.parameters.iter().find(|p| p.id == id))
}
fn animatable(m: Option<&sdk::Manifest>, id: &str) -> bool {
    m.is_none() || sdk_param(m, id).is_some_and(|p| p.animatable)
}
fn sampled_custom(e: &Effect, p: &sdk::Parameter, f: f32) -> serde_json::Value {
    if let Some(defaults) = p.default.as_array() {
        return serde_json::json!(defaults
            .iter()
            .enumerate()
            .map(|(i, d)| {
                fx::component(e, &p.id, f, i, d.as_f64().unwrap_or(0.) as f32).clamp(p.min, p.max)
            })
            .collect::<Vec<_>>());
    }
    let d = p
        .default
        .as_f64()
        .map(|v| v as f32)
        .or_else(|| p.default.as_bool().map(|b| u8::from(b) as f32))
        .unwrap_or(0.);
    let v = fx::value(e, &p.id, f, d);
    match p.kind.as_str() {
        "boolean" => (v >= 0.5).into(),
        "enum" => (v
            .round()
            .clamp(0., p.options.len().saturating_sub(1) as f32) as u64)
            .into(),
        "integer" => (v.round().clamp(p.min.ceil(), p.max.floor()) as i64).into(),
        _ => v.clamp(p.min, p.max).into(),
    }
}
fn edit_custom(
    e: &mut Effect,
    p: &sdk::Parameter,
    frame: u64,
    value: serde_json::Value,
    key: bool,
) -> bool {
    if p.check(&value).is_err() || (key && !p.animatable) {
        return false;
    }
    if p.animatable {
        fx::edit_value(e, &p.id, frame, value, key);
    } else {
        // A fixed SDK parameter never creates a key. Preserve preexisting
        // incompatible project tracks rather than silently deleting them.
        e.parameters.insert(p.id.clone(), value);
    }
    true
}

fn arrow(ui: &egui::Ui, r: Rect, open: bool) {
    let v = |x, y| r.center() + Vec2::new(x, y);
    let points = if open {
        vec![v(-6., -3.), v(6., -3.), v(0., 5.)]
    } else {
        vec![v(-3., -6.), v(-3., 6.), v(5., 0.)]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        theme::palette().text,
        Stroke::NONE,
    ));
}
fn note(ui: &mut egui::Ui, text: &str) {
    let p = theme::palette();
    let galley = ui.painter().layout(
        text.into(),
        theme::font_regular(11.),
        p.text_muted,
        (ui.available_width() - 34.).max(42.),
    );
    let (r, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), galley.size().y + 16.),
        Sense::hover(),
    );
    let center = r.min + Vec2::splat(14.);
    ui.painter()
        .circle_stroke(center, 8., Stroke::new(1., p.text));
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        "i",
        theme::font_medium(12.),
        p.text,
    );
    ui.painter()
        .galley(r.min + Vec2::new(28., 7.), galley, p.text_muted);
}

fn numeric(
    ui: &mut egui::Ui,
    e: &mut Effect,
    param: &EffectParam,
    sel: &mut Selection,
    time: &mut fx::ParameterTime,
    custom: Option<&sdk::Parameter>,
) -> bool {
    let p = theme::palette();
    let axes = match param.id.as_str() {
        "orientX" if custom.is_none() => Some((ORIENTATION, ["α", "β", "γ"])),
        "rotX" if fx::key(e) == "pyramid" => Some((ROTATION, ["X", "Y", "Z"])),
        _ => None,
    };
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.), Sense::hover());
    let r = r.shrink2(Vec2::new(3., 5.));
    let mut name = r;
    name.max.x = r.left() + (r.width() * 0.28).clamp(50., 82.);
    let mut field = r;
    field.min.x = r.right()
        - if axes.is_some() {
            (r.width() * 0.41).min(111.)
        } else {
            (r.width() * 0.23).clamp(46., 67.)
        };
    let track = Rect::from_min_max(
        name.right_top() + Vec2::X * 4.,
        field.left_bottom() - Vec2::X * 4.,
    );
    let active =
        sel.param == param.id || axes.is_some_and(|(ids, _)| ids.contains(&sel.param.as_str()));
    let id = ui.make_persistent_id(&param.id);
    let label = ui.interact(name, id.with("name"), Sense::click());
    if label.clicked() {
        sel.param = param.id.clone();
        if axes.is_some() {
            sel.hint_until = ui.input(|i| i.time) + 2.;
        }
    }
    ui.painter()
        .rect_filled(name, 4., if active { p.input_bg } else { p.surface });
    let text = ui.painter().layout(
        param.label.clone(),
        theme::font_regular((name.width() / 6.5).clamp(9., 12.)),
        if active { p.accent } else { p.text },
        name.width() - 2.,
    );
    ui.painter_at(name)
        .galley(name.center() - text.size() * 0.5, text, p.text);
    let frame = time.frame.max(0) as u64;
    let mut value_id = param.id.clone();
    if let Some((ids, labels)) = axes {
        for i in 0..3 {
            let width = field.width() / 3.;
            let cell = Rect::from_min_size(
                field.min + Vec2::X * (width * i as f32),
                Vec2::new(width, field.height()),
            )
            .shrink(1.);
            if ui.interact(cell, id.with(i), Sense::click()).clicked() {
                sel.param = ids[i].into();
            }
            let on = sel.param == ids[i];
            if on {
                value_id = sel.param.clone();
            }
            ui.painter()
                .rect_filled(cell, 4., if on { p.input_bg } else { p.card });
            ui.painter().text(
                cell.center() - Vec2::Y * 6.,
                Align2::CENTER_CENTER,
                format!("{:.0}", fx::value(e, ids[i], frame as f32, 0.)),
                theme::font_regular(if width < 29. { 10. } else { 13. }),
                if on { p.accent } else { p.text },
            );
            ui.painter().text(
                cell.center() + Vec2::Y * 11.,
                Align2::CENTER_CENTER,
                labels[i],
                theme::font_regular(10.),
                p.text_muted,
            );
        }
    }
    let factor = if param.percent { 100. } else { 1. };
    let old = if let Some(p) = custom {
        sampled_custom(e, p, frame as f32)
            .as_f64()
            .unwrap_or_default() as f32
    } else {
        fx::value(
            e,
            &value_id,
            frame as f32,
            param.default.as_f64().unwrap_or_default() as f32,
        )
    };
    let mut v = old * factor;
    let step = (param.step * factor).max(0.0001);
    let min = if custom.is_some() {
        param.min
    } else {
        (param.min * factor).max(-1e8)
    };
    let max = if custom.is_some() {
        param.max
    } else {
        (param.max * factor).min(1e8)
    };
    let resp = ui.interact(track, id.with("track"), Sense::click_and_drag());
    let paint = ui.painter_at(track.expand(2.));
    // Preserve vertical swipes that begin on the ruler. Lock the gesture
    // direction at the drag threshold so scrolling cannot add a key.
    let lock = id.with("vertical");
    if resp.drag_started() {
        let delta = resp.total_drag_delta().unwrap_or_default();
        ui.data_mut(|d| d.insert_temp(lock, delta.y.abs() > delta.x.abs()));
    }
    let vertical = resp.dragged() && ui.data(|d| d.get_temp::<bool>(lock)).unwrap_or(false);
    if vertical {
        sel.hint_until = 0.;
        ui.scroll_with_delta_animation(
            Vec2::Y * resp.drag_delta().y,
            egui::style::ScrollAnimation::none(),
        );
    }
    if resp.clicked() || (resp.dragged() && !vertical) {
        sel.param = value_id.clone();
    }
    if let Some((lo, hi)) = param.slider {
        let lo = lo * factor;
        let hi = hi * factor;
        let a = track.left_center() + Vec2::X * 6.;
        let b = track.right_center() - Vec2::X * 6.;
        if let Some(pos) = resp.interact_pointer_pos() {
            v = egui::remap_clamp(pos.x, a.x..=b.x, lo..=hi);
        }
        let knob = a.lerp(b, ((v - lo) / (hi - lo)).clamp(0., 1.));
        paint.line_segment([a, b], Stroke::new(2., p.text_muted));
        paint.line_segment([a, knob], Stroke::new(2., p.accent));
        paint.circle_filled(knob, 7., p.text);
    } else {
        let speed = if param.drag > 0. {
            param.drag * factor
        } else if axes.is_some() {
            0.5
        } else {
            step
        };
        if resp.dragged() && !vertical {
            v -= resp.drag_delta().x * speed;
        }
        let n = (track.width() / 10.).ceil() as i32;
        for i in -n..=n {
            let x = track.center().x + i as f32 * 5. + (v / speed).rem_euclid(5.);
            let dy = if i % 5 == 0 { 21. } else { 17. };
            paint.vline(
                x,
                track.center().y - dy..=track.center().y + dy,
                Stroke::new(1., p.text_muted.gamma_multiply(0.52)),
            );
        }
        paint.vline(
            track.center().x,
            track.y_range(),
            Stroke::new(1.3, p.accent),
        );
    }
    let mut changed = !vertical && (resp.dragged() || (param.slider.is_some() && resp.clicked()));
    if axes.is_none() {
        ui.painter().rect_filled(field, 4., p.card);
        let suffix = if param.percent { "%" } else { &param.unit };
        let decimals = if custom.is_some() {
            (-step.log10()).ceil().clamp(0., 4.)
        } else {
            (-step.log10()).round().clamp(0., 4.)
        } as usize;
        let edit = ui.put(
            field,
            egui::DragValue::new(&mut v)
                .speed(step)
                .range(min..=max)
                .fixed_decimals(decimals)
                .suffix(suffix),
        );
        if edit.clicked() || edit.changed() {
            sel.param = value_id.clone();
        }
        changed |= edit.changed();
    }
    if changed {
        let new = if custom.is_some() {
            ((v as f64 / step as f64).round() * step as f64).clamp(min as f64, max as f64) as f32
        } else {
            ((v / step).round() * step).clamp(min, max) / factor
        };
        if (new - old).abs() > 1e-7 {
            if let Some(p) = custom {
                changed = edit_custom(
                    e,
                    p,
                    frame,
                    if p.kind == "integer" {
                        (new.round() as i64).into()
                    } else {
                        new.into()
                    },
                    false,
                );
            } else {
                fx::edit_number(e, &value_id, frame, new, false);
            }
        } else {
            changed = false;
        }
    }
    if let Some(keys) = e.keyframes.get(&value_id).filter(|k| !k.is_empty()) {
        ui.horizontal(|ui| {
            for (k, prev) in [
                (
                    keys.iter().rev().find(|k| (k.frame as i64) < time.frame),
                    true,
                ),
                (keys.iter().find(|k| (k.frame as i64) > time.frame), false),
            ] {
                if let Some(k) = k {
                    let label = if prev {
                        format!("‹ {}f", k.frame)
                    } else {
                        format!("{}f ›", k.frame)
                    };
                    if ui.button(label).clicked() {
                        time.jump = Some(k.frame);
                    }
                }
            }
        });
    }
    changed
}

fn parameter(
    ui: &mut egui::Ui,
    e: &mut Effect,
    param: &EffectParam,
    sel: &mut Selection,
    time: &mut fx::ParameterTime,
    custom: Option<&sdk::Parameter>,
) -> bool {
    if fx::key(e) == "facetrack" && param.id == "target" {
        let mut target = fx::pair(e, "target", 0., [0.5; 2]);
        ui.label("Face on first source frame");
        let mut changed = false;
        for (axis, value) in ["X", "Y"].into_iter().zip(&mut target) {
            changed |= ui
                .add(
                    egui::Slider::new(value, 0.0..=1.0)
                        .text(axis)
                        .step_by(0.005),
                )
                .changed();
        }
        if changed {
            e.parameters
                .insert("target".into(), serde_json::json!(target));
        }
        return changed;
    }
    match param.kind.as_str() {
        "float" | "angle" | "integer" => numeric(ui, e, param, sel, time, custom),
        "sdk_array" => {
            let Some(p) = custom else {
                return false;
            };
            let f = time.frame.max(0) as u64;
            let mut value = sampled_custom(e, p, f as f32);
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(sel.param == param.id, &param.label)
                    .clicked()
                {
                    sel.param = param.id.clone();
                }
                if let Some(parts) = value.as_array_mut() {
                    let axes = if p.kind == "color" {
                        ["R ", "G ", "B ", "A "]
                    } else {
                        ["X ", "Y ", "Z ", "W "]
                    };
                    for (axis, part) in axes.into_iter().zip(parts) {
                        let mut v = part.as_f64().unwrap_or(0.) as f32;
                        if ui
                            .add(
                                egui::DragValue::new(&mut v)
                                    .prefix(axis)
                                    .range(p.min..=p.max)
                                    .speed(p.step),
                            )
                            .changed()
                        {
                            *part = v.into();
                            changed = true;
                        }
                    }
                }
            });
            if changed {
                sel.param = param.id.clone();
                return edit_custom(e, p, f, value, false);
            }
            false
        }
        "switch" | "choice" => {
            let f = time.frame.max(0) as u64;
            let on = e
                .keyframes
                .get(&param.id)
                .is_some_and(|keys| keys.iter().any(|k| k.frame == f));
            let switch = param.kind == "switch";
            let default = param
                .default
                .as_f64()
                .map_or(if param.default == true { 1. } else { 0. }, |n| n as f32);
            let old = fx::value(e, &param.id, f as f32, default).round() as usize;
            let mut value = old;
            let mut toggle = false;
            ui.horizontal_wrapped(|ui| {
                toggle = ui
                    .add_enabled(
                        custom.is_none_or(|p| p.animatable),
                        egui::Button::selectable(on, "◇"),
                    )
                    .on_hover_text("Toggle hold key")
                    .clicked();
                if ui
                    .selectable_label(sel.param == param.id, &param.label)
                    .clicked()
                {
                    sel.param = param.id.clone();
                }
                if switch {
                    let mut checked = value != 0;
                    ui.checkbox(&mut checked, if old != 0 { "On" } else { "Off" });
                    value = usize::from(checked);
                } else {
                    egui::ComboBox::from_id_salt(&param.id)
                        .selected_text(param.options.get(value).map_or("Choose", String::as_str))
                        .show_ui(ui, |ui| {
                            for (i, text) in param.options.iter().enumerate() {
                                ui.selectable_value(&mut value, i, text);
                            }
                        });
                }
            });
            if toggle || value != old {
                sel.param = param.id.clone();
                let v = if switch {
                    (value != 0).into()
                } else {
                    value.into()
                };
                if let Some(p) = custom {
                    if !edit_custom(e, p, f, v, toggle) {
                        return false;
                    }
                } else {
                    fx::edit_value(e, &param.id, f, v, toggle);
                }
                if let Some(keys) = e.keyframes.get_mut(&param.id) {
                    for k in keys {
                        k.interpolation = Interpolation::Hold;
                    }
                }
                true
            } else {
                false
            }
        }
        "color" | "wheel" | "xyz" | "quaternion" | "point" => {
            let f = time.frame.max(0) as u64;
            let on = e
                .keyframes
                .get(&param.id)
                .is_some_and(|keys| keys.iter().any(|k| k.frame == f));
            let mut toggle = false;
            let mut edited = false;
            let mut value = param.default.clone();
            ui.horizontal_wrapped(|ui| {
                toggle = ui
                    .selectable_label(on, "◇")
                    .on_hover_text("Toggle parameter key")
                    .clicked();
                if ui
                    .selectable_label(sel.param == param.id, &param.label)
                    .clicked()
                {
                    sel.param = param.id.clone();
                }
                value = if param.kind == "quaternion" {
                    let mut q = fx::orientation(e, &param.id, f as f32);
                    for (axis, x) in ["X ", "Y ", "Z ", "W "].into_iter().zip(&mut q) {
                        edited |= ui
                            .add(
                                egui::DragValue::new(x)
                                    .prefix(axis)
                                    .range(-1.0..=1.0)
                                    .speed(param.step),
                            )
                            .changed();
                    }
                    if q.iter().all(|x| x.abs() <= 1e-8) {
                        q = [0., 0., 0., 1.];
                    }
                    serde_json::json!(q)
                } else if param.kind == "xyz" {
                    let mut degrees = fx::wheel(e, &param.id, f as f32, [0.; 3]);
                    for (axis, x) in ["X ", "Y ", "Z "].into_iter().zip(&mut degrees) {
                        edited |= ui
                            .add(
                                egui::DragValue::new(x)
                                    .prefix(axis)
                                    .suffix(if param.unit == "px" { " px" } else { "°" })
                                    .range(param.min..=param.max)
                                    .speed(param.step),
                            )
                            .changed();
                    }
                    serde_json::json!(degrees)
                } else if param.kind == "wheel" {
                    let mut hsv = fx::wheel(e, &param.id, f as f32, [0.; 3]);
                    for (i, v) in hsv.iter_mut().enumerate() {
                        let (prefix, lo, hi, speed) = match i {
                            0 => ("H ", -3600., 3600., 0.5),
                            1 => ("S ", 0., 1., 0.005),
                            _ => ("Level ", -1., 1., 0.005),
                        };
                        edited |= ui
                            .add(
                                egui::DragValue::new(v)
                                    .prefix(prefix)
                                    .range(lo..=hi)
                                    .speed(speed),
                            )
                            .changed();
                    }
                    serde_json::json!(hsv)
                } else if param.kind == "point" {
                    let mut xy = fx::pair(e, &param.id, f as f32, [0.; 2]);
                    for x in &mut xy {
                        edited |= ui
                            .add(
                                egui::DragValue::new(x)
                                    .range(param.min..=param.max)
                                    .speed(param.step.max(0.001)),
                            )
                            .changed();
                    }
                    serde_json::json!(xy)
                } else {
                    let mut rgba = fx::tint(e, &param.id, f as f32, 0xffffffff)
                        .map(|x| (x * 255.).round() as u8);
                    edited = ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed();
                    let [r, g, b, a] = rgba;
                    format!("#{a:02x}{r:02x}{g:02x}{b:02x}").into()
                };
            });
            if toggle || edited {
                sel.param = param.id.clone();
                fx::edit_value(e, &param.id, f, value, toggle);
            }
            toggle || edited
        }
        _ => {
            ui.add_space(6.);
            let changed = fx::parameter(ui, e, time, param);
            ui.add_space(6.);
            changed
        }
    }
}

fn controls(
    ui: &mut egui::Ui,
    e: &mut Effect,
    params: &[EffectParam],
    sel: &mut Selection,
    time: &mut fx::ParameterTime,
    custom: Option<&sdk::Manifest>,
) -> bool {
    let p = theme::palette();
    let mut changed = false;
    let mut groups = vec![None];
    for param in params {
        if !groups.contains(&param.section.as_deref()) {
            groups.push(param.section.as_deref());
        }
    }
    for group in groups {
        if let Some(section) = group {
            let id = ui.make_persistent_id(("section", section));
            let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            let (r, res) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.), Sense::click());
            if res.clicked() {
                open = !open;
                sel.hint_until = 0.;
                if open {
                    ui.scroll_to_rect(r, Some(egui::Align::Min));
                }
                ui.data_mut(|d| d.insert_temp(id, open));
            }
            ui.painter().rect_filled(
                r.shrink2(Vec2::new(0., 1.)),
                0.,
                if open { p.panel } else { p.card },
            );
            arrow(
                ui,
                Rect::from_center_size(r.left_center() + Vec2::X * 23., Vec2::splat(24.)),
                open,
            );
            ui.painter().text(
                r.left_center() + Vec2::X * 44.,
                Align2::LEFT_CENTER,
                section_title(section),
                theme::font_regular(14.),
                p.text,
            );
            if !open {
                continue;
            }
            if section == "ray" {
                note(ui,"Increase precision for better edge quality. Decrease it for faster preview performance. For best results, use a precision between 30 and 60.");
            }
        }
        for param in params.iter().filter(|v| v.section.as_deref() == group) {
            changed |= ui
                .push_id(&param.id, |ui| {
                    parameter(ui, e, param, sel, time, sdk_param(custom, &param.id))
                })
                .inner;
        }
    }
    match fx::key(e) {
        _ if custom.is_some() => {}
        "boxblur" => note(ui, "For a smoother blur, try Gaussian Blur."),
        name if exomotion_shared::effect_runtime::stage(name).is_some() => {}
        _ => note(
            ui,
            "Settings are saved. Live preview is unavailable for this effect.",
        ),
    }
    changed
}

fn graph(ui: &mut egui::Ui, s: &mut EditorState, index: usize) {
    use crate::animation::Curve;
    let l = s.selected().unwrap();
    let start = l.start_sec;
    let id = s.effect_ui.param.clone();
    let keys = l.effects[index]
        .keyframes
        .get(&id)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let n = keys.len();
    let fps = s.fps();
    let frame = ((s.playhead_sec - start) * fps).round() as i64;
    let at = keys.partition_point(|k| k.frame as i64 <= frame);
    let i = at.saturating_sub(1).min(n.saturating_sub(2));
    let inside = n >= 2 && at != 0 && frame <= keys[n - 1].frame as i64;
    let initial = inside.then(|| fx::curve(&keys[i]));
    let t = if inside {
        (frame - keys[i].frame as i64) as f32 / (keys[i + 1].frame - keys[i].frame).max(1) as f32
    } else {
        0.
    };
    let out = crate::animation::panel(ui, initial, n, t, s.curve_clipboard, None);
    if out.back {
        s.effect_ui.graph = false;
        return;
    }
    if n < 2 {
        return;
    }
    if out.jump != 0 {
        let j = if at == 0 {
            0
        } else if frame > keys[n - 1].frame as i64 {
            n - 1
        } else if out.jump > 0 {
            i + 1
        } else if frame == keys[i].frame as i64 {
            i.saturating_sub(1)
        } else {
            i
        };
        let time = start + keys[j].frame as f32 / fps;
        s.playing = false;
        s.seek(time);
    }
    if let Some(c) = out.copy {
        s.curve_clipboard = Some(c);
    }
    if let Some(c) = out.change.filter(|_| inside) {
        let before = s.edit_snapshot(ui);
        let e = &mut s.selected_mut().unwrap().effects[index];
        if let Some(keys) = e.keyframes.get_mut(&id) {
            for (j, k) in keys.iter_mut().take(n - 1).enumerate() {
                if j == i || out.all {
                    k.interpolation = match c {
                        Curve::Hold => Interpolation::Hold,
                        Curve::Preset(crate::state::BorderShadowEasing::Linear) => {
                            Interpolation::Linear
                        }
                        _ => Interpolation::Bezier,
                    };
                    k.curve = serde_json::to_value(c).ok();
                }
            }
        }
        s.record_edit(ui, before);
        s.refresh_visual_clock();
    }
}

pub(super) fn draw(ui: &mut egui::Ui, s: &mut EditorState) -> bool {
    let Some(l) = s.selected() else { return false };
    let Some(index) = l
        .effects
        .iter()
        .position(|e| s.expanded_effect.as_ref() == Some(&e.id))
    else {
        return false;
    };
    let e = &l.effects[index];
    let custom = fx::key(e)
        .strip_prefix(sdk::PREFIX)
        .and_then(|id| sdk::manifest_cached(id).ok());
    let (name, params, defaults, temporal) = if let Some(m) = &custom {
        let params = custom_parameters(m);
        (m.name.clone(), params.clone(), params, false)
    } else {
        let Some(d) = s.effect_catalog.as_ref().and_then(|c| c.get(fx::key(e))) else {
            // Keep missing custom effects visible in the existing recovery card.
            return false;
        };
        let name = crate::effect_menu::ENTRIES
            .iter()
            .find(|entry| entry.0 == d.key)
            .map_or_else(|| d.name.clone(), |entry| entry.1.to_owned());
        (
            name,
            parameters(&d.params, e, fx::frame(s, l)),
            d.params.clone(),
            d.key == "timequant",
        )
    };
    if s.effect_ui.graph
        && s.effect_ui.effect == e.id
        && animatable(custom.as_ref(), &s.effect_ui.param)
    {
        graph(ui, s, index);
        return true;
    }
    let effect_id = e.id.clone();
    let start = l.start_sec;
    let count = l.effects.len();
    let fps = s.fps();
    let mut time = fx::ParameterTime {
        frame: ((s.playhead_sec - start) * fps).round() as i64,
        jump: None,
    };
    let frame = time.frame.max(0) as u64;
    let p = theme::palette();
    let area = ui.available_rect_before_wrap();
    let mut left = area;
    left.max.x = left.left() + (area.width() * 0.164).clamp(38., 60.);
    left.max.y = left.bottom().min(left.top() + 216.);
    let row = |i: usize| {
        Rect::from_min_size(
            left.min + Vec2::Y * (i as f32 * left.height() / 3.),
            Vec2::new(left.width(), left.height() / 3.),
        )
    };
    let mut main = area.shrink2(Vec2::new(6., 6.));
    main.min.x = left.right() + 6.;
    ui.painter().rect_filled(area, 0., p.panel_alt);
    ui.painter().rect_filled(left, 0., p.header);
    ui.painter().rect_filled(main, 5., p.surface_hover);
    let mut title = Rect::from_min_size(main.min, Vec2::new(main.width(), 35.));
    title.max.x -= 70.;
    if ui
        .interact(title, ui.make_persistent_id("collapse-fx"), Sense::click())
        .clicked()
    {
        s.expanded_effect = None;
        return true;
    }
    arrow(
        ui,
        Rect::from_center_size(title.left_center() + Vec2::X * 17., Vec2::splat(20.)),
        true,
    );
    let color = if e.enabled { p.text } else { p.text_muted };
    let available = (title.width() - 31.).max(24.);
    let font = if title.width() < 126. || name.len() > 17 {
        11.
    } else {
        14.
    };
    let label = ui
        .painter()
        .layout(name, theme::font_regular(font), color, available);
    ui.painter_at(title).galley(
        title.left_center() + Vec2::new(31., -label.size().y * 0.5),
        label,
        color,
    );
    let end =
        |i: f32| Rect::from_min_size(main.right_top() - Vec2::X * (i * 35.), Vec2::splat(35.));
    let more = widgets::transport_button(ui, end(2.), Icon::More, 20., false, "Effect options");
    let delete =
        widgets::transport_button(ui, end(1.), Icon::Delete, 20., false, "Remove effect").clicked();
    let body = Rect::from_min_max(main.min + Vec2::new(2., 36.), main.max - Vec2::splat(2.));
    let mut sel = std::mem::take(&mut s.effect_ui);
    if sel.effect != effect_id {
        sel.graph = false;
        sel.effect = effect_id.clone();
        sel.param = params
            .iter()
            .find(|p| matches!(p.kind.as_str(), "float" | "angle" | "integer"))
            .or_else(|| custom.as_ref().and_then(|_| params.first()))
            .map(|p| p.id.clone())
            .unwrap_or_default();
        sel.hint_until = ui.input(|i| i.time) + 2.5;
    }
    let before = s.edit_snapshot(ui);
    let e = &mut s.selected_mut().unwrap().effects[index];
    let mut changed = false;
    let mut reorder = None;
    let mut duplicate = false;
    let mut open_browser = false;
    egui::Popup::menu(&more).show(|ui| {
        if ui
            .button(if e.enabled {
                "Disable effect"
            } else {
                "Enable effect"
            })
            .clicked()
        {
            e.enabled = !e.enabled;
            changed = true;
            ui.close();
        }
        let clipboard = egui::Id::unique("effect-clipboard");
        if ui.button("Copy settings & keys").clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(clipboard, e.clone()));
            ui.close();
        }
        if let Some(copy) = ui
            .ctx()
            .data(|d| d.get_temp::<Effect>(clipboard))
            .filter(|other| fx::key(other) == fx::key(e))
        {
            if ui.button("Paste settings & keys").clicked() {
                e.parameters = copy.parameters;
                e.keyframes = copy.keyframes;
                e.strength = copy.strength;
                changed = true;
                ui.close();
            }
        }
        if ui.button("Duplicate effect").clicked() {
            duplicate = true;
            ui.close();
        }
        if ui.button("Reset effect").clicked() {
            for p in &defaults {
                e.parameters.insert(p.id.clone(), p.default.clone());
            }
            e.strength = 1.;
            e.keyframes.clear();
            changed = true;
            ui.close();
        }
        ui.label("Effect mix");
        changed |= effect_strength_slider(ui, &mut e.strength);
        for (label, target) in [
            ("Move Up", index.checked_sub(1)),
            ("Move Down", (index + 1 < count).then_some(index + 1)),
        ] {
            if ui
                .add_enabled(target.is_some(), egui::Button::new(label))
                .clicked()
            {
                reorder = target;
                ui.close();
            }
        }
        if ui.button("+ Add Effect").clicked() {
            open_browser = true;
            ui.close();
        }
    });
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("effect", &effect_id))
            .max_rect(body),
        |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing = Vec2::new(3., 0.);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.set_width(body.width());
                    changed |= controls(ui, e, &params, &mut sel, &mut time, custom.as_ref());
                });
        },
    );
    let param = sel.param.as_str();
    let has = e
        .keyframes
        .get(param)
        .is_some_and(|ks| ks.iter().any(|k| k.frame == frame));
    let kind = params
        .iter()
        .find(|p| p.id == param)
        .map(|p| p.kind.as_str());
    let discrete = matches!(kind, Some("choice" | "switch"));
    let numeric = discrete
        || matches!(
            kind,
            Some(
                "color"
                    | "wheel"
                    | "xyz"
                    | "quaternion"
                    | "point"
                    | "float"
                    | "angle"
                    | "integer"
                    | "sdk_array"
            )
        );
    let sampled = || match params
        .iter()
        .find(|p| p.id == param)
        .map(|p| p.kind.as_str())
    {
        Some("switch") => serde_json::Value::from(fx::value(e, param, frame as f32, 0.) >= 0.5),
        Some("choice") => {
            serde_json::Value::from(fx::value(e, param, frame as f32, 0.).round() as i64)
        }
        Some("quaternion") => serde_json::json!(fx::orientation(e, param, frame as f32)),
        Some("wheel" | "xyz") => serde_json::json!(fx::wheel(e, param, frame as f32, [0.; 3])),
        Some("point") => serde_json::json!(fx::pair(e, param, frame as f32, [0.; 2])),
        Some("color") => {
            let [r, g, b, a] =
                fx::tint(e, param, frame as f32, 0xffffffff).map(|x| (x * 255.).round() as u8);
            serde_json::Value::from(format!("#{a:02x}{r:02x}{g:02x}{b:02x}"))
        }
        _ => serde_json::Value::from(fx::value(e, param, frame as f32, 0.)),
    };
    let custom_p = sdk_param(custom.as_ref(), param);
    let sampled = custom_p.map_or_else(sampled, |p| sampled_custom(e, p, frame as f32));
    let can_key = numeric && animatable(custom.as_ref(), param);
    let key = ui
        .add_enabled_ui(can_key, |ui| {
            widgets::transport_button(ui, row(0), Icon::Keyframe, 22., has, "Parameter key")
        })
        .inner;
    if key.clicked() && can_key {
        let edited = if let Some(p) = custom_p {
            edit_custom(e, p, frame, sampled.clone(), true)
        } else {
            fx::edit_value(e, param, frame, sampled.clone(), true);
            true
        };
        if edited && discrete {
            if let Some(keys) = e.keyframes.get_mut(param) {
                for k in keys {
                    k.interpolation = Interpolation::Hold;
                }
            }
        }
        changed |= edited;
    }
    let curve = widgets::transport_button(ui, row(1), Icon::Curve, 21., false, "Keyframe easing");
    if numeric && !can_key {
        egui::Popup::menu(&curve).show(|ui| {
            ui.label("This parameter is not animatable.");
        });
    } else if discrete {
        egui::Popup::menu(&curve).show(|ui| {
            ui.label("Switches and choices hold their value until the next key.");
        });
    } else if can_key && curve.clicked() {
        sel.graph = true;
    }
    let actions =
        widgets::transport_button(ui, row(2), Icon::More, 20., false, "Parameter options");
    egui::Popup::menu(&actions).show(|ui| {
        if ui
            .add_enabled(numeric, egui::Button::new("Reset parameter"))
            .clicked()
        {
            let default = params
                .iter()
                .find(|p| p.id == param)
                .map(|p| p.default.clone())
                .unwrap_or_else(|| 0.into());
            e.keyframes.remove(param);
            e.parameters.insert(param.into(), default);
            changed = true;
            ui.close();
        }
        if ui.button("Clear parameter keys").clicked() {
            let value = sampled;
            if e.keyframes.remove(param).is_some() {
                e.parameters.insert(param.into(), value);
                changed = true;
            }
            ui.close();
        }
    });
    if duplicate {
        let mut other = e.clone();
        other.id = crate::state::unique_id("effect");
        s.expanded_effect = Some(other.id.clone());
        s.selected_mut().unwrap().effects.insert(index + 1, other);
        changed = true;
    }
    s.effect_ui = sel;
    if let Some(to) = reorder {
        let stack = &mut s.selected_mut().unwrap().effects;
        let fx = stack.remove(index);
        stack.insert(to, fx);
        changed = true;
    }
    if delete {
        s.selected_mut().unwrap().effects.remove(index);
        s.expanded_effect = None;
        changed = true;
    }
    if changed {
        s.record_edit(ui, before);
        if temporal {
            s.refresh_visual_clock();
        }
    }
    if let Some(t) = time.jump {
        s.playing = false;
        s.seek(start + t as f32 / fps);
    }
    if open_browser {
        s.tab = InspectorTab::Browser;
        s.effect_search.clear();
        s.effect_browser_category = None;
        s.effect_favorites_only = false;
        s.effect_detail = None;
    }
    true
}

pub(crate) fn stage(
    ui: &egui::Ui,
    s: &mut EditorState,
    stage: Rect,
    response: &egui::Response,
) -> bool {
    if s.tab != InspectorTab::Effects
        || !s.inspector_open
        || s.expanded_effect.as_ref() != Some(&s.effect_ui.effect)
    {
        return false;
    }
    let axes = if ORIENTATION.contains(&s.effect_ui.param.as_str()) {
        ORIENTATION
    } else if ROTATION.contains(&s.effect_ui.param.as_str()) {
        ROTATION
    } else {
        return false;
    };
    let Some(layer) = s.selected() else {
        return false;
    };
    let Some(index) = layer
        .effects
        .iter()
        .position(|e| e.id == s.effect_ui.effect && fx::key(e) == "pyramid")
    else {
        return false;
    };
    let frame = fx::frame(s, layer).round() as u64;
    if response.drag_started() {
        s.record_history();
        s.effect_ui.hint_until = 0.;
    }
    if response.dragged() {
        let e = &mut s.selected_mut().unwrap().effects[index];
        let delta = response.drag_delta();
        for (id, d) in [(axes[0], -delta.y), (axes[1], delta.x)] {
            if d != 0. {
                let v = fx::value(e, id, frame as f32, 0.);
                fx::edit_number(e, id, frame, (v + d * 0.6).clamp(-3600., 3600.), false);
            }
        }
        s.dirty = true;
    }
    let remaining = s.effect_ui.hint_until - ui.input(|i| i.time);
    if remaining > 0. {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        let p = ui.painter();
        let r = Rect::from_center_size(stage.center(), Vec2::new(176., 110.).min(stage.size()));
        p.rect_filled(r, 7., Color32::from_rgba_unmultiplied(22, 28, 35, 196));
        for dir in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            p.arrow(
                r.center() + dir * (if dir.x == 0. { 23. } else { 49. }),
                dir * 23.,
                Stroke::new(1., Color32::WHITE),
            );
        }
        p.text(
            r.center() - Vec2::Y * 10.,
            Align2::CENTER_CENTER,
            "Swipe to Adjust",
            theme::font_regular(11.),
            Color32::WHITE,
        );
        p.text(
            r.center() + Vec2::Y * 8.,
            Align2::CENTER_CENTER,
            if axes == ORIENTATION {
                "Orientation"
            } else {
                "Rotation"
            },
            theme::font_bold(15.),
            theme::palette().mint,
        );
    }
    true
}
