//! Native GPU finishing for the software-rasterized spatial scene.
//! The WGSL shader operates on the actual scene camera-depth and HDR emitter mask.

use eframe::{egui::Color32, wgpu as w};
use serde::{Deserialize, Serialize};
use std::{
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

const MAX_PIXELS: usize = 1024 * 1024;
const SHADER: &str = include_str!("advanced_finish.wgsl");

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    pub ao: f32,
    pub ao_radius: f32,
    pub dof: f32,
    pub focus_distance: f32,
    pub fog_density: f32,
    /// Amount of view-local, ray-integrated heterogeneous density (0..1).
    /// Requires nonzero fog_density; 0 preserves the cheaper uniform medium.
    pub volume: f32,
    pub fog_start: f32,
    pub fog_color: [u8; 3],
    pub bloom: f32,
    pub exposure: f32,
    pub aces: bool,
    pub vignette: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            ao: 0.45,
            ao_radius: 0.18,
            dof: 0.0,
            focus_distance: 3.0,
            fog_density: 0.05,
            volume: 0.0,
            fog_start: 0.7,
            fog_color: [132, 162, 194],
            bloom: 0.7,
            exposure: 0.0,
            aces: true,
            vignette: 0.15,
        }
    }
}
impl Settings {
    pub(crate) fn validate(self) -> Result<Self, String> {
        for (name, value, lo, hi) in [
            ("ao", self.ao, 0., 1.),
            ("ao_radius", self.ao_radius, 0.01, 5.),
            ("dof", self.dof, 0., 1.),
            ("focus_distance", self.focus_distance, 0.01, 100.),
            ("fog_density", self.fog_density, 0., 10.),
            ("volume", self.volume, 0., 1.),
            ("fog_start", self.fog_start, 0., 100.),
            ("bloom", self.bloom, 0., 2.),
            ("exposure", self.exposure, -4., 4.),
            ("vignette", self.vignette, 0., 1.),
        ] {
            if !value.is_finite() || !(lo..=hi).contains(&value) {
                return Err(format!("Finish {name} must be finite, {lo}..={hi}"));
            }
        }
        Ok(self)
    }
    fn uniform(self, side: u32) -> [f32; 16] {
        let linear = |x: u8| {
            let c = f32::from(x) / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        [
            side as f32,
            side as f32,
            self.ao,
            self.ao_radius,
            self.dof,
            self.focus_distance,
            self.fog_density,
            self.fog_start,
            linear(self.fog_color[0]),
            linear(self.fog_color[1]),
            linear(self.fog_color[2]),
            self.bloom,
            self.exposure.exp2(),
            if self.aces { 1. } else { 0. },
            self.vignette,
            self.volume,
        ]
    }
}
/// Compact controls shared by the native scene inspector; a single return value
/// indicates whether the project settings were changed (for undo/history).
pub(crate) fn controls(ui: &mut eframe::egui::Ui, settings: &mut Settings) -> bool {
    use eframe::egui::Slider;
    let before = *settings;
    ui.add(Slider::new(&mut settings.ao, 0.0..=1.0).text("Depth occlusion"));
    ui.add(
        Slider::new(&mut settings.ao_radius, 0.01..=5.0)
            .logarithmic(true)
            .text("AO radius"),
    );
    ui.add(Slider::new(&mut settings.dof, 0.0..=1.0).text("Lens blur"));
    ui.add(
        Slider::new(&mut settings.focus_distance, 0.01..=100.0)
            .logarithmic(true)
            .text("Focus distance"),
    );
    ui.add(Slider::new(&mut settings.fog_density, 0.0..=10.0).text("Distance fog density"));
    ui.add(Slider::new(&mut settings.fog_start, 0.0..=100.0).text("Fog start"));
    ui.add(Slider::new(&mut settings.volume, 0.0..=1.0).text("Layered volume"))
        .on_hover_text("8-step view-local unshadowed medium; requires fog density. Not world-space shadowed fog.");

    ui.horizontal(|ui| {
        ui.label("Fog color");
        ui.color_edit_button_srgb(&mut settings.fog_color);
    });
    ui.add(Slider::new(&mut settings.bloom, 0.0..=2.0).text("Emissive bloom"));
    ui.add(Slider::new(&mut settings.exposure, -4.0..=4.0).text("Exposure EV"));
    ui.checkbox(&mut settings.aces, "ACES-inspired filmic curve");
    ui.add(Slider::new(&mut settings.vignette, 0.0..=1.0).text("Vignette"));
    *settings != before
}
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Report {
    pub adapter: String,
    pub backend: &'static str,
    pub pixels: usize,
    pub elapsed_ms: f64,
    pub emissive_pixels: usize,
    pub bloom_passes: u8,
}
static GPU_COOLDOWN: LazyLock<Mutex<Option<(Instant, String)>>> =
    LazyLock::new(|| Mutex::new(None));
fn gpu_cooldown_error() -> Option<String> {
    let mut cooldown = GPU_COOLDOWN.lock().ok()?;
    if let Some((until, err)) = cooldown.as_ref() {
        if Instant::now() < *until {
            return Some(err.clone());
        }
    }
    *cooldown = None;
    None
}
fn remember_gpu_failure(error: &str) {
    if let Ok(mut cooldown) = GPU_COOLDOWN.lock() {
        *cooldown = Some((Instant::now() + Duration::from_secs(3), error.to_owned()));
    }
}
static LAST_REPORT: LazyLock<Mutex<Option<serde_json::Value>>> = LazyLock::new(|| Mutex::new(None));
pub(crate) fn last_report() -> Option<serde_json::Value> {
    LAST_REPORT.lock().ok().and_then(|v| v.clone())
}
pub(crate) fn adapter_info() -> serde_json::Value {
    let mut v = match gpu_cooldown_error() {
        Some(err) => serde_json::json!({"available":false,"error":err,"retry_cooldown":true}),
        None => {
            let info = crate::custom_effects::shared_adapter_info();
            if let Some(err) = info.get("error").and_then(|v| v.as_str()) {
                remember_gpu_failure(err);
            }
            info
        }
    };
    if let Some(obj) = v.as_object_mut() {
        obj.insert(
            "last_render".into(),
            last_report().unwrap_or(serde_json::Value::Null),
        );
        obj.insert("max_pixels".into(), serde_json::json!(MAX_PIXELS));
    }
    v
}
struct Pipelines {
    layout: w::BindGroupLayout,
    extract: w::RenderPipeline,
    blur_h: w::RenderPipeline,
    blur_v: w::RenderPipeline,
    finish: w::RenderPipeline,
}
static PIPELINES: LazyLock<Mutex<Option<Pipelines>>> = LazyLock::new(|| Mutex::new(None));
impl Pipelines {
    fn create(device: &w::Device) -> Result<Self, String> {
        let internal = device.push_error_scope(w::ErrorFilter::Internal);
        let oom = device.push_error_scope(w::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(w::ErrorFilter::Validation);
        let tex = |binding| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::FRAGMENT,
            ty: w::BindingType::Texture {
                sample_type: w::TextureSampleType::Float { filterable: false },
                view_dimension: w::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("Native spatial finish"),
            entries: &[
                tex(0),
                tex(1),
                tex(2),
                tex(3),
                w::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Buffer {
                        ty: w::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Native spatial finish"),
            source: w::ShaderSource::Wgsl(SHADER.into()),
        });
        let pl = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: Some("Native spatial finish"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry, format| {
            device.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: w::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(w::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &[Some(w::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: w::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                cache: None,
                multiview_mask: None,
            })
        };
        let p = Self {
            layout: layout.clone(),
            extract: pipeline("fs_extract", w::TextureFormat::Rgba16Float),
            blur_h: pipeline("fs_blur_h", w::TextureFormat::Rgba16Float),
            blur_v: pipeline("fs_blur_v", w::TextureFormat::Rgba16Float),
            finish: pipeline("fs_finish", w::TextureFormat::Rgba8Unorm),
        };
        let validation = pollster::block_on(validation.pop());
        let oom = pollster::block_on(oom.pop());
        let internal = pollster::block_on(internal.pop());
        if let Some(e) = validation.or(oom).or(internal) {
            return Err(format!("Finish GPU shader compile: {e}"));
        }
        Ok(p)
    }
}
fn extent(side: u32) -> w::Extent3d {
    w::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    }
}
fn tex(
    device: &w::Device,
    label: &str,
    side: u32,
    format: w::TextureFormat,
    usage: w::TextureUsages,
) -> w::Texture {
    device.create_texture(&w::TextureDescriptor {
        label: Some(label),
        size: extent(side),
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
fn upload(queue: &w::Queue, t: &w::Texture, bytes: &[u8], bpp: u32) {
    queue.write_texture(
        t.as_image_copy(),
        bytes,
        w::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(t.width() * bpp),
            rows_per_image: None,
        },
        extent(t.width()),
    );
}
fn pass(
    encoder: &mut w::CommandEncoder,
    target: &w::TextureView,
    pipeline: &w::RenderPipeline,
    bind: &w::BindGroup,
) {
    let mut p = encoder.begin_render_pass(&w::RenderPassDescriptor {
        color_attachments: &[Some(w::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: w::Operations {
                load: w::LoadOp::Clear(w::Color::TRANSPARENT),
                store: w::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    p.set_pipeline(pipeline);
    p.set_bind_group(0, bind, &[]);
    p.draw(0..3, 0..1);
}
/// Positive linear camera distance in scene units; invalid depths become background.
/// Emitters are RGB linear radiance times strength encoded at alpha*4.
/// Mutates pixels only after successful shader compilation, submission and readback.
pub(crate) fn finish(
    pixels: &mut [Color32],
    depth: &[f32],
    emission: Option<&[[u8; 4]]>,
    size: usize,
    settings: Settings,
) -> Result<Report, String> {
    let result = render(pixels, depth, emission, size, settings);
    if let Ok(mut last) = LAST_REPORT.lock() {
        *last = Some(match &result {
            Ok(r) => serde_json::json!({"success":true,"report":r}),
            Err(e) => serde_json::json!({"success":false,"backend":"unavailable","error":e}),
        });
    }
    result
}
fn render(
    pixels: &mut [Color32],
    depth: &[f32],
    emission: Option<&[[u8; 4]]>,
    size: usize,
    settings: Settings,
) -> Result<Report, String> {
    let settings = settings.validate()?;
    let n = size
        .checked_mul(size)
        .filter(|n| *n > 0 && *n <= MAX_PIXELS)
        .ok_or("Native finish exceeds bounded 1024x1024 render budget")?;
    if pixels.len() != n || depth.len() != n || emission.is_some_and(|v| v.len() != n) {
        return Err("Native finish input dimensions do not match".into());
    }
    let side = size as u32;
    let mut emissive_count = 0;
    if let Some(e) = emission {
        emissive_count = e
            .iter()
            .zip(pixels.iter())
            .filter(|(e, p)| e[3] > 0 && p.a() > 0)
            .count();
    }
    let bloom = emissive_count > 0 && settings.bloom > 0.;
    let start = Instant::now();
    if let Some(error) = gpu_cooldown_error() {
        return Err(format!("Native GPU finishing in retry cooldown: {error}"));
    }
    let gpu_result = crate::custom_effects::with_device(|device, queue, adapter| {
        if side > device.limits().max_texture_dimension_2d {
            return Err("Native finish exceeds GPU adapter texture size".into());
        }
        let mut pipelines = PIPELINES
            .lock()
            .map_err(|_| "Native finish pipeline lock unavailable")?;
        if pipelines.is_none() {
            *pipelines = Some(Pipelines::create(device)?);
        }
        let p = pipelines
            .as_ref()
            .ok_or("Native finish pipelines unavailable")?;
        let internal = device.push_error_scope(w::ErrorFilter::Internal);
        let oom = device.push_error_scope(w::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(w::ErrorFilter::Validation);
        let result = (|| -> Result<Vec<u8>, String> {
            let sampled = w::TextureUsages::COPY_DST | w::TextureUsages::TEXTURE_BINDING;
            let rt = w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING;
            let src = tex(
                device,
                "Finish scene color",
                side,
                w::TextureFormat::Rgba8Unorm,
                sampled,
            );
            let color_bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_array()).collect();
            upload(queue, &src, &color_bytes, 4);
            let d = tex(
                device,
                "Finish scene depth",
                side,
                w::TextureFormat::R32Float,
                sampled,
            );
            let depth_bytes: Vec<u8> = depth
                .iter()
                .flat_map(|v| {
                    if v.is_finite() && *v > 0. {
                        v.min(1.0e6).to_le_bytes()
                    } else {
                        (-1.0f32).to_le_bytes()
                    }
                })
                .collect();
            upload(queue, &d, &depth_bytes, 4);
            let e = tex(
                device,
                "Finish HDR emissive mask",
                if emissive_count > 0 { side } else { 1 },
                w::TextureFormat::Rgba8Unorm,
                sampled,
            );
            if emissive_count > 0 {
                let em_bytes: Vec<u8> = emission
                    .ok_or("Missing emissive texture")?
                    .iter()
                    .flat_map(|e| *e)
                    .collect();
                upload(queue, &e, &em_bytes, 4);
            } else {
                upload(queue, &e, &[0; 4], 4);
            }
            let dummy = tex(
                device,
                "Finish dummy bloom",
                1,
                w::TextureFormat::Rgba16Float,
                sampled,
            );
            upload(queue, &dummy, &[0; 8], 8);
            let (sv, dv, ev, zero) = (
                src.create_view(&Default::default()),
                d.create_view(&Default::default()),
                e.create_view(&Default::default()),
                dummy.create_view(&Default::default()),
            );
            let uniform = device.create_buffer(&w::BufferDescriptor {
                label: Some("Native finish uniform"),
                size: 64,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let settings_bytes: Vec<u8> = settings
                .uniform(side)
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect();
            queue.write_buffer(&uniform, 0, &settings_bytes);
            let bind = |b: &w::TextureView| {
                device.create_bind_group(&w::BindGroupDescriptor {
                    label: Some("Native finish inputs"),
                    layout: &p.layout,
                    entries: &[
                        w::BindGroupEntry {
                            binding: 0,
                            resource: w::BindingResource::TextureView(&sv),
                        },
                        w::BindGroupEntry {
                            binding: 1,
                            resource: w::BindingResource::TextureView(&dv),
                        },
                        w::BindGroupEntry {
                            binding: 2,
                            resource: w::BindingResource::TextureView(&ev),
                        },
                        w::BindGroupEntry {
                            binding: 3,
                            resource: w::BindingResource::TextureView(b),
                        },
                        w::BindGroupEntry {
                            binding: 4,
                            resource: uniform.as_entire_binding(),
                        },
                    ],
                })
            };
            let out = tex(
                device,
                "Native finished pixels",
                side,
                w::TextureFormat::Rgba8Unorm,
                w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
            );
            let outv = out.create_view(&Default::default());
            let mut enc = device.create_command_encoder(&Default::default());
            // Quarter-resolution intermediate pair, no unbounded pyramids.
            if bloom {
                let q = side.div_ceil(4);
                let a = tex(
                    device,
                    "Native bloom A",
                    q,
                    w::TextureFormat::Rgba16Float,
                    rt,
                );
                let b = tex(
                    device,
                    "Native bloom B",
                    q,
                    w::TextureFormat::Rgba16Float,
                    rt,
                );
                let av = a.create_view(&Default::default());
                let bv = b.create_view(&Default::default());
                pass(&mut enc, &av, &p.extract, &bind(&zero));
                pass(&mut enc, &bv, &p.blur_h, &bind(&av));
                pass(&mut enc, &av, &p.blur_v, &bind(&bv));
                pass(&mut enc, &outv, &p.finish, &bind(&av));
            } else {
                pass(&mut enc, &outv, &p.finish, &bind(&zero));
            }
            let stride = (side * 4).div_ceil(256) * 256;
            let buf = device.create_buffer(&w::BufferDescriptor {
                label: Some("Native finish readback"),
                size: u64::from(stride) * u64::from(side),
                usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            enc.copy_texture_to_buffer(
                out.as_image_copy(),
                w::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: w::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: None,
                    },
                },
                extent(side),
            );
            let submission = queue.submit([enc.finish()]);
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            buf.map_async(w::MapMode::Read, .., move |r| {
                let _ = tx.send(r);
            });
            device
                .poll(w::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(Duration::from_secs(10)),
                })
                .map_err(|e| format!("Native finish GPU wait: {e}"))?;
            rx.recv_timeout(Duration::from_secs(1))
                .map_err(|_| "Native finish readback timed out")?
                .map_err(|e| e.to_string())?;
            let data = buf.get_mapped_range(..).map_err(|e| e.to_string())?;
            let bytes = data
                .chunks_exact(stride as usize)
                .flat_map(|r| r[..(side * 4) as usize].iter().copied())
                .collect();
            drop(data);
            buf.unmap();
            Ok(bytes)
        })();
        let verr = pollster::block_on(validation.pop());
        let oerr = pollster::block_on(oom.pop());
        let ierr = pollster::block_on(internal.pop());
        if let Some(err) = verr.or(oerr).or(ierr) {
            return Err(format!("Native finish GPU: {err}"));
        }
        Ok((result?, adapter.to_string()))
    });
    let (bytes, adapter) = match gpu_result {
        Ok(value) => value,
        Err(error) => {
            remember_gpu_failure(&error);
            return Err(error);
        }
    };
    if bytes.len() != n * 4 {
        return Err("Native finish returned incorrect pixel count".into());
    }
    for (p, c) in pixels.iter_mut().zip(bytes.chunks_exact(4)) {
        let a = p.a();
        *p = if a == 0 {
            Color32::TRANSPARENT
        } else {
            Color32::from_rgba_premultiplied(c[0].min(a), c[1].min(a), c[2].min(a), a)
        };
    }
    Ok(Report {
        adapter,
        backend: "native-wgpu",
        pixels: n,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.,
        emissive_pixels: emissive_count,
        bloom_passes: if bloom { 3 } else { 0 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn neutral() -> Settings {
        Settings {
            ao: 0.,
            dof: 0.,
            fog_density: 0.,
            bloom: 0.,
            aces: false,
            vignette: 0.,
            ..Default::default()
        }
    }
    #[test]
    fn invalid_input_preserves_frame() {
        let mut px = vec![Color32::RED; 4];
        let before = px.clone();
        assert!(finish(&mut px, &[1.], None, 2, neutral()).is_err());
        assert!(finish(
            &mut px,
            &[1.; 4],
            None,
            2,
            Settings {
                bloom: f32::NAN,
                ..neutral()
            }
        )
        .is_err());
        assert_eq!(px, before);
    }
    #[test]
    #[ignore = "Requires actual WGPU adapter; run separately to verify GPU output"]
    fn actual_gpu_depth_emission_and_alpha() {
        let side = 96;
        let n = side * side;
        let mut base = vec![Color32::from_rgb(48, 48, 48); n];
        base[0] = Color32::TRANSPARENT;
        base[1] = Color32::from_rgba_premultiplied(50, 20, 10, 128);
        let mut depth = vec![3.; n];
        for row in depth.chunks_exact_mut(side) {
            row[..side / 2].fill(1.);
        }
        depth[0] = f32::INFINITY;
        let mut emission = vec![[0; 4]; n];
        for y in 44..52 {
            for x in 44..52 {
                emission[y * side + x] = [255, 128, 30, 255];
            }
        }
        let mut direct = base.clone();
        let report = finish(&mut direct, &depth, Some(&emission), side, neutral())
            .expect("GPU finish failed");
        assert_eq!(report.emissive_pixels, 64);
        assert_eq!(report.bloom_passes, 0);
        assert!(direct[48 * side + 48].r() > 220);
        assert_eq!(direct[0], Color32::TRANSPARENT);
        assert_eq!(direct[1].a(), 128);
        let mut glow = base.clone();
        let r = finish(
            &mut glow,
            &depth,
            Some(&emission),
            side,
            Settings {
                bloom: 1.,
                ..neutral()
            },
        )
        .unwrap();
        assert_eq!(r.bloom_passes, 3);
        assert!(glow[48 * side + 55].r() > direct[48 * side + 55].r() + 10);
        assert_eq!(glow[0], Color32::TRANSPARENT);
        let mut fog = base;
        finish(
            &mut fog,
            &depth,
            None,
            side,
            Settings {
                fog_density: 0.8,
                fog_start: 0.,
                fog_color: [40, 80, 255],
                ..neutral()
            },
        )
        .unwrap();
        assert!(fog[40 * side + 70].b() > fog[40 * side + 20].b() + 20);
        // Depth occlusion must darken only locally near a shallow crease.
        let mut crease = vec![Color32::from_rgb(140, 140, 140); n];
        let mut crease_depth = vec![1.1; n];
        for row in crease_depth.chunks_exact_mut(side) {
            row[..side / 2].fill(1.0);
        }
        finish(
            &mut crease,
            &crease_depth,
            None,
            side,
            Settings {
                ao: 1.0,
                ao_radius: 0.3,
                ..neutral()
            },
        )
        .unwrap();
        let edge_min = (48..54).map(|x| crease[48 * side + x].r()).min().unwrap();
        assert!(
            edge_min < crease[48 * side + 85].r(),
            "AO must darken nearby depth step"
        );
        // A true lens pass should mix same-depth neighboring radiance, but
        // a focused frame should preserve the high-contrast test pattern.
        let striped: Vec<Color32> = (0..n)
            .map(|i| {
                if i % 2 == 0 {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                }
            })
            .collect();
        let flat = vec![3.0; n];
        let mut focused = striped.clone();
        finish(
            &mut focused,
            &flat,
            None,
            side,
            Settings {
                dof: 1.0,
                focus_distance: 3.0,
                ..neutral()
            },
        )
        .unwrap();
        assert_eq!(focused, striped);
        let mut blurred = striped;
        finish(
            &mut blurred,
            &flat,
            None,
            side,
            Settings {
                dof: 1.0,
                focus_distance: 30.0,
                ..neutral()
            },
        )
        .unwrap();
        let blur_center = blurred[48 * side + 49].r();
        assert!(
            (35..=245).contains(&blur_center),
            "DOF must mix the high-frequency neighboring colors: {blur_center}"
        );
        let flat = vec![3.0; n];
        let mut uniform_fog = vec![Color32::from_rgb(48, 48, 48); n];
        let fog_settings = Settings {
            fog_density: 0.7,
            fog_start: 0.,
            fog_color: [126, 175, 255],
            ..neutral()
        };
        finish(&mut uniform_fog, &flat, None, side, fog_settings).unwrap();
        assert_eq!(uniform_fog[24 * side + 48], uniform_fog[72 * side + 48]);
        let mut volume_fog = vec![Color32::from_rgb(48, 48, 48); n];
        finish(
            &mut volume_fog,
            &flat,
            None,
            side,
            Settings {
                volume: 1.0,
                ..fog_settings
            },
        )
        .unwrap();
        assert!(
            volume_fog[72 * side + 48].b() > volume_fog[24 * side + 48].b() + 5,
            "Layered depth ray integration must vary with ray height"
        );
        let mut grade = vec![Color32::from_rgb(176, 176, 176); n];
        finish(
            &mut grade,
            &flat,
            None,
            side,
            Settings {
                aces: true,
                vignette: 1.0,
                ..neutral()
            },
        )
        .unwrap();
        assert!(grade[48 * side + 48].r() > grade[0].r() + 10);
        println!("GPU proof: {r:?}");
    }
}
