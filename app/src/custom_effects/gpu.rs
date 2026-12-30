use super::*;
use eframe::wgpu as w;
use std::sync::{LazyLock, Mutex};
use std::{collections::VecDeque, time::Duration};
pub const MAX_PIXELS: u64 = 4_194_304;
struct Runtime {
    device: w::Device,
    queue: w::Queue,
    layout: w::BindGroupLayout,
    pipelines: VecDeque<(String, w::RenderPipeline)>,
    info: String,
}
static GPU: LazyLock<Mutex<Option<Runtime>>> = LazyLock::new(|| Mutex::new(None));
fn initialize() -> Result<Runtime, String> {
    pollster::block_on(async {
        let instance =
            w::Instance::new(w::InstanceDescriptor::new_without_display_handle().with_env());
        let adapter = instance
            .request_adapter(&w::RequestAdapterOptions {
                power_preference: w::PowerPreference::LowPower,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("No compatible GPU adapter: {e}"))?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&w::DeviceDescriptor {
                label: Some("ExoMotion custom effects"),
                required_limits: w::Limits::downlevel_defaults(),
                memory_hints: w::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let tex = |binding| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::FRAGMENT,
            ty: w::BindingType::Texture {
                sample_type: w::TextureSampleType::Float { filterable: true },
                view_dimension: w::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("SDK v1"),
            entries: &[
                tex(0),
                tex(1),
                w::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: w::ShaderStages::FRAGMENT,
                    ty: w::BindingType::Sampler(w::SamplerBindingType::Filtering),
                    count: None,
                },
                w::BindGroupLayoutEntry {
                    binding: 3,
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
        Ok(Runtime {
            device,
            queue,
            layout,
            pipelines: Default::default(),
            info: format!(
                "{} / {:?} / {:?}",
                info.name, info.backend, info.device_type
            ),
        })
    })
}
fn with_gpu<T>(f: impl FnOnce(&mut Runtime) -> Result<T, String>) -> Result<T, String> {
    let mut gpu = GPU.lock().map_err(|_| "GPU runtime unavailable")?;
    if gpu.is_none() {
        *gpu = Some(initialize()?);
    }
    f(gpu.as_mut().unwrap())
}
pub fn adapter_info() -> Value {
    match with_gpu(|g| Ok(g.info.clone())) {
        Ok(info) => json!({"available":true,"adapter":info}),
        Err(e) => json!({"available":false,"error":e}),
    }
}
fn pipeline(g: &mut Runtime, source: &str) -> Result<w::RenderPipeline, String> {
    if let Some(i) = g.pipelines.iter().position(|(k, _)| k == source) {
        let p = g.pipelines.remove(i).unwrap();
        let result = p.1.clone();
        g.pipelines.push_front(p);
        return Ok(result);
    }
    let code = shader(source)?;
    let scope = g.device.push_error_scope(w::ErrorFilter::Validation);
    let module = g.device.create_shader_module(w::ShaderModuleDescriptor {
        label: Some("SDK fragment"),
        source: w::ShaderSource::Wgsl(code.into()),
    });
    let layout = g
        .device
        .create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&g.layout)],
            immediate_size: 0,
        });
    let p = g
        .device
        .create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("SDK effect"),
            layout: Some(&layout),
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(w::ColorTargetState {
                    format: w::TextureFormat::Rgba8Unorm,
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
        });
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(format!("GPU shader compile: {e}"));
    }
    g.pipelines.push_front((source.to_owned(), p.clone()));
    g.pipelines.truncate(24);
    Ok(p)
}
fn extent(w: u32, h: u32) -> w::Extent3d {
    w::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}
