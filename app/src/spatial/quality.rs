//! Device-local preview controls shared by the 3D workspace and timeline.
//! Offline renderers create their own contexts and never install this policy.
use crate::playback::{Budget, Quality};
use eframe::egui;
use exomotion_health::Pressure;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Preview3d {
    mode: Quality,
    pressure: Pressure,
    constrained: bool,
}

impl Preview3d {
    pub fn begin(ctx: &egui::Context, mode: &mut Quality, constrained: bool) {
        if let Some(request) =
            ctx.data_mut(|d| d.remove_temp::<Quality>(egui::Id::unique("requested-3d-mode")))
        {
            *mode = request;
        }
        Self {
            mode: *mode,
            pressure: crate::playback::pressure(ctx),
            constrained,
        }
        .install(ctx);
    }
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("3d-preview"), self));
    }
    pub fn current(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(egui::Id::unique("3d-preview")))
            .unwrap_or_default()
    }

    // Scale the viewport's full-resolution target before allocating any
    // color, depth or object-ID buffers. Emergency memory caps always apply.
    fn side(self, full: usize, auto_cap: usize, high_cap: usize) -> usize {
        let limit = match self.pressure {
            Pressure::High => high_cap,
            Pressure::Elevated => 256,
            Pressure::Normal => full,
        };
        let side = match self.mode {
            Quality::Auto => full.min(auto_cap),
            mode => mode.dimensions([full as u32; 2], 0)[0] as usize,
        };
        side.min(limit)
    }
    pub(super) fn studio_side(self, pixels: usize, moving: bool) -> usize {
        let auto = match (self.constrained, moving) {
            (true, true) => 160,
            (true, false) => 320,
            (false, true) => 320,
            (false, false) => 720,
        };
        self.side(pixels.clamp(80, 720), auto, 160)
    }
    pub(super) fn layer_limits(self, pixels: usize, budget: Budget) -> (usize, usize) {
        let auto = (budget.pixels.sqrt() as usize).clamp(32, 768);
        (
            self.side(pixels.clamp(32, 768), auto, 128),
            self.side(768, auto, 128),
        )
    }
    pub(super) fn subdivisions(self) -> usize {
        match self.mode {
            Quality::Quarter => 1,
            Quality::Half => 2,
            Quality::Auto if self.constrained => 2,
            _ => 3,
        }
    }
}

pub(crate) fn quality_button(ui: &mut egui::Ui) {
    let mode = Preview3d::current(ui.ctx()).mode;
    let response = ui
        .add(egui::Button::new(format!("3D · {}", mode.name())).min_size(egui::vec2(66., 28.)))
        .on_hover_text("3D preview quality");
    egui::Popup::menu(&response).show(|ui| {
        ui.strong("3D preview quality");
        for (q, label) in [
            (Quality::Auto, "Auto · Adaptive"),
            (Quality::Full, "Full · 100%"),
            (Quality::Half, "½ · 50%"),
            (Quality::Quarter, "¼ · 25%"),
        ] {
            if ui
                .add_sized([158., 34.], egui::Button::selectable(q == mode, label))
                .clicked()
            {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::unique("requested-3d-mode"), q));
                ui.ctx().request_repaint();
                ui.close();
            }
        }
        ui.small("Export stays full quality.");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_drag_and_memory_caps() {
        let mut q = Preview3d::default();
        assert_eq!(q.studio_side(900, false), 720);
        assert_eq!(q.studio_side(900, true), 320);
        q.constrained = true;
        assert_eq!(q.studio_side(900, true), 160);
        q.mode = Quality::Quarter;
        assert_eq!(q.studio_side(481, true), 121);
        q.mode = Quality::Full;
        q.pressure = Pressure::High;
        assert_eq!(q.studio_side(900, false), 160);
        assert_eq!(
            q.layer_limits(
                900,
                Budget {
                    pixels: 768. * 768.,
                    taps: 4
                }
            ),
            (128, 128)
        );
    }
}
