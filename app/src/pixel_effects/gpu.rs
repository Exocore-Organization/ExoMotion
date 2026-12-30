//! Optional graphics-only preview path. Export and unaccelerated stacks use
//! the same sample coordinates in kernels.rs. No production GPU readbacks.
use super::*;
use eframe::{egui_wgpu::RenderState, wgpu as w};
use std::sync::{Arc, Mutex, OnceLock};
type Pipeline = Arc<OnceLock<w::RenderPipeline>>;
struct Pool {
    state: RenderState,
    pipe: Pipeline,
    started: bool,
    slots: Vec<Slot>,
}
struct Slot {
    used: u64,
    tex: [w::Texture; 3],
    views: [w::TextureView; 3],
    uniform: [w::Buffer; 2],
    binding: [w::BindGroup; 2],
    id: TextureId,
    passes: usize,
}
fn key() -> egui::Id {
    egui::Id::unique("wgpu-filter-pool")
}
pub(crate) fn install(ctx: &egui::Context, state: &RenderState) {
    let info = state.adapter.get_info();
    if info.backend != w::Backend::Vulkan || info.device_type == w::DeviceType::Cpu {
        return;
    }
    let pool = Pool {
        state: state.clone(),
        pipe: Arc::default(),
        started: false,
        slots: vec![],
    };
    ctx.data_mut(|d| d.insert_temp(key(), Arc::new(Mutex::new(pool))));
}
fn pipeline(device: &w::Device) -> w::RenderPipeline {
    let shader = device.create_shader_module(w::ShaderModuleDescriptor {
        label: Some("ExoMotion filters"),
        source: w::ShaderSource::Wgsl(include_str!("filters.wgsl").into()),
    });
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: Some("layer pixels"),
        layout: None,
        vertex: w::VertexState {
            module: &shader,
            entry_point: Some("triangle"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(w::FragmentState {
            module: &shader,
            entry_point: Some("filter_pixel"),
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
        multiview_mask: None,
        cache: None,
    })
}
impl Slot {
    fn new(
        rs: &RenderState,
        pipeline: &w::RenderPipeline,
        size: w::Extent3d,
        passes: usize,
    ) -> Self {
        let device = &rs.device;
        let tex = std::array::from_fn(|_| {
            device.create_texture(&w::TextureDescriptor {
                label: Some("effect intermediate"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: w::TextureFormat::Rgba8Unorm,
                usage: w::TextureUsages::TEXTURE_BINDING
                    | w::TextureUsages::COPY_DST
                    | w::TextureUsages::RENDER_ATTACHMENT
                    | w::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        });
        let views = std::array::from_fn(|i| tex[i].create_view(&Default::default()));
        let uniform = std::array::from_fn(|_| {
            device.create_buffer(&w::BufferDescriptor {
                label: Some("effect parameters"),
                size: 16,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let binding = std::array::from_fn(|i| {
            device.create_bind_group(&w::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    w::BindGroupEntry {
                        binding: 0,
                        resource: w::BindingResource::TextureView(&views[i]),
                    },
                    w::BindGroupEntry {
                        binding: 1,
                        resource: uniform[i].as_entire_binding(),
                    },
                ],
            })
        });
        let id = rs.renderer.write().register_native_texture(
            device,
            &views[passes],
            w::FilterMode::Linear,
        );
        Self {
            tex,
            views,
            uniform,
            binding,
            id,
            passes,
            used: u64::MAX,
        }
    }
    fn draw(
        &self,
        rs: &RenderState,
        pipe: &w::RenderPipeline,
        src: &RgbaImage,
        params: &[[f32; 4]],
    ) {
        let queue = &rs.queue;
        queue.write_texture(
            self.tex[0].as_image_copy(),
            src.as_raw(),
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(src.width() * 4),
                rows_per_image: None,
            },
            self.tex[0].size(),
        );
        let mut encoder = rs.device.create_command_encoder(&Default::default());
        for (i, p) in params.iter().enumerate() {
            let mut buf = [0u8; 16];
            for (dst, v) in buf.as_chunks_mut::<4>().0.iter_mut().zip(p) {
                dst.copy_from_slice(&v.to_le_bytes());
            }
            queue.write_buffer(&self.uniform[i], 0, &buf);
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &self.views[i + 1],
                    depth_slice: None,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::TRANSPARENT),
                        store: w::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &self.binding[i], &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

pub(crate) fn preview(
    ctx: &egui::Context,
    src: &RgbaImage,
    layer: &Layer,
    frame: f32,
    g: Grid,
) -> Option<TextureId> {
    if layer.effects.iter().any(|e| {
        e.enabled && e.strength > 0. && e.effect_type.starts_with(crate::custom_effects::PREFIX)
    }) {
        return None;
    }
    let mut stack = layer
        .effects
        .iter()
        .filter(|e| e.enabled && e.strength > 0. && stage(fx::key(e)) == Some(Stage::Raster));
    let e = stack.next()?;
    if e.strength != 1. || stack.next().is_some() || src.len() > 4 * 1024 * 1024 {
        return None;
    }
    let mut params = [[0.; 4]; 2];
    let passes = match fx::key(e) {
        "exposure" => {
            params[0] = [
                fx::value(e, "exposure", frame, 0.).clamp(-4., 4.).exp2(),
                fx::value(e, "gamma", frame, 1.).clamp(0.01, 10.).recip(),
                fx::value(e, "offset", frame, 0.),
                0.,
            ];
            1
        }
        "boxblur" => {
            let r = g.canvas * (0.1 * fx::value(e, "strength", frame, 0.15).clamp(0., 2.));
            if r.max_elem() > 32. {
                return None;
            }
            params = [[r.x, 0., 0., 1.], [r.y, 0., 0., 2.]];
            2
        }
        _ => return None,
    };
    let pool = ctx.data(|d| d.get_temp::<Arc<Mutex<Pool>>>(key()))?;
    let mut pool = pool.try_lock().ok()?;
    if !pool.started {
        pool.started = true;
        let device = pool.state.device.clone();
        let pipe = pool.pipe.clone();
        let _ = std::thread::Builder::new()
            .name("effect-pipeline".into())
            .spawn(move || {
                let _ = pipe.set(pipeline(&device));
            });
    }
    let Pool {
        state, pipe, slots, ..
    } = &mut *pool;
    let pipe = pipe.get()?;
    let now = ctx.cumulative_frame_nr();
    let size = w::Extent3d {
        width: src.width(),
        height: src.height(),
        depth_or_array_layers: 1,
    };
    let index = slots
        .iter()
        .position(|s| s.used != now && s.passes == passes && s.tex[0].size() == size)
        .or_else(|| {
            if slots.len() == 2 {
                let i = slots.iter().position(|s| s.used != now)?;
                state
                    .renderer
                    .write()
                    .free_texture(&slots.swap_remove(i).id);
            }
            slots.push(Slot::new(state, pipe, size, passes));
            Some(slots.len() - 1)
        })?;
    let slot = &mut slots[index];
    slot.used = now;
    slot.draw(state, pipe, src, &params[..passes]);
    Some(slot.id)
}

#[test]
#[ignore = "needs wgpu hardware or software adapter"]
fn gpu_matches_premultiplied_cpu_reference() {
    let rs = pollster::block_on(async {
        let cfg = eframe::egui_wgpu::WgpuConfiguration::default();
        let instance = cfg.wgpu_setup.new_instance().await;
        RenderState::create(&cfg, &instance, None, Default::default())
            .await
            .unwrap()
    });
    let pipeline = pipeline(&rs.device);
    let size = w::Extent3d {
        width: 64,
        height: 32,
        depth_or_array_layers: 1,
    };
    let src = RgbaImage::from_fn(64, 32, |x, y| {
        let a = if x < 4 {
            0
        } else if y < 13 {
            128
        } else {
            255
        };
        Rgba([(x * 3) as u8 & a, (y * 5) as u8 & a, 64.min(a), a])
    });
    for passes in 1..=2 {
        let slot = Slot::new(&rs, &pipeline, size, passes);
        let mut expected = src.clone();
        if passes == 1 {
            slot.draw(&rs, &pipeline, &src, &[[2., 0.5, 0.05, 0.]]);
            for pixel in expected.pixels_mut() {
                let a = pixel[3] as f32;
                if a > 0. {
                    for i in 0..3 {
                        pixel[i] =
                            (((pixel[i] as f32 / a + 0.05).sqrt() * 2.).min(1.) * a).round() as u8;
                    }
                }
            }
        } else {
            slot.draw(
                &rs,
                &pipeline,
                &src,
                &[[4.2, 0., 0., 1.], [1.7, 0., 0., 2.]],
            );
            expected = super::kernels::rectangular(&src, egui::vec2(4.2, 1.7));
        }
        let buf = rs.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: 8192,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = rs.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            slot.tex[passes].as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buf,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: None,
                },
            },
            size,
        );
        rs.queue.submit([encoder.finish()]);
        buf.map_async(w::MapMode::Read, .., |r| r.unwrap());
        rs.device.poll(w::PollType::wait_indefinitely()).unwrap();
        let bytes = buf.get_mapped_range(..).unwrap();
        assert_eq!(bytes.len(), expected.len());
        assert!(
            bytes
                .iter()
                .zip(expected.as_raw())
                .all(|(a, b)| a.abs_diff(*b) <= 1),
            "pass {passes}"
        );
    }
}
