//! Hardware hints set the starting quality. Frame timings and OS pressure take priority.
use crate::{Memory, Pressure};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Graphics {
    Cpu,
    Integrated,
    Discrete,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tier {
    Economy,
    #[default]
    Balanced,
    Performance,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Device {
    pub threads: usize,
    pub graphics: Graphics,
    pub texture_side: u32,
    pub vram_bytes: Option<u64>,
    pub mobile: bool,
    pub constrained: bool,
}

const MIB: u64 = 1 << 20;
pub const MIN_MIB: u32 = 128;
pub const MAX_MIB: u32 = u32::MAX;
impl Device {
    pub fn tier(self, ram: Option<u64>) -> Tier {
        let mib = ram.unwrap_or(0) / MIB;
        if self.constrained
            || self.graphics == Graphics::Cpu
            || self.vram_bytes.is_some_and(|n| n < 1024 * MIB)
            || self.threads <= 2
            || (self.texture_side > 0 && self.texture_side < 4096)
            || (ram.is_some() && mib < 3072)
        {
            Tier::Economy
        } else if self.texture_side >= 8192
            && mib >= 6656
            && self.vram_bytes.is_none_or(|n| n >= 4 * 1024 * MIB)
            && ((self.graphics == Graphics::Discrete && self.threads >= 6)
                || (self.graphics == Graphics::Integrated && self.threads >= 8))
        {
            Tier::Performance
        } else {
            Tier::Balanced
        }
    }
    pub fn max_mib(self, ram: Option<u64>) -> u32 {
        let cap = if cfg!(target_pointer_width = "32") {
            1536
        } else {
            MAX_MIB
        };
        let half = ram.map_or(2048, |bytes| (bytes / MIB / 2).min(cap as u64) as u32);
        (half / 64 * 64).clamp(MIN_MIB, cap)
    }
    pub fn target_mib(self, ram: Option<u64>, requested: Option<u32>) -> u32 {
        let max = self.max_mib(ram);
        if let Some(value) = requested {
            return value.clamp(MIN_MIB, max);
        }
        let total = ram.unwrap_or(4096 * MIB) / MIB;
        // Use a fraction, even on workstations with hundreds of GiB. This
        // is a pressure threshold, never a reservation or a cache allocation.
        let share = match (self.tier(ram), self.mobile) {
            (Tier::Economy, _) => 16,
            (Tier::Balanced, true) => 10,
            (Tier::Balanced, false) | (Tier::Performance, true) => 8,
            (Tier::Performance, false) => 6,
        };
        (total / 64 / share * 64)
            .clamp(256, MAX_MIB as u64)
            .min(max as u64) as u32
    }
}

pub(crate) fn budget_pressure(memory: Memory, target_mib: Option<u32>) -> Pressure {
    let (Some(rss), Some(mib)) = (memory.resident, target_mib) else {
        return memory.pressure();
    };
    let budget = u64::from(mib) * MIB;
    let local = if rss >= budget * 9 / 10 {
        Pressure::High
    } else if rss >= budget * 3 / 4 {
        Pressure::Elevated
    } else {
        Pressure::Normal
    };
    // A chosen budget replaces the default RSS fraction. The system's
    // available-memory guard always applies, independently of this choice.
    local.max(
        Memory {
            resident: None,
            ..memory
        }
        .pressure(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_sizing_changes_with_graphics_cpu_and_detected_memory() {
        let device = Device {
            threads: 8,
            graphics: Graphics::Integrated,
            texture_side: 8192,
            vram_bytes: None,
            mobile: true,
            constrained: false,
        };
        assert_eq!(device.tier(Some(2 << 30)), Tier::Economy);
        assert_eq!(device.tier(Some(4 << 30)), Tier::Balanced);
        assert_eq!(device.tier(Some(8 << 30)), Tier::Performance);
        assert_eq!(device.target_mib(Some(8 << 30), None), 1024);
        assert_eq!(
            device.target_mib(Some(16 << 30), None),
            2048.min(device.max_mib(Some(16 << 30)))
        );
        assert_eq!(
            Device {
                threads: 2,
                ..device
            }
            .tier(Some(16 << 30)),
            Tier::Economy
        );
        assert_eq!(
            Device {
                graphics: Graphics::Cpu,
                ..device
            }
            .tier(Some(16 << 30)),
            Tier::Economy
        );
        assert_eq!(
            Device {
                graphics: Graphics::Discrete,
                mobile: false,
                threads: 6,
                ..device
            }
            .tier(Some(16 << 30)),
            Tier::Performance
        );
        assert_eq!(device.tier(None), Tier::Balanced);
        assert_eq!(device.target_mib(Some(1 << 30), Some(8192)), 512);
        assert_eq!(device.target_mib(None, Some(0)), 128);
    }
    #[test]
    fn workstation_budgets_scale_without_combining_gpu_and_host_ram() {
        let mut d = Device {
            threads: 16,
            graphics: Graphics::Discrete,
            texture_side: 8192,
            vram_bytes: Some(128 << 30),
            ..Default::default()
        };
        for gib in [16u64, 64, 128, 256, 1024] {
            let ram = Some(gib << 30);
            let cap = if cfg!(target_pointer_width = "32") {
                1536
            } else {
                (gib * 512) as u32
            };
            assert_eq!(d.max_mib(ram), cap);
            assert_eq!(
                d.target_mib(ram, None),
                ((gib * 1024 / 6 / 64 * 64) as u32).min(cap)
            );
            assert_eq!(d.target_mib(ram, Some(u32::MAX)), cap);
        }
        d.vram_bytes = Some(2 << 30);
        assert_eq!(d.tier(Some(128 << 30)), Tier::Balanced);
        d.vram_bytes = Some(512 * MIB);
        assert_eq!(d.tier(Some(128 << 30)), Tier::Economy);
        assert_eq!(
            d.target_mib(Some(u64::MAX), None),
            d.max_mib(Some(u64::MAX))
        );
    }
    #[test]
    fn rss_budget_tracks_current_usage_and_respects_os_pressure() {
        let mut ram = Memory {
            resident: Some(400 * MIB),
            peak: Some(800 * MIB),
            ..Default::default()
        };
        assert_eq!(budget_pressure(ram, Some(512)), Pressure::Elevated);
        assert_eq!(budget_pressure(ram, Some(384)), Pressure::High);
        assert_eq!(budget_pressure(ram, Some(1024)), Pressure::Normal);
        ram.available = Some(60 * MIB);
        assert_eq!(budget_pressure(ram, Some(1024)), Pressure::High);
    }
}
