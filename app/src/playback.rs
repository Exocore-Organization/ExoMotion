//! Live viewport limits. The offline renderer never runs this controller.
pub(crate) mod images;
use crate::state::EditorState;
use eframe::egui;
use exomotion_health::{Device, Memory, Pressure, Runtime, Tier, MIN_MIB};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Quality {
    #[default]
    Auto,
    Full,
    Half,
    Quarter,
}
impl Quality {
    pub fn dimensions(self, size: [u32; 2], level: u8) -> [u32; 2] {
        let divisor = match self {
            Self::Auto => 1 << level.min(2),
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
        };
        size.map(|v| v.div_ceil(divisor).max(1))
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Full => "Full",
            Self::Half => "½",
            Self::Quarter => "¼",
        }
    }
}
pub(crate) fn image_limit(ctx: &egui::Context) -> u32 {
    resolution(ctx).map_or(2048, |[w, h]| w.max(h).min(4096))
}

pub fn resolution(ctx: &egui::Context) -> Option<[u32; 2]> {
    ctx.data(|d| d.get_temp(egui::Id::unique("preview-resolution")))
}
#[test]
fn preview_sizes() {
    let size = [1920, 1080];
    assert_eq!(Quality::Full.dimensions(size, 2), size);
    assert_eq!(Quality::Half.dimensions(size, 0), [960, 540]);
    assert_eq!(Quality::Quarter.dimensions(size, 0), [480, 270]);
    assert_eq!(Quality::Auto.dimensions(size, 2), [480, 270]);
    assert_eq!(Quality::Quarter.dimensions([1, 1], 0), [1, 1]);
}
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    pub pixels: f32,
    pub taps: usize,
}
impl Budget {
    pub fn for_context(ctx: &egui::Context) -> Option<Self> {
        ctx.data(|d| d.get_temp(egui::Id::unique("interactive-filters")))
    }
}

#[derive(Default)]
pub(crate) struct Meter {
    playing: bool,
    frames: usize,
    elapsed: f32,
    fps: Option<f32>,
    level: u8,
    fast_windows: u8,
    health: Runtime,
    device: Device,
    gpu_name: String,
    target_mib: u32,
    hot: bool,
    os_low: bool,
}

impl Meter {
    fn measure(&mut self, dt: f32, playing: bool) {
        if !playing || !self.playing {
            self.frames = 0;
            self.elapsed = 0.;
            self.fps = None;
            self.fast_windows = 0;
        } else if dt.is_finite() && dt > 0. {
            self.elapsed += dt;
            self.frames += 1;
            if self.elapsed >= 0.45 {
                let fps = self.frames as f32 / self.elapsed;
                self.fps = Some(fps);
                self.frames = 0;
                self.elapsed = 0.;
                // Back off quickly, increase detail only after sustained headroom.
                if fps < 42. {
                    self.level = (self.level + 1).min(2);
                    self.fast_windows = 0;
                } else if fps > 56. {
                    self.fast_windows += 1;
                    if self.fast_windows >= 5 {
                        self.level = self.level.saturating_sub(1);
                        self.fast_windows = 0;
                    }
                } else {
                    self.fast_windows = 0;
                }
            }
        }
        self.playing = playing;
    }
    pub fn configure(&mut self, device: Device, gpu_name: String) {
        self.device = device;
        self.gpu_name = gpu_name;
    }

