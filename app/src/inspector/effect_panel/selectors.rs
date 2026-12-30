//! These selectors change which controls are visible. They should never
//! erase an edit to a different hue band or a collapsed particle setting.
use super::{parameters, Effect};
use serde_json::json;

fn defaults(key: &str) -> Effect {
    let def = crate::state::bundled_catalog().unwrap().get(key).unwrap();
    Effect {
        id: key.to_owned(),
        effect_type: def.id.clone(),
        enabled: true,
        strength: 1.,
        parameters: def
            .params
            .iter()
            .map(|p| (p.id.clone(), p.default.clone()))
            .collect(),
        keyframes: Default::default(),
    }
}

fn controls(effect: &Effect) -> Vec<String> {
    let def = crate::state::bundled_catalog()
        .unwrap()
        .get(&effect.id)
        .unwrap();
    parameters(&def.params, effect, 0.)
        .into_iter()
        .map(|p| p.id)
        .collect()
}

#[test]
fn hsl_range_shows_one_band_and_preserves_the_others() {
    let mut e = defaults("hsl");
    e.parameters.insert("redHue".into(), json!(52));
    let bands = [
        "red", "orange", "yellow", "green", "cyan", "blue", "purple", "magenta",
    ];
    for selected in 0..bands.len() {
        e.parameters.insert("range".into(), json!(selected));
        let visible = controls(&e);
        assert!(visible.iter().any(|p| p == "range"));
        for (index, band) in bands.iter().enumerate() {
            for suffix in ["Hue", "Saturation", "Lightness"] {
                let id = format!("{band}{suffix}");
                assert_eq!(
                    visible.contains(&id),
                    selected == index,
                    "{id} at {selected}"
                );
            }
        }
        assert_eq!(e.parameters["redHue"], json!(52));
    }
}

#[test]
fn particle_more_expands_and_collapses_extra_fields() {
    let mut e = defaults("particles");
    e.parameters.insert("emitterSize".into(), json!(1.75));
    for expanded in [false, true, false] {
        e.parameters.insert("more".into(), json!(expanded));
        let visible = controls(&e);
        for name in ["emitterSize", "position", "prewarm"] {
            assert_eq!(visible.iter().any(|p| p == name), expanded, "{name}");
        }
        assert!(visible.iter().any(|p| p == "more"));
        assert_eq!(e.parameters["emitterSize"], json!(1.75));
    }
}

#[test]
fn effect_auto_key_and_outgoing_curve_survive_roundtrip() {
    use crate::{animation::Curve, motion_effects as fx};
    let mut e = defaults("boxblur");
    fx::edit_value(&mut e, "strength", 0, json!(0.), true);
    fx::edit_value(&mut e, "strength", 20, json!(0.75), false);
    fx::edit_value(&mut e, "strength", 20, json!(1.), false);
    assert_eq!(e.keyframes["strength"].len(), 2);
    e.keyframes.get_mut("strength").unwrap()[0].curve = Some(json!(Curve::Cubic([0., 0., 0., 1.])));
    let mut restored: Effect = serde_json::from_slice(&serde_json::to_vec(&e).unwrap()).unwrap();
    assert!((fx::value(&restored, "strength", 2.5, 0.) - 0.5).abs() < 0.001);
    fx::edit_value(&mut restored, "strength", 20, json!(1.), true);
    assert_eq!(restored.keyframes["strength"].len(), 1);
}

#[test]
fn custom_effect_scalar_defaults_and_native_key_contract() {
    use super::{animatable, custom_parameters, edit_custom, sampled_custom};
    use crate::custom_effects::Manifest;
    let mut manifest: Manifest = serde_json::from_str(include_str!(
        "../../../../ExoMotion/effects/rgb_split/effect.json"
    ))
    .unwrap();
    let source = manifest.parameters[0].clone();
    let mut integer = source.clone();
    integer.id = "count".into();
    integer.kind = "integer".into();
    integer.default = json!(2);
    integer.max = 10.;
    integer.step = 1.;
    manifest.parameters.push(integer);
    let mut fixed = source.clone();
    fixed.id = "fixed".into();
    fixed.animatable = false;
    manifest.parameters.push(fixed);
    let mut vector = source;
    vector.id = "vector".into();
    vector.kind = "vector2".into();
    vector.default = json!([0.3, 0.7]);
    manifest.parameters.push(vector);
    // Values constructed as actual f32 endpoints match the SDK representation.
    manifest.parameters[3].default = serde_json::json!([0.3f32, 0.7f32]);
    manifest.validate().unwrap();
    let params = custom_parameters(&manifest);
    assert_eq!(params[0].label, "Strength");
    assert_eq!(params[0].step, 0.01);
    assert_eq!(params[1].kind, "integer");
    assert_eq!(params[3].kind, "sdk_array");
    assert!(!animatable(Some(&manifest), "fixed"));
    let mut effect = manifest.instance();
    assert!(
        (sampled_custom(&effect, &manifest.parameters[0], 0.)
            .as_f64()
            .unwrap()
            - 0.6)
            .abs()
            < 1e-6
    );
    let p = &manifest.parameters[0];
    assert!(edit_custom(&mut effect, p, 0, json!(0.25), true));
    assert!(edit_custom(&mut effect, p, 20, json!(0.75), false));
    assert!((sampled_custom(&effect, p, 10.).as_f64().unwrap() - 0.5).abs() < 1e-6);
    assert!(!edit_custom(&mut effect, p, 20, json!(10.), false));
    assert_eq!(effect.keyframes["strength"].len(), 2);
    let p = &manifest.parameters[1];
    assert!(edit_custom(&mut effect, p, 0, json!(2), true));
    assert!(edit_custom(&mut effect, p, 20, json!(8), false));
    assert_eq!(sampled_custom(&effect, p, 10.), json!(5));
    let p = &manifest.parameters[2];
    assert!(!edit_custom(&mut effect, p, 0, json!(0.8), true));
    assert!(edit_custom(&mut effect, p, 0, json!(0.8), false));
    assert!(!effect.keyframes.contains_key("fixed"));
    let p = &manifest.parameters[3];
    assert!(edit_custom(&mut effect, p, 0, json!([0.2, 0.8]), true));
    assert!(edit_custom(&mut effect, p, 20, json!([0.8, 0.2]), false));
    let v = sampled_custom(&effect, p, 10.);
    assert!((v[0].as_f64().unwrap() - 0.5).abs() < 1e-6);
    assert!((v[1].as_f64().unwrap() - 0.5).abs() < 1e-6);
}
