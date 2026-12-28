//! Isolated sibling compositing for backdrop-dependent operations. Capture only
//! during a frame with a visible adjustment. Never include editor overlays.
use super::{fx, kernels, stage, Effect, Grid, Layer, RgbaImage, Stage};
use eframe::egui::{self, ColorImage, Pos2, Rect, TextureHandle, Vec2};
use std::{collections::HashMap, sync::Arc};

fn capture_id() -> egui::Id {
    egui::Id::unique("compositing-backdrop")
}
pub(crate) fn capturing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(capture_id()).unwrap_or_default())
}
pub(crate) fn needed(l: &Layer) -> bool {
    !l.is_group
        && l.effects
            .iter()
            .any(|e| e.enabled && e.strength > 0. && stage(fx::key(e)) == Some(Stage::Backdrop))
}
pub(crate) struct Scene {
    image: RgbaImage,
    grid: Grid,
    stage: Rect,
    scale: f32,
    parent: bool,
}
impl Scene {
    pub fn new(ctx: &egui::Context, stage: Rect, design_width: f32, fps: f32) -> Self {
        let parent = capturing(ctx);
        let full = ctx.data_mut(|d| {
            d.insert_temp(capture_id(), true);
            d.get_temp::<bool>(egui::Id::unique("effect-export"))
                .unwrap_or(false)
        });
        let limit = if full { 8192. } else { 2048. };
        let budget = if full {
            12_582_912.
        } else {
            crate::playback::Budget::for_context(ctx).map_or(2_097_152., |b| b.pixels)
        };
        let scale = ctx
            .pixels_per_point()
            .min(limit / stage.size().max_elem())
            .min((budget / stage.area()).sqrt());
        let canvas = (stage.size() * scale).ceil().max(Vec2::splat(1.));
        let grid = Grid {
            canvas,
            origin: Vec2::ZERO,
            unit: canvas.x / design_width.max(1.),
            content: Rect::from_min_size(Pos2::ZERO, canvas),
            fps,
        };
        Self {
            image: RgbaImage::new(canvas.x as u32, canvas.y as u32),
            grid,
            stage,
            scale,
            parent,
        }
    }
    pub fn blank(&self) -> RgbaImage {
        RgbaImage::new(self.image.width(), self.image.height())
    }
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        l: &Layer,
        previews: &HashMap<String, (TextureHandle, [u32; 2])>,
        mesh: egui::Mesh,
        mask: Option<&mut RgbaImage>,
    ) {
        let id = mesh.texture_id;
        let source = if l.is_group && id != egui::TextureId::default() {
            previews
                .iter()
                .find(|(_, v)| v.0.id() == id)
                .and_then(|(key, _)| crate::state::find_layer(&l.children, key))
                .unwrap_or(l)
        } else {
            l
        };
        self.paint_leaf(ctx, source, mesh, mask);
    }
    pub fn paint_leaf(
        &mut self,
        ctx: &egui::Context,
        source: &Layer,
        mut mesh: egui::Mesh,
        mask: Option<&mut RgbaImage>,
    ) -> Rect {
        for v in &mut mesh.vertices {
            v.pos = ((v.pos - self.stage.min) * self.scale).to_pos2();
        }
        let bounds = mesh.calc_bounds().intersect(self.grid.content);
        if !bounds.is_positive() {
            return Rect::NOTHING;
        }
        let texture = if let Some(white) = super::solid_texture(&mesh) {
            white
        } else if let Some(texture) = super::source(ctx, source, mesh.texture_id) {
            texture
        } else {
            return Rect::NOTHING;
        };
        let target = mask.unwrap_or(&mut self.image);
        for t in mesh.indices.as_chunks::<3>().0 {
            crate::export::raster(
                target,
                &texture,
                self.grid.content,
                t.map(|i| mesh.vertices[i as usize]),
            );
        }
        bounds
    }
    // Consume just the dirty rectangle, clearing it for the next instance.
    pub fn blend_copy(
        &mut self,
        mask: &mut RgbaImage,
        bounds: Rect,
        blend: impl Fn([f32; 3], [f32; 3]) -> [f32; 3],
    ) {
        for y in bounds.top().floor() as u32..bounds.bottom().ceil() as u32 {
            for x in bounds.left().floor() as u32..bounds.right().ceil() as u32 {
                let src = std::mem::replace(&mut mask[(x, y)], image::Rgba([0; 4]));
                if src[3] == 0 {
                    continue;
                }
                let dst = &mut self.image[(x, y)];
                if dst[3] == 0 {
                    *dst = src;
                    continue;
                }
                // Blend unassociated colors only in the overlap. Preserve
                // the two uncovered portions in premultiplied source-over.
                let [r, g, b, sa] = kernels::straight(src);
                let [u, v, w, da] = kernels::straight(*dst);
                let mixed = blend([r, g, b], [u, v, w]);
                for i in 0..3 {
                    dst[i] = (src[i] as f32 * (1. - da)
                        + dst[i] as f32 * (1. - sa)
                        + mixed[i] * sa * da * 255.)
                        .round() as u8;
                }
                dst[3] = (src[3] as f32 + dst[3] as f32 * (1. - sa)).round() as u8;
            }
        }
    }
    pub fn composite(&mut self, mask: &mut RgbaImage, l: &Layer, t: f32) {
        super::apply_stack(
            mask,
            l,
            (t - l.start_sec) * self.grid.fps,
            self.grid,
            Some(&self.image),
            32,
        );
        for (p, src) in self.image.pixels_mut().zip(mask.pixels()) {
            let retain = 1. - src[3] as f32 / 255.;
            for i in 0..4 {
                p[i] = (src[i] as f32 + p[i] as f32 * retain).round() as u8;
            }
        }
    }
    pub fn finish(self, painter: &egui::Painter) {
        let ctx = painter.ctx();
        let data = Arc::new(ColorImage::from_rgba_premultiplied(
            [self.image.width() as usize, self.image.height() as usize],
            self.image.as_raw(),
        ));
        let tex = ctx.load_texture(
            "backdrop",
            egui::ImageData::Color(data.clone()),
            egui::TextureOptions::LINEAR,
        );
        crate::frame_cache::retain(ctx, &tex);
        if self.parent {
            super::remember(ctx, tex.id(), data);
        }
        // The source layers have already been multiplied by any group opacity.
        egui::Painter::new(ctx.clone(), painter.layer_id(), painter.clip_rect()).image(
            tex.id(),
            self.stage,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            egui::Color32::WHITE,
        );
        ctx.data_mut(|d| {
            d.insert_temp(capture_id(), self.parent);
        });
    }
}

