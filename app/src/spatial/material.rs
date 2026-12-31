//! Native procedural object-material and lighting controls, persisted per mesh part.
use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Wood,
    Fabric,
    Plaster,
    Stone,
    Grass,
    Water,
    Noise,
}
impl Kind {
    const ALL: [(Self, &'static str); 7] = [
        (Self::Wood, "Wood grain"),
        (Self::Fabric, "Woven fabric"),
        (Self::Plaster, "Plaster"),
        (Self::Stone, "Stone blocks"),
        (Self::Grass, "Grass"),
        (Self::Water, "Water ripples"),
        (Self::Noise, "Procedural noise"),
    ];
    fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(k, _)| *k == self)
            .map(|(_, n)| *n)
            .unwrap_or("Pattern")
    }
    fn raster(self) -> exomotion_raster::material::Kind {
        use exomotion_raster::material::Kind as K;
        match self {
            Self::Wood => K::Wood,
            Self::Fabric => K::Fabric,
            Self::Plaster => K::Plaster,
            Self::Stone => K::Stone,
            Self::Grass => K::Grass,
            Self::Water => K::Water,
            Self::Noise => K::Noise,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Material {
    pub kind: Kind,
    pub scale: f32,
    pub amount: f32,
    pub smooth: bool,
    pub normal: f32,
    pub roughness: f32,
    pub roughness_noise: f32,
    pub specular: f32,
    pub rim: f32,
    pub rim_color: [u8; 3],
    pub scatter: f32,
    pub scatter_color: [u8; 3],
    pub caustics: f32,
    pub emission: f32,
    pub emission_color: [u8; 3],
}
impl Default for Material {
    fn default() -> Self {
        Self {
            kind: Kind::Wood,
            scale: 8.,
            amount: 0.7,
            smooth: false,
            normal: 0.,
            roughness: 0.5,
            roughness_noise: 0.,
            specular: 0.,
            rim: 0.,
            rim_color: [199, 218, 255],
            scatter: 0.,
            scatter_color: [255, 122, 98],
            caustics: 0.,
            emission: 0.,
            emission_color: [255, 183, 86],
        }
    }
}
impl Material {
    /// Artist-friendly opt-in presets shared by Studio and MCP.
    /// These are procedural surface approximations, not claims of physical PBR.
    pub(crate) const PRESET_NAMES: [(&'static str, &'static str); 7] = [
        ("varnished_wood", "Varnished wood"),
        ("matte_wall", "Matte plaster"),
        ("woven_fabric", "Woven fabric"),
        ("soft_skin", "Soft toon skin"),
        ("brushed_metal", "Brushed metal"),
        ("water_surface", "Water surface"),
        ("warm_emitter", "Warm glowing lamp"),
    ];
    pub(crate) fn preset(id: &str) -> Option<Self> {
        let base = Self {
            amount: 0.,
            smooth: true,
            ..Self::default()
        };
        Some(match id {
            "varnished_wood" => Self {
                kind: Kind::Wood,
                scale: 13.,
                amount: 0.36,
                normal: 0.10,
                roughness: 0.28,
                roughness_noise: 0.19,
                specular: 0.46,
                ..base
            },
            "matte_wall" => Self {
                kind: Kind::Plaster,
                scale: 9.,
                amount: 0.13,
                normal: 0.07,
                roughness: 0.86,
                roughness_noise: 0.11,
                specular: 0.06,
                ..base
            },
            "woven_fabric" => Self {
                kind: Kind::Fabric,
                scale: 18.,
                amount: 0.18,
                normal: 0.055,
                roughness: 0.78,
                roughness_noise: 0.09,
                specular: 0.06,
                ..base
            },
            "soft_skin" => Self {
                kind: Kind::Plaster,
                scale: 5.,
                amount: 0.025,
                normal: 0.02,
                roughness: 0.56,
                specular: 0.12,
                scatter: 0.24,
                scatter_color: [244, 181, 140],
                rim: 0.10,
                rim_color: [255, 232, 200],
                ..base
            },
            "brushed_metal" => Self {
                kind: Kind::Noise,
                scale: 25.,
                amount: 0.10,
                normal: 0.07,
                roughness: 0.31,
                roughness_noise: 0.13,
                specular: 0.66,
                rim: 0.16,
                rim_color: [218, 231, 244],
                ..base
            },
            "water_surface" => Self {
                kind: Kind::Water,
                scale: 10.,
                amount: 0.22,
                normal: 0.19,
                roughness: 0.16,
                specular: 0.58,
                caustics: 0.35,
                rim: 0.19,
                ..base
            },
            "warm_emitter" => Self {
                kind: Kind::Plaster,
                roughness: 0.65,
                emission: 1.30,
                emission_color: [255, 210, 136],
                ..base
            },
            _ => return None,
        })
    }
    pub(crate) fn validate(self) -> Result<Self, String> {
        if (0.5..=64.).contains(&self.scale)
            && [
                self.amount,
                self.normal,
                self.roughness,
                self.roughness_noise,
                self.specular,
                self.rim,
                self.scatter,
                self.caustics,
            ]
            .iter()
            .all(|v| (0.0..=1.).contains(v))
            && (0.0..=4.).contains(&self.emission)
        {
            Ok(self)
        } else {
            Err(
                "Material scale must be 0.5–64; surface strengths/roughness 0–1; emission 0–4"
                    .into(),
            )
        }
    }
    #[allow(dead_code)]
    pub(super) fn raster(self) -> exomotion_raster::material::Pattern {
        self.raster_at(0.)
    }
    pub(super) fn raster_at(self, time: f32) -> exomotion_raster::material::Pattern {
        exomotion_raster::material::Pattern {
            kind: self.kind.raster(),
            scale: self.scale,
            amount: self.amount,
            smooth: self.smooth,
            time,
            surface: exomotion_raster::material::Surface {
                normal: self.normal,
                roughness: self.roughness,
                roughness_noise: self.roughness_noise,
                specular: self.specular,
                rim: self.rim,
                rim_color: self.rim_color,
                scatter: self.scatter,
                scatter_color: self.scatter_color,
                caustics: self.caustics,
                emission: self.emission,
                emission_color: self.emission_color,
            },
        }
    }
}
pub(super) fn controls(
    ui: &mut egui::Ui,
    material: &mut Option<Material>,
    smooth_supported: bool,
) -> bool {
    let before = *material;
    let mut enabled = material.is_some();
    if ui.checkbox(&mut enabled, "Surface material").changed() {
        *material = enabled.then(Material::default);
    }
    if let Some(m) = material {
        egui::ComboBox::from_id_salt("native_surface_preset")
            .selected_text("Apply surface preset")
            .show_ui(ui, |ui| {
                for (id, label) in Material::PRESET_NAMES {
                    if ui.button(label).clicked() {
                        if let Some(preset) = Material::preset(id) {
                            *m = preset;
                        }
                        ui.close();
                    }
                }
            });
        egui::ComboBox::from_id_salt("scene_material_pattern")
            .selected_text(m.kind.name())
            .show_ui(ui, |ui| {
                for (k, name) in Kind::ALL {
                    ui.selectable_value(&mut m.kind, k, name);
                }
            });
        ui.add(
            egui::Slider::new(&mut m.scale, 0.5..=64.)
                .logarithmic(true)
                .text("Detail scale"),
        );
        ui.add(egui::Slider::new(&mut m.amount, 0.0..=1.).text("Texture amount"));
        ui.add_enabled(
            smooth_supported,
            egui::Checkbox::new(&mut m.smooth, "Smooth mesh lighting"),
        );
        egui::CollapsingHeader::new("Advanced surface lighting").id_salt("surface-lighting").show(ui,|ui|{
            ui.label("Procedural normal & roughness");
            ui.add(egui::Slider::new(&mut m.normal,0.0..=1.).text("Normal detail"));
            ui.add(egui::Slider::new(&mut m.specular,0.0..=1.).text("Specular highlight"));
            ui.add(egui::Slider::new(&mut m.roughness,0.0..=1.).text("Roughness"));
            ui.add(egui::Slider::new(&mut m.roughness_noise,0.0..=1.).text("Roughness variation"));
            ui.separator();
            ui.add(egui::Slider::new(&mut m.rim,0.0..=1.).text("Fresnel rim"));
            ui.horizontal(|ui|{ui.label("Rim color");ui.color_edit_button_srgb(&mut m.rim_color);});
            ui.add(egui::Slider::new(&mut m.scatter,0.0..=1.).text("Skin scatter (approx.)"));
            ui.horizontal(|ui|{ui.label("Scatter color");ui.color_edit_button_srgb(&mut m.scatter_color);});
            ui.add(egui::Slider::new(&mut m.caustics,0.0..=1.).text("Animated water caustics"));
            ui.add(egui::Slider::new(&mut m.emission,0.0..=4.).text("Emissive strength"));
            ui.horizontal(|ui|{ui.label("Emission color");ui.color_edit_button_srgb(&mut m.emission_color);});
            ui.small("Normal detail and roughness variation are generated from the chosen object-local field. Skin scatter is wrapped/tinted backlighting; caustics are animated light patterns, not volumetric transport or ray-traced optics.");
        });
        ui.small("Set texture amount to zero to use the surface lights on plain color. Smooth lighting blends shared vertex normals on parts up to 65,536 triangles. Procedural fields, no UV maps/PBR import.");
    }
    before != *material
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn old_settings_keep_neutral_shader_defaults_and_advanced_settings_round_trip() {
        let old: Material =
            serde_json::from_value(json!({"kind":"fabric","scale":5.,"amount":0.4,"smooth":true}))
                .unwrap();
        assert_eq!(old.kind, Kind::Fabric);
        assert_eq!(old.normal, 0.);
        assert_eq!(old.specular, 0.);
        assert_eq!(old.rim, 0.);
        assert_eq!(old.scatter, 0.);
        assert_eq!(old.caustics, 0.);
        assert_eq!(old.emission, 0.);
        assert!(old.validate().is_ok());
        let m:Material=serde_json::from_value(json!({"kind":"water","amount":0.,"normal":0.5,
            "roughness":0.25,"roughness_noise":0.4,"specular":0.8,"rim":0.2,"rim_color":[190,200,220],
            "scatter":0.1,"scatter_color":[220,90,40],"caustics":0.8,"emission":2.5,"emission_color":[255,200,10]})).unwrap();
        assert!(m.validate().is_ok());
        let recovered: Material = serde_json::from_value(serde_json::to_value(m).unwrap()).unwrap();
        assert_eq!(recovered, m);
        let native = m.raster_at(0.75);
        assert_eq!(native.time, 0.75);
        assert_eq!(native.surface.emission, 2.5);
        assert_eq!(native.surface.emission_color, [255, 200, 10]);
        assert!(Material { normal: 1.1, ..m }.validate().is_err());
        assert!(Material {
            roughness: -0.01,
            ..m
        }
        .validate()
        .is_err());
        assert!(Material { emission: 4.1, ..m }.validate().is_err());
        assert!(Material {
            scatter: f32::NAN,
            ..m
        }
        .validate()
        .is_err());
        assert!(serde_json::from_value::<Material>(
            json!({"roughness_map":"invalid external URL"})
        )
        .is_err());
    }
    #[test]
    fn advanced_material_mcp_render_animation_validation_and_zip_reopen() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::Value;
        crate::server::with_temporary_library(|| {
            let call = |name: &str, args: Value| {
                let mut r = crate::server::test_mcp(name, args);
                assert_eq!(r["isError"], false, "{name}: {r}");
                r["structuredContent"].take()
            };
            let project = call(
                "project_create",
                json!({"title":"Advanced surfaces QA","width":256,"height":256,"fps":24}),
            )["id"]
                .clone();
            let scene = call(
                "scene3d_create",
                json!({"project_id":project,"seed":"actions","end_frame":48,"actions":[
                    {"op":"mesh","name":"Editable water panel","vertices":[[-0.42,-0.42,0.],[0.42,-0.42,0.],[0.42,0.42,0.],[-0.42,0.42,0.]],"triangles":[[0,1,2],[0,2,3]],"rgb":[53,91,98]},
                    {"op":"light","direction":[0.45,-0.28,0.85]}
                ]}),
            );
            let layer = scene["layer_id"].clone();
            let capture = |p: &Value, frame| {
                let r = crate::server::test_mcp(
                    "project_preview",
                    json!({"project_id":p,"frame":frame,"max_size":256}),
                );
                assert_eq!(r["isError"], false, "{r}");
                STANDARD
                    .decode(r["content"][1]["data"].as_str().unwrap())
                    .unwrap()
            };
            let flat = capture(&project, 0);
            let settings = json!({"kind":"water","scale":7.0,"amount":0.0,"normal":0.45,
                "roughness":0.3,"roughness_noise":0.2,"specular":0.6,
                "rim":0.25,"rim_color":[160,220,255],"scatter":0.15,"scatter_color":[250,110,80],
                "caustics":0.8,"emission":0.1,"emission_color":[40,130,210]});
            let args = json!({"project_id":project,"layer_id":layer,"revision":scene["revision"],"actions":[{"op":"material","part":0,"settings":settings}]});
            let mut trial = args.clone();
            trial["validate_only"] = json!(true);
            assert_eq!(call("scene3d_edit", trial)["committed"], false);
            assert_eq!(capture(&project, 0), flat);
            let edited = call("scene3d_edit", args);
            assert_eq!(edited["committed"], true);
            let a = capture(&project, 0);
            let b = capture(&project, 22);
            assert_ne!(a, flat, "surface shader must render changes");
            assert_ne!(a, b, "animated caustics must change actual frame pixels");
            let invalid = crate::server::test_mcp(
                "scene3d_edit",
                json!({"project_id":project,"layer_id":layer,"revision":edited["revision"],"actions":[{"op":"material","part":0,"settings":{"kind":"water","emission":500}}]}),
            );
            assert_eq!(invalid["isError"], true);
            assert_eq!(capture(&project, 0), a);
            let bytes = crate::archive::zip(&crate::server::active_project().unwrap()).unwrap();
            let reopened=call("project_archive_import",json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(bytes))}))["id"].clone();
            let saved = call(
                "scene3d_get",
                json!({"project_id":reopened,"layer_id":layer,"part":0,"frame":22}),
            );
            let restored: Material =
                serde_json::from_value(saved["parts"][0]["material"].clone()).unwrap();
            assert_eq!(
                restored,
                serde_json::from_value::<Material>(settings).unwrap()
            );
            assert_eq!(capture(&reopened, 22), b);
            if let Some(dir) = std::env::var_os("EXO_SURFACE_PROOF_DIR") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                for (name, bytes) in [
                    ("Surface-Before", flat),
                    ("Surface-Frame0", a),
                    ("Surface-Frame22", b),
                ] {
                    image::load_from_memory(&bytes)
                        .unwrap()
                        .to_rgb8()
                        .save(dir.join(format!("{name}.jpg")))
                        .unwrap();
                }
            }
        });
    }
}