    pub fn sample(&mut self, ctx: &egui::Context, requested: Option<u32>) -> bool {
        let sampled = self.health.poll_with(std::time::Instant::now(), || {
            let memory = Memory::sample();
            #[cfg(target_os = "android")]
            if let Some([total, available, low, hot]) = crate::android::preview_health() {
                self.hot = hot != 0;
                self.os_low = low != 0;
                if total > 0 && (0..=total).contains(&available) {
                    return Memory {
                        total: Some(total as u64),
                        available: Some(available as u64),
                        ..memory
                    };
                }
            }
            memory
        });
        let target = self
            .device
            .target_mib(self.health.memory().total, requested);
        if !sampled && target == self.target_mib {
            return false;
        }
        self.target_mib = target;
        self.health.set_target(target);
        let pressure = self.pressure();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("memory-pressure"), pressure));
        crate::gallery::trim(ctx, pressure);
        pressure == Pressure::High
    }

    fn pressure(&self) -> Pressure {
        if self.os_low {
            Pressure::High
        } else {
            self.health.pressure()
        }
    }

    fn tier(&self) -> Tier {
        self.device.tier(self.health.memory().total)
    }

    pub fn frame_cache_bytes(&self) -> usize {
        // Budget includes the texture payload, even on shared memory GPUs.
        let mib = match self.pressure() {
            Pressure::High => 0,
            Pressure::Elevated => 8,
            Pressure::Normal if self.hot => 8,
            Pressure::Normal if self.tier() == Tier::Economy => 24,
            Pressure::Normal if self.device.mobile => 64,
            Pressure::Normal => 160,
        };
        (mib.min(self.target_mib / 12) as usize) << 20
    }

    pub fn constrained(&self) -> bool {
        self.hot
            || self.tier() == Tier::Economy
            || self.target_mib < 384
            || self.pressure() == Pressure::High
    }

    pub fn settings(&self, ui: &mut egui::Ui, requested: &mut Option<u32>) {
        let memory = self.health.memory();
        let max = self.device.max_mib(memory.total);
        let auto = self.device.target_mib(memory.total, None);
        let target = self.device.target_mib(memory.total, *requested);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            ui.spacing_mut().interact_size.y = 36.;
            ui.label(egui::RichText::new("Preview RAM budget").strong().size(14.));
            let label = |mib: u32| {
                if mib >= 1024 && mib.is_multiple_of(1024) {
                    format!("{} GiB", mib / 1024)
                } else {
                    format!("{mib} MiB")
                }
            };
            let automatic = format!("Auto  ·  {}", label(auto));
            egui::ComboBox::from_id_salt("memory-budget")
                .width(ui.available_width())
                .selected_text(if requested.is_none() {
                    automatic.clone()
                } else {
                    label(target)
                })
                .show_ui(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 36.;
                    ui.selectable_value(requested, None, automatic);
                    // Geometric choices keep the list short on large workstations.
                    let mut base = MIN_MIB;
                    while base < max {
                        for n in [base, base.saturating_add(base / 2)] {
                            if n < max {
                                ui.selectable_value(requested, Some(n), label(n));
                            }
                        }
                        base = base.saturating_mul(2);
                    }
                    ui.selectable_value(requested, Some(max), format!("{}  ·  Max", label(max)));
                });
            {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Custom limit");
                    // Keep the edit local while dragging. Committing to the
                    // settings file on every pointer move forces disk syncs.
                    let id = ui.make_persistent_id("memory-draft");
                    let mut value = ui.data_mut(|d| d.remove_temp::<u32>(id)).unwrap_or(target);
                    let response = ui.add(
                        egui::DragValue::new(&mut value)
                            .range(MIN_MIB..=max)
                            .update_while_editing(false)
                            .speed(16.)
                            .suffix(" MiB"),
                    );
                    if response.dragged() {
                        ui.data_mut(|d| d.insert_temp(id, value));
                    } else if response.changed() || response.drag_stopped() {
                        *requested = Some(value);
                    }
                });
            }
            ui.weak(format!("{} – {} MiB  ·  Tap to type", MIN_MIB, max));
            let caption = |s: String| egui::RichText::new(s).size(12.).weak();
            if self.device.threads > 0 {
                ui.label(caption(format!(
                    "{:?}  ·  {} CPU threads",
                    self.tier(),
                    self.device.threads
                )));
            }
            if let Some(bytes) = memory.total {
                ui.label(caption(format!(
                    "{:.1} GiB usable RAM",
                    bytes as f64 / 1073741824.
                )));
            }
            if !self.gpu_name.is_empty() {
                ui.add(
                    egui::Label::new(egui::RichText::new(&self.gpu_name).size(12.).weak())
                        .truncate(),
                )
                .on_hover_text(&self.gpu_name);
            }
            if let Some(bytes) = self.device.vram_bytes {
                ui.label(caption(format!(
                    "{:.1} GiB local GPU memory",
                    bytes as f64 / 1073741824.
                )));
            }
            if let Some((rss, peak)) = memory.resident.zip(memory.peak) {
                ui.label(caption(format!(
                    "Now {} MiB  ·  Peak {} MiB",
                    rss >> 20,
                    peak >> 20
                )));
            }
            if self.hot {
                ui.label("Device hot · Preview reduced");
            }
            ui.label(caption(
                "Soft limit for preview and caches. Export quality stays the same.".into(),
            ));
        });
    }

    fn floor(&self) -> u8 {
        match self.pressure() {
            _ if self.hot || self.target_mib < 256 => 2,
            _ if self.tier() == Tier::Economy => 2,
            Pressure::Normal if self.target_mib < 512 => 1,
            Pressure::Normal => 0,
            Pressure::Elevated => 1,
            Pressure::High => 2,
        }
    }
    fn budget(&self, interactive: bool, low: bool) -> Budget {
        let floor = self.floor();
        if interactive {
            match if low { 2 } else { self.level.max(floor) } {
                0 if self.tier() == Tier::Performance && self.target_mib >= 768 => Budget {
                    pixels: 320_000.,
                    taps: 8,
                },
                0 => Budget {
                    pixels: 220_000.,
                    taps: 6,
                },
                1 => Budget {
                    pixels: 124_000.,
                    taps: 4,
                },
                _ => Budget {
                    pixels: 68_000.,
                    taps: 3,
                },
            }
        } else if low || floor == 2 || self.constrained() {
            Budget {
                pixels: 300_000.,
                taps: 8,
            }
        } else {
            Budget {
                pixels: 1_048_576.,
                taps: 16,
            }
        }
    }

    pub fn begin(
        &mut self,
        ctx: &egui::Context,
        dt: f32,
        playing: bool,
        mode: Quality,
        size: [u32; 2],
        show: bool,
    ) {
        self.measure(dt, playing);
        // A responsive UI can hide a saturated composition worker. Count slow
        // render completions as backpressure, without changing explicit modes.
        let latency =
            ctx.data_mut(|d| d.remove_temp::<f32>(egui::Id::unique("composition-latency")));
        if playing && mode == Quality::Auto && latency.is_some_and(|s| s > 1. / 30.) {
            self.level = (self.level + 1).min(2);
            self.fast_windows = 0;
        }
        let drag = ctx.input(|i| i.pointer.is_decidedly_dragging());
        // Keep the adaptive level across pause and seek. Jumping back to full
        // on every tap restarted video decoders and invalidated the frame cache.
        let level = self.floor().max(self.level);
        let interactive = playing || drag;
        let dims = mode.dimensions(size, level);
        let mut budget = self.budget(interactive, mode == Quality::Quarter);
        let area = dims[0] as f32 * dims[1] as f32;
        // Quarter and Auto retain the cheaper interactive filter ceiling.
        if matches!(mode, Quality::Full | Quality::Half) && self.pressure() == Pressure::Normal {
            budget.pixels = area.min(if self.constrained() {
                2_097_152.
            } else {
                8_388_608.
            });
        } else {
            budget.pixels = budget.pixels.min(area);
        }
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("preview-resolution"), dims);
            d.insert_temp(egui::Id::unique("preview-mode"), mode);
        });
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("interactive-filters"), budget));
        let memory = self.health.memory();
        let key = egui::Id::unique("playback-meter");
        ctx.data_mut(|d| {
            if show {
                d.insert_temp(key, (self.fps, memory.resident.zip(memory.peak)));
            } else {
                d.remove::<(Option<f32>, Option<(u64, u64)>)>(key);
            }
        });
    }
}