// Interpolate between increasing box radii using the chosen unassociated
// channel. Keep only the two levels of the current interval in memory.
pub(super) fn filter(mask: &mut RgbaImage, scene: &RgbaImage, e: &Effect, frame: f32, g: Grid) {
    if matches!(
        fx::key(e),
        "displacementmap" | "polardisplacement" | "glass" | "ominoglass"
    ) {
        return super::optics::backdrop(mask, scene, e, frame, g);
    }
    if fx::key(e) == "liquidglass" {
        return super::legacy_warp::liquid_glass(mask, scene, e, frame, g);
    }
    if matches!(fx::key(e), "difference" | "differencematte") {
        return super::legacy_color::backdrop(mask, scene, e, frame);
    }
    if fx::key(e) == "bumpmap2" {
        super::lighting::surface(mask, scene, e, frame, g);
        return;
    }
    if fx::key(e) == "magnifybackground" {
        let mut bounds = Rect::NOTHING;
        for (x, y, p) in mask.enumerate_pixels() {
            if p[3] > 0 {
                bounds.extend_with(Pos2::new(x as f32, y as f32));
            }
        }
        if !bounds.is_finite() {
            return;
        }
        let center = bounds.center().to_vec2();
        let scale = fx::value(e, "scale", frame, 1.).clamp(0.01, 50.);
        let linear = fx::value(e, "sample", frame, 1.) >= 0.5;
        let original = (fx::value(e, "scaleMask", frame, 0.) >= 0.5).then(|| mask.clone());
        for (x, y, p) in mask.enumerate_pixels_mut() {
            if original.is_none() && p[3] == 0 {
                continue;
            }
            let q = center + (Vec2::new(x as f32, y as f32) - center) / scale;
            let at = if linear { q } else { q.round() };
            let bg = kernels::sample(scene, at);
            let a = original
                .as_ref()
                .map_or(p[3] as f32, |src| kernels::sample(src, at)[3])
                / 255.;
            *p = kernels::bytes(std::array::from_fn(|i| {
                kernels::mix(p[i] as f32, bg[i] * a, e.strength.clamp(0., 1.))
            }));
        }
        return;
    }
    if fx::key(e) == "fringeclean" {
        super::matte::fringe(mask, scene, e, frame, g);
        return;
    }
    let mix = e.strength.clamp(0., 1.);
    let val = |k, d| fx::value(e, k, frame, d);
    let copy = fx::key(e) == "backdrop";
    let fill = if copy {
        val("fill", 0.).clamp(0., 1.)
    } else {
        0.
    };
    let channel = val("channel", 0.) as usize;
    let max = if copy {
        0.
    } else {
        val("strength", 0.35).clamp(0., 1.) * g.canvas.min_elem() * 0.1
    };
    let levels = (max.ceil() as usize).clamp(1, 6);
    if copy || max == 0. {
        for (m, b) in mask.pixels_mut().zip(scene.pixels()) {
            let opacity = m[3] as f32 / 255.;
            for i in 0..4 {
                m[i] = kernels::mix(m[i] as f32, b[i] as f32 * opacity, mix * (1. - fill)).round()
                    as u8;
            }
        }
        return;
    }
    let mut prev = None;
    // Store interval indices independently. Once a pixel has been filtered
    // its new color must never feed back into the coverage mask.
    let weights: Vec<u8> = mask
        .pixels()
        .map(|m| {
            if m[3] == 0 {
                return 0;
            }
            let v = match channel {
                1..=3 => m[channel - 1] as f32 / m[3] as f32,
                4 => m[3] as f32 / 255.,
                _ => {
                    (0.299 * m[0] as f32 + 0.587 * m[1] as f32 + 0.114 * m[2] as f32) / m[3] as f32
                }
            };
            (v * 255.).round() as u8
        })
        .collect();
    for j in 0..levels {
        let next = (max > 0.).then(|| {
            kernels::rectangular(scene, Vec2::splat(max * (j + 1) as f32 / levels as f32))
        });
        let low = prev.as_ref().unwrap_or(scene);
        let high = next.as_ref().unwrap_or(scene);
        for (((m, &weight), a), b) in mask
            .pixels_mut()
            .zip(&weights)
            .zip(low.pixels())
            .zip(high.pixels())
        {
            if m[3] == 0 {
                continue;
            }
            let t = weight as f32 / 255. * levels as f32;
            if (t as usize).min(levels - 1) != j {
                continue;
            }
            let opacity = m[3] as f32 / 255.;
            for i in 0..4 {
                let c = kernels::mix(a[i] as f32, b[i] as f32, t - j as f32) * opacity;
                m[i] = kernels::mix(m[i] as f32, c, mix * (1. - fill)).round() as u8;
            }
        }
        prev = next;
    }
}