fn texture(g: &Runtime, w: u32, h: u32) -> w::Texture {
    g.device.create_texture(&w::TextureDescriptor {
        label: Some("SDK intermediate"),
        size: extent(w, h),
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format: w::TextureFormat::Rgba8Unorm,
        usage: w::TextureUsages::COPY_DST
            | w::TextureUsages::TEXTURE_BINDING
            | w::TextureUsages::RENDER_ATTACHMENT
            | w::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}
fn values(e: &Effect, p: &Parameter, frame: f32) -> [f32; 4] {
    let f = crate::motion_effects::value;
    let mut out = [0.; 4];
    if let Some(a) = p.default.as_array() {
        for (i, v) in a.iter().enumerate().take(4) {
            let d = v.as_f64().unwrap_or(0.) as f32;
            // Use the existing scalar interpolation for every vector component.
            let mut part = e.clone();
            part.parameters.insert(
                p.id.clone(),
                e.parameters
                    .get(&p.id)
                    .and_then(|v| v.get(i))
                    .cloned()
                    .unwrap_or_else(|| v.clone()),
            );
            if let Some(keys) = part.keyframes.get_mut(&p.id) {
                for k in keys {
                    k.value = k.value.get(i).cloned().unwrap_or_else(|| v.clone());
                }
            }
            out[i] = f(&part, &p.id, frame, d).clamp(p.min, p.max);
        }
    } else {
        let d = p
            .default
            .as_f64()
            .map(|v| v as f32)
            .or_else(|| p.default.as_bool().map(|b| u8::from(b) as f32))
            .unwrap_or(0.);
        out[0] = f(e, &p.id, frame, d);
        if p.kind == "enum" {
            out[0] = out[0]
                .round()
                .clamp(0., p.options.len().saturating_sub(1) as f32)
        } else if p.kind == "boolean" {
            out[0] = if out[0] >= 0.5 { 1. } else { 0. }
        } else if p.kind == "integer" {
            out[0] = out[0].round().clamp(p.min, p.max)
        } else {
            out[0] = out[0].clamp(p.min, p.max)
        }
    }
    out
}
pub fn render(
    s: &Source,
    src: &RgbaImage,
    e: &Effect,
    frame: f32,
    fps: f32,
    duration: f32,
) -> Result<RgbaImage, String> {
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Custom effect exceeds 4M pixel budget; lower preview resolution".into());
    }
    with_gpu(|g| {
        if w > g.device.limits().max_texture_dimension_2d
            || h > g.device.limits().max_texture_dimension_2d
        {
            return Err("Texture exceeds adapter limit".into());
        }
        let original = texture(g, w, h);
        g.queue.write_texture(
            original.as_image_copy(),
            src.as_raw(),
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: None,
            },
            extent(w, h),
        );
        let orig_view = original.create_view(&Default::default());
        let sampler = g.device.create_sampler(&w::SamplerDescriptor {
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let mut current = original.clone();
        let mut uniform = [0f32; 72];
        uniform[4..8].copy_from_slice(&[w as f32, h as f32, duration, 0.]);
        for (i, p) in s.manifest.parameters.iter().enumerate() {
            uniform[8 + i * 4..12 + i * 4].copy_from_slice(&values(e, p, frame));
        }
        for (i, pass) in s.manifest.passes.iter().enumerate() {
            let pipe = pipeline(
                g,
                std::str::from_utf8(&s.files[&pass.shader]).map_err(|_| "Shader encoding")?,
            )?;
            let pw = ((w as f32 * pass.scale).round() as u32).max(1);
            let ph = ((h as f32 * pass.scale).round() as u32).max(1);
            uniform[..4].copy_from_slice(&[pw as f32, ph as f32, frame / fps.max(1.), frame]);
            uniform[7] = i as f32;
            let buffer = g.device.create_buffer(&w::BufferDescriptor {
                label: None,
                size: 288,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bytes = uniform
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .collect::<Vec<_>>();
            g.queue.write_buffer(&buffer, 0, &bytes);
            let scope = g.device.push_error_scope(w::ErrorFilter::Validation);
            let target = texture(g, pw, ph);
            let target_view = target.create_view(&Default::default());
            let view = current.create_view(&Default::default());
            let bind = g.device.create_bind_group(&w::BindGroupDescriptor {
                label: None,
                layout: &g.layout,
                entries: &[
                    w::BindGroupEntry {
                        binding: 0,
                        resource: w::BindingResource::TextureView(&view),
                    },
                    w::BindGroupEntry {
                        binding: 1,
                        resource: w::BindingResource::TextureView(&orig_view),
                    },
                    w::BindGroupEntry {
                        binding: 2,
                        resource: w::BindingResource::Sampler(&sampler),
                    },
                    w::BindGroupEntry {
                        binding: 3,
                        resource: buffer.as_entire_binding(),
                    },
                ],
            });
            let mut encoder = g.device.create_command_encoder(&Default::default());
            {
                let mut p = encoder.begin_render_pass(&w::RenderPassDescriptor {
                    color_attachments: &[Some(w::RenderPassColorAttachment {
                        view: &target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: w::Operations {
                            load: w::LoadOp::Clear(w::Color::TRANSPARENT),
                            store: w::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                p.set_pipeline(&pipe);
                p.set_bind_group(0, &bind, &[]);
                p.draw(0..3, 0..1);
            }
            g.queue.submit([encoder.finish()]);
            if let Some(err) = pollster::block_on(scope.pop()) {
                return Err(format!("GPU rendering: {err}"));
            }
            current = target;
        }
        let (w2, h2) = (current.width(), current.height());
        let stride = (w2 * 4).div_ceil(256) * 256;
        let buf = g.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: u64::from(stride) * u64::from(h2),
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = g.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            current.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buf,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            extent(w2, h2),
        );
        let index = g.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        buf.map_async(w::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        g.device
            .poll(w::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|e| format!("GPU timed out: {e}"))?;
        rx.recv_timeout(Duration::from_secs(1))
            .map_err(|_| "GPU readback timed out")?
            .map_err(|e| e.to_string())?;
        let data = buf.get_mapped_range(..).map_err(|e| e.to_string())?;
        let out = data
            .chunks_exact(stride as usize)
            .flat_map(|r| r[..(w2 * 4) as usize].iter().copied())
            .collect::<Vec<_>>();
        drop(data);
        buf.unmap();
        let img = RgbaImage::from_raw(w2, h2, out).ok_or("Invalid GPU readback")?;
        Ok(if (w2, h2) == (w, h) {
            img
        } else {
            image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
        })
    })
}