pub(crate) fn overlay(painter: &egui::Painter, origin: egui::Pos2) {
    type Info = (Option<f32>, Option<(u64, u64)>);
    let Some((fps, mem)) = painter
        .ctx()
        .data(|d| d.get_temp::<Info>(egui::Id::unique("playback-meter")))
    else {
        return;
    };
    let mut label = fps.map_or_else(|| "— FPS".into(), |f| format!("{f:.0} FPS"));
    if let Some([w, h]) = resolution(painter.ctx()) {
        label.push_str(&format!("   {w}×{h}"));
    }
    if let Some((rss, peak)) = mem {
        label.push_str(&format!("   {} MiB   Peak {} MiB", rss >> 20, peak >> 20));
    }
    match pressure(painter.ctx()) {
        Pressure::Normal => {}
        Pressure::Elevated => label.push_str("   Saving RAM"),
        Pressure::High => label.push_str("   Low RAM"),
    }
    let galley = painter.layout_no_wrap(
        label,
        crate::theme::font_semibold(11.),
        egui::Color32::WHITE,
    );
    let rect = egui::Rect::from_min_size(origin, galley.size() + egui::vec2(14., 8.));
    if painter.clip_rect().contains_rect(rect) {
        painter.rect_filled(rect, 5., egui::Color32::from_black_alpha(182));
        painter.galley(origin + egui::vec2(7., 4.), galley, egui::Color32::WHITE);
    }
}
pub(crate) fn pressure(ctx: &egui::Context) -> Pressure {
    ctx.data(|d| d.get_temp(egui::Id::unique("memory-pressure")))
        .unwrap_or_default()
}

