//! Public, data-only custom effect SDK. Source lives in one effects directory.
//! GPU shaders are deliberately a bounded fragment-only subset of WGSL.
mod gpu;
pub(crate) use gpu::{shared_adapter_info, with_device};
mod store;
mod syntax;
pub(crate) mod ui;
use eframe::wgpu::naga;
use exomotion_shared::project::Effect;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
pub use store::*;

pub const CATEGORIES: &[(&str, &str)] = &[
    ("color_light", "Color & Light"),
    ("drawing_edge", "Drawing & Edge"),
    ("blur", "Blur"),
    ("distortion_warp", "Distortion / Warp"),
    ("procedural", "Procedural"),
    ("move_transform", "Move / Transform"),
    ("repeat", "Repeat"),
    ("matte_mask_key", "Matte / Mask / Key"),
    ("opacity_visibility", "Opacity / Visibility"),
    ("text", "Text"),
    ("perspective_3d", "3D / Perspective"),
    ("audio_reactive", "Audio Reactive"),
    ("transition", "Transitions"),
    ("other", "Other"),
];
pub const SCHEMA: &str = include_str!("../../docs/effect-schema.json");
pub const CONTRACT: &str = include_str!("../../docs/shader-api.md");
pub const MAX_SOURCE: usize = 16 * 1024;
pub const MAX_PASSES: usize = 4;
pub const MAX_PARAMS: usize = 16;
pub const PREFIX: &str = "custom:";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub api_version: u32,
    pub id: String,
    pub folder_name: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub category: String,
    pub version: String,
    pub version_code: u32,
    pub license: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    pub renderer: Renderer,
    pub passes: Vec<Pass>,
    pub parameters: Vec<Parameter>,
    #[serde(default)]
    pub new_instance_values: BTreeMap<String, Value>,
    #[serde(default)]
    pub thumbnail_values: BTreeMap<String, Value>,
    #[serde(default)]
    pub presets: Vec<Preset>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Renderer {
    pub language: String,
    pub entry_point: String,
    pub alpha_mode: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pass {
    pub shader: String,
    pub scale: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Parameter {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Value,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub animatable: bool,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub options: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub values: BTreeMap<String, Value>,
}
#[derive(Clone, Debug)]
pub struct Source {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
}
pub fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
        && !s.contains("..")
        && ![
            "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
            "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
        ]
        .contains(
            &s.split('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
        )
}
impl Parameter {
    pub fn check(&self, v: &Value) -> Result<(), String> {
        let number = |v: &Value| {
            v.as_f64()
                .is_some_and(|x| x.is_finite() && x >= self.min as f64 && x <= self.max as f64)
        };
        let ok = match self.kind.as_str() {
            "boolean" => v.is_boolean(),
            "integer" => v.as_i64().is_some() && number(v),
            "enum" => v.as_u64().is_some_and(|i| i < self.options.len() as u64),
            "float" | "angle" | "percentage" => number(v),
            "vector2" | "canvas_point" | "vector3" | "vector4" | "color" => {
                let len = match self.kind.as_str() {
                    "vector2" | "canvas_point" => 2,
                    "vector3" => 3,
                    _ => 4,
                };
                v.as_array()
                    .is_some_and(|a| a.len() == len && a.iter().all(number))
            }
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(format!("Invalid value for {}", self.id))
        }
    }
}
impl Manifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 || self.api_version != 1 {
            return Err("Unsupported SDK version".into());
        }
        if !safe_name(&self.id)
            || !self.id.contains('.')
            || !safe_name(&self.folder_name)
            || self.folder_name.contains('.')
        {
            return Err("Invalid effect ID or folderName".into());
        }
        if self.name.trim().is_empty()
            || self.name.len() > 100
            || self.author.trim().is_empty()
            || self.author.len() > 150
            || self.description.len() > 2000
            || self.license.trim().is_empty()
            || self.license.len() > 100
            || self.version_code == 0
            || semver::Version::parse(&self.version).is_err()
        {
            return Err("Invalid metadata".into());
        }
        if !CATEGORIES.iter().any(|(id, _)| *id == self.category) {
            return Err(format!("Unsupported category {}", self.category));
        }
        if self.renderer.language != "wgsl"
            || self.renderer.entry_point != "effect"
            || self.renderer.alpha_mode != "premultiplied"
        {
            return Err("Unsupported renderer contract".into());
        }
        if self.passes.is_empty()
            || self.passes.len() > MAX_PASSES
            || self.parameters.len() > MAX_PARAMS
        {
            return Err("Pass or parameter limit exceeded".into());
        }
        let mut ids = BTreeSet::new();
        for p in &self.parameters {
            if p.id == "__sdk_version"
                || !safe_name(&p.id)
                || !ids.insert(&p.id)
                || p.name.trim().is_empty()
                || p.name.len() > 100
                || !p.min.is_finite()
                || !p.max.is_finite()
                || p.min > p.max
                || !p.step.is_finite()
                || p.step <= 0.
                || p.options.len() > 64
            {
                return Err(format!("Invalid parameter {}", p.id));
            }
            p.check(&p.default)?;
        }
        for vals in std::iter::once(&self.new_instance_values)
            .chain(std::iter::once(&self.thumbnail_values))
            .chain(self.presets.iter().map(|p| &p.values))
        {
            self.check_values(vals)?;
        }
        if self.presets.len() > 32 || self.tags.len() > 32 {
            return Err("Metadata list too large".into());
        }
        for pass in &self.passes {
            if !safe_name(&pass.shader)
                || !pass.shader.ends_with(".wgsl")
                || ![1., 0.5, 0.25].contains(&pass.scale)
            {
                return Err("Invalid shader path or scale".into());
            }
        }
        if let Some(t) = &self.thumbnail {
            if !safe_name(t) || thumbnail_format(t).is_none() {
                return Err("Thumbnail must be a relative WebP, JPEG or PNG filename".into());
            }
        }
        Ok(())
    }
    pub fn check_values(&self, vals: &BTreeMap<String, Value>) -> Result<(), String> {
        for (id, v) in vals {
            self.parameters
                .iter()
                .find(|p| &p.id == id)
                .ok_or_else(|| format!("Unknown parameter {id}"))?
                .check(v)?;
        }
        Ok(())
    }
    pub fn instance(&self) -> Effect {
        let mut parameters = self
            .parameters
            .iter()
            .map(|p| (p.id.clone(), p.default.clone()))
            .collect::<BTreeMap<_, _>>();
        parameters.extend(self.new_instance_values.clone());
        parameters.insert("__sdk_version".into(), self.version.clone().into());
        Effect {
            id: crate::state::unique_id("effect"),
            effect_type: format!("{}{}", PREFIX, self.id),
            enabled: true,
            strength: 1.,
            parameters,
            keyframes: BTreeMap::new(),
        }
    }
}
pub fn shader(source: &str) -> Result<String, String> {
    if source.len() > MAX_SOURCE {
        return Err("Shader source too large".into());
    }
    // The user supplies exactly one fragment function. No loops, additional
    // functions, attributes, storage, atomics or barriers. Naga then validates
    // the assembled module (not a string-only pretend compiler).
    if source.contains('@')
        || source
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|t| {
                matches!(
                    t,
                    "loop"
                        | "for"
                        | "while"
                        | "atomic"
                        | "workgroup"
                        | "storage"
                        | "enable"
                        | "requires"
                        | "override"
                        | "discard"
                        | "var"
                        | "textureStore"
                        | "textureLoad"
                        | "binding"
                        | "group"
                        | "diagnostic"
                        | "array"
                        | "struct"
                        | "const"
                        | "alias"
                        | "ptr"
                )
            })
    {
        return Err("SDK v1 restricts shaders to bounded fragment expressions; no loops, globals, storage or attributes".into());
    }
    let code = format!(
        "{}\n{}\n{}",
        include_str!("custom_effects/prelude.wgsl"),
        source,
        include_str!("custom_effects/entry.wgsl")
    );
    let module = naga::front::wgsl::parse_str(&code).map_err(|e| e.emit_to_string(&code))?;
    if module.functions.len() != 4
        || module.global_variables.len() != 4
        || module.entry_points.len() != 2
        || module
            .functions
            .iter()
            .map(|(_, f)| f.expressions.len())
            .sum::<usize>()
            > 2048
    {
        return Err("Shader exceeds the SDK function/resource/expression contract".into());
    }
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|e| format!("{e:?}"))?;
    Ok(code)
}
impl Source {
    pub fn validate(&self) -> Result<(), String> {
        self.manifest.validate()?;
        let mut allowed = BTreeSet::from(["effect.json".to_owned()]);
        for pass in &self.manifest.passes {
            allowed.insert(pass.shader.clone());
            shader(
                std::str::from_utf8(
                    self.files
                        .get(&pass.shader)
                        .ok_or_else(|| format!("Missing {}", pass.shader))?,
                )
                .map_err(|_| "Shader is not UTF-8")?,
            )?;
        }
        if let Some(t) = &self.manifest.thumbnail {
            allowed.insert(t.clone());
            let data = self.files.get(t).ok_or("Missing thumbnail")?;
            let reader = image::ImageReader::with_format(
                std::io::Cursor::new(data),
                thumbnail_format(t).ok_or("Unsupported thumbnail format")?,
            );
            let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
            if w == 0 || h == 0 || w > 1024 || h > 1024 {
                return Err("Thumbnail exceeds 1024px".into());
            }
        }
        if self.files.keys().any(|k| !allowed.contains(k)) {
            return Err("Package includes undeclared file".into());
        }
        Ok(())
    }
}
pub fn render(
    source: &Source,
    image: &RgbaImage,
    instance: &Effect,
    frame: f32,
    fps: f32,
    duration: f32,
) -> Result<RgbaImage, String> {
    gpu::render(source, image, instance, frame, fps, duration)
}
pub fn sample() -> RgbaImage {
    RgbaImage::from_fn(320, 200, |x, y| {
        let (xf, yf) = (x as f32 / 320., y as f32 / 200.);
        let radius = ((xf - 0.5).powi(2) + (yf - 0.5).powi(2)).sqrt();
        if radius > 0.30 && xf > 0.18 && xf < 0.85 && yf > 0.22 && yf < 0.78 {
            image::Rgba([22 + (xf * 45.) as u8, 30 + (yf * 60.) as u8, 55, 255])
        } else if radius > 0.30 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([(255. * xf) as u8, (220. * (1. - yf)) as u8, 190, 255])
        }
    })
}
pub fn thumbnail_format(name: &str) -> Option<image::ImageFormat> {
    if name.ends_with(".webp") {
        Some(image::ImageFormat::WebP)
    } else if name.ends_with(".jpg") || name.ends_with(".jpeg") {
        Some(image::ImageFormat::Jpeg)
    } else if name.ends_with(".png") {
        Some(image::ImageFormat::Png)
    } else {
        None
    }
}
fn straight_rgba(image: &RgbaImage) -> RgbaImage {
    RgbaImage::from_fn(image.width(), image.height(), |x, y| {
        let mut p = image[(x, y)];
        let a = u32::from(p[3]);
        if a > 0 {
            for i in 0..3 {
                p[i] = ((u32::from(p[i]) * 255 + a / 2) / a).min(255) as u8;
            }
        }
        p
    })
}
pub fn png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut b = std::io::Cursor::new(Vec::new());
    straight_rgba(image)
        .write_to(&mut b, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(b.into_inner())
}
pub fn webp(image: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let straight = straight_rgba(image);
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .write_image(
            straight.as_raw(),
            straight.width(),
            straight.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}
pub fn apply_to_layer(s: &mut crate::state::EditorState, id: &str) -> Result<String, String> {
    let source = lookup(id)?;
    // Reject application until the GPU pipeline has rendered a real test frame.
    render(&source, &sample(), &source.manifest.instance(), 0., 30., 1.)?;
    let l = s.selected().ok_or("Select a visual layer")?;
    if matches!(
        l.kind,
        crate::state::LayerKind::Camera
            | crate::state::LayerKind::Group
            | crate::state::LayerKind::Null
    ) || crate::audio::is_audio(l)
    {
        return Err("Effect requires rasterizable visual layer".into());
    }
    s.record_history();
    let e = source.manifest.instance();
    let instance = e.id.clone();
    s.selected_mut().unwrap().effects.push(e);
    s.expanded_effect = Some(instance.clone());
    s.dirty = true;
    Ok(instance)
}
pub fn capabilities() -> Value {
    json!({"apiVersion":1,"language":"wgsl","maxPasses":MAX_PASSES,"maxParameters":MAX_PARAMS,"cpuFallback":false,"gpu":gpu::adapter_info(),"maxPixels":gpu::MAX_PIXELS})
}
thread_local! {static ERROR:std::cell::RefCell<Option<String>>=const{std::cell::RefCell::new(None)};}
pub fn report_error(e: String) {
    ERROR.with(|v| *v.borrow_mut() = Some(e));
}
pub fn take_error() -> Option<String> {
    ERROR.with(|v| v.borrow_mut().take())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn samples() -> Vec<Source> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ExoMotion/effects");
        std::fs::read_dir(root)
            .unwrap()
            .map(|entry| {
                let mut files = BTreeMap::new();
                for file in std::fs::read_dir(entry.unwrap().path()).unwrap() {
                    let f = file.unwrap();
                    files.insert(
                        f.file_name().to_string_lossy().into_owned(),
                        std::fs::read(f.path()).unwrap(),
                    );
                }
                decode(files).unwrap()
            })
            .collect()
    }
    #[test]
    fn validate_all_samples_and_packages() {
        let effects = samples();
        assert_eq!(effects.len(), 15);
        let bytes = package(&effects).unwrap();
        let decoded = unpack(&bytes).unwrap();
        assert_eq!(decoded.len(), 15);
        if let Some(dir) = std::env::var_os("EXOMOTION_SDK_QA_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("ExoMotion-15-Sample-Effects.exoplugins"), &bytes).unwrap();
        }
        for original in effects {
            let other = decoded
                .iter()
                .find(|s| s.manifest.id == original.manifest.id)
                .unwrap();
            assert_eq!(original.files, other.files);
        }
        assert!(shader("fn effect(uv:vec2f)->vec4f {loop {} return vec4f(1.);}").is_err());
        assert!(shader("fn effect(uv:vec2f)->vec4f {return bogus(uv);}").is_err());
        assert!(shader(
            "fn extra()->f32{return 1.;} fn effect(uv:vec2f)->vec4f {return vec4f(extra());}"
        )
        .is_err());
    }
    #[test]
    fn package_layouts() {
        use std::io::Write;
        let all = samples();
        let one = &all[0];
        let two = &all[1];
        for (prefix, collection) in [
            ("", false),
            ("folder", false),
            ("effects", true),
            ("roots", true),
            ("ExoMotion/effects", true),
        ] {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
            for src in if collection {
                vec![one, two]
            } else {
                vec![one]
            } {
                for (name, data) in &src.files {
                    let path = match prefix {
                        "" => name.clone(),
                        "folder" | "roots" => format!("{}/{name}", src.manifest.folder_name),
                        _ => format!("{prefix}/{}/{name}", src.manifest.folder_name),
                    };
                    z.start_file(path, zip::write::FileOptions::default())
                        .unwrap();
                    z.write_all(data).unwrap();
                }
            }
            assert_eq!(
                unpack(&z.finish().unwrap().into_inner()).unwrap().len(),
                if collection { 2 } else { 1 }
            );
        }
    }
    #[test]
    fn reject_traversal() {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        use std::io::Write;
        z.start_file("../effect.json", zip::write::FileOptions::default())
            .unwrap();
        z.write_all(b"{}").unwrap();
        assert!(unpack(&z.finish().unwrap().into_inner()).is_err());
    }
    #[test]
    #[ignore = "requires real wgpu adapter"]
    fn render_every_sample() {
        let info = capabilities();
        eprintln!("{info}");
        assert_eq!(info["gpu"]["available"], true);
        let src = sample();
        let path = std::env::var_os("EXOMOTION_SDK_QA_DIR").map(std::path::PathBuf::from);
        if let Some(p) = &path {
            std::fs::create_dir_all(p).unwrap();
            src.save(p.join("original.png")).unwrap();
        }
        for source in samples() {
            let e = source.manifest.instance();
            let start = std::time::Instant::now();
            let image = render(&source, &src, &e, 13., 30., 1.)
                .unwrap_or_else(|e| panic!("{} {e}", source.manifest.id));
            let cold = start.elapsed();
            let start = std::time::Instant::now();
            let again = render(&source, &src, &e, 13., 30., 1.).unwrap();
            let warm = start.elapsed();
            assert_eq!(image, again);
            let changed = src
                .pixels()
                .zip(image.pixels())
                .filter(|(a, b)| a != b)
                .count();
            eprintln!(
                "{} changed={changed} first_ms={:.2} warm_ms={:.2}",
                source.manifest.name,
                cold.as_secs_f64() * 1000.,
                warm.as_secs_f64() * 1000.
            );
            assert!(changed > 100, "{} no visible result", source.manifest.id);
            assert!(image
                .pixels()
                .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
            if let Some(p) = &path {
                image
                    .save(p.join(format!("{}.png", source.manifest.folder_name)))
                    .unwrap();
            }
        }
    }
}