#[test]
fn meter_ignores_idle_and_recovers_after_sustained_headroom() {
    let mut meter = Meter::default();
    meter.measure(15., true);
    for _ in 0..15 {
        meter.measure(1. / 25., true);
    }
    assert_eq!(meter.level, 1);
    assert!((meter.fps.unwrap() - 25.).abs() < 0.01);
    for _ in 0..170 {
        meter.measure(1. / 60., true);
    }
    assert_eq!(meter.level, 0);
    meter.measure(1., false);
    assert!(meter.fps.is_none());
}

#[test]
fn preview_budget_follows_device_and_manual_changes_with_stats_off() {
    let mut meter = Meter::default();
    let ctx = egui::Context::default();
    meter.configure(
        Device {
            threads: 12,
            graphics: exomotion_health::Graphics::Discrete,
            texture_side: 8192,
            ..Default::default()
        },
        "test gpu".into(),
    );
    meter
        .health
        .poll_with(std::time::Instant::now(), || Memory {
            total: Some(128 << 30),
            resident: Some(600 << 20),
            ..Default::default()
        });
    assert!(!meter.sample(&ctx, None));
    assert_eq!(meter.budget(true, false).taps, 8);
    assert_eq!(meter.budget(true, true).taps, 3);
    assert!(meter.sample(&ctx, Some(512)));
    assert_eq!(pressure(&ctx), Pressure::High);
    assert!(meter.constrained());
    assert_eq!(meter.budget(true, false).taps, 3);
    assert!(!meter.sample(&ctx, Some(768)));
    assert_eq!(meter.budget(true, false).taps, 4);
    assert!(!meter.sample(&ctx, None));
    meter.hot = true;
    assert_eq!(meter.budget(true, false).taps, 3);
}

// Media payloads in layers and tracks are Arc-backed. Skip the serialized
// layer tree, history, thumbnails and other editor-only metadata.
pub(crate) fn snapshot(s: &EditorState) -> impl FnOnce() -> EditorState + Send + use<> {
    let p = &s.project;
    let mut project = exomotion_shared::project::Project::new(
        p.id.clone(),
        p.title.clone(),
        p.width,
        p.height,
        p.frame_rate,
    );
    project.duration_frames = p.duration_frames;
    for k in [crate::state::BACKGROUND_METADATA_KEY, "exoalign.fonts"] {
        if let Some(value) = p.metadata.get(k) {
            project.metadata.insert(k.into(), value.clone());
        }
    }
    let media = p.media.clone();
    let tracks = p.tracks.clone();
    let layers = s.layers.clone();
    let group_path = s.group_path.clone();
    let selected_layer = s.selected_layer.clone();
    let markers = s.markers.clone();
    let playhead_sec = s.playhead_sec;
    let duration_sec = s.duration_sec;
    let view = (s.camera_view, s.null_preview, s.null_solo);
    let fog_settings = s.fog_settings;
    let fog = s.fog;
    let fov = s.fov;
    let camera_distance = s.camera_distance;
    let focus_blur = s.focus_blur;
    let focus_distance = s.focus_distance;
    let depth_of_field = s.depth_of_field;
    let blur_strength = s.blur_strength;
    move || {
        let mut copy = EditorState::new(project, None);
        copy.project.media = media;
        copy.project.tracks = tracks;
        copy.layers = layers;
        copy.group_path = group_path;
        copy.selected_layer = selected_layer;
        copy.markers = markers;
        copy.playhead_sec = playhead_sec;
        copy.duration_sec = duration_sec;
        (copy.camera_view, copy.null_preview, copy.null_solo) = view;
        copy.fog_settings = fog_settings;
        copy.fog = fog;
        copy.fov = fov;
        copy.camera_distance = camera_distance;
        copy.focus_blur = focus_blur;
        copy.focus_distance = focus_distance;
        copy.depth_of_field = depth_of_field;
        copy.blur_strength = blur_strength;
        copy.tab = crate::state::InspectorTab::Browser;
        copy
    }
}

#[test]
fn low_mode_limits_live_work_and_auto_keeps_reduced_size_while_paused() {
    let mut meter = Meter {
        target_mib: 1024,
        ..Default::default()
    };
    meter.device.threads = 8;
    let ctx = egui::Context::default();
    for _ in 0..30 {
        meter.begin(&ctx, 1. / 20., true, Quality::Auto, [1920, 1080], false);
    }
    assert_eq!(resolution(&ctx), Some([480, 270]));
    meter.begin(&ctx, 0., false, Quality::Auto, [1920, 1080], false);
    assert_eq!(resolution(&ctx), Some([480, 270]));
    meter.begin(&ctx, 0., true, Quality::Quarter, [3840, 2160], false);
    assert!(Budget::for_context(&ctx).unwrap().pixels <= 68_000.);
    assert_eq!(resolution(&ctx), Some([960, 540]));
    meter.device.constrained = true;
    meter.level = 0;
    meter.begin(&ctx, 0., false, Quality::Auto, [1920, 1080], false);
    assert_eq!(resolution(&ctx), Some([480, 270]));
}

#[test]
fn existing_photo_and_fill_resize_back_to_full_without_changing_source() {
    use crate::state::LayerKind;
    use exomotion_shared::project::{FrameRate, Project};
    let ctx = egui::Context::default();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("chart.png");
    image::RgbaImage::from_pixel(640, 360, image::Rgba([180, 52, 36, 255]))
        .save(&path)
        .unwrap();
    let mut s = EditorState::new(
        Project::new(
            "test",
            "Test",
            640,
            360,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        ),
        None,
    );
    s.add_layer(LayerKind::Media, "Photo", "Rectangle", egui::Color32::WHITE);
    let l = &mut s.layers[0];
    l.source = Some(path.to_str().unwrap().into());
    l.fill_media_source = l.source.clone();
    let keys = [l.id.clone(), crate::state::fill_preview_key(&l.id)];
    for k in &keys {
        let t = ctx.load_texture(
            k,
            egui::ColorImage::filled([640, 360], egui::Color32::RED),
            Default::default(),
        );
        s.image_previews.insert(k.clone(), (t, [640, 360]));
    }
    for mode in [Quality::Quarter, Quality::Half, Quality::Full] {
        Meter::default().begin(&ctx, 0., false, mode, [640, 360], false);
        let expected = mode.dimensions([640, 360], 0).map(|v| v as usize);
        let start = std::time::Instant::now();
        loop {
            s.preview_images.poll(
                &ctx,
                &s.layers,
                &mut s.image_previews,
                &mut s.preview_frames,
                false,
            );
            if keys
                .iter()
                .all(|k| s.image_previews[k].0.resolution() == expected)
            {
                break;
            }
            assert!(start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        for k in &keys {
            assert_eq!(s.image_previews[k].1, [640, 360]);
        }
    }
}
