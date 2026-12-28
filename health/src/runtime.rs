use crate::{Memory, Pressure};
use std::time::{Duration, Instant};

/// One sample shared by all preview clients. The meter is independent of the stats overlay.
#[derive(Default)]
pub struct Runtime {
    sampled: Option<Instant>,
    memory: Memory,
    pressure: Pressure,
    recovery: u8,
    target_mib: Option<u32>,
}

impl Runtime {
    pub fn memory(&self) -> Memory {
        self.memory
    }
    pub fn pressure(&self) -> Pressure {
        self.pressure
    }

    /// Call from the frame boundary. Never read procfs per layer, per cache or per frame.
    pub fn poll(&mut self) -> bool {
        self.poll_with(Instant::now(), Memory::sample)
    }
    pub fn set_target(&mut self, target_mib: u32) {
        if self.target_mib != Some(target_mib) {
            self.target_mib = Some(target_mib);
            self.pressure = crate::device::budget_pressure(self.memory, self.target_mib);
            self.recovery = 0;
        }
    }

    pub fn poll_with(&mut self, now: Instant, sample: impl FnOnce() -> Memory) -> bool {
        if self
            .sampled
            .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(1))
        {
            return false;
        }
        self.sampled = Some(now);
        self.memory = sample();
        let pressure = crate::device::budget_pressure(self.memory, self.target_mib);
        if pressure >= self.pressure {
            self.pressure = pressure;
            self.recovery = 0;
        } else {
            // Give the device time to recover before reallocating a bigger preview.
            self.recovery += 1;
            if self.recovery >= 5 {
                self.pressure = pressure;
                self.recovery = 0;
            }
        }
        true
    }
}

#[test]
fn polling_is_shared_and_recovers_without_flapping() {
    let mut rt = Runtime::default();
    let start = Instant::now();
    let high = || Memory {
        available: Some(1024),
        ..Default::default()
    };
    assert!(rt.poll_with(start, high));
    for _ in 0..120 {
        assert!(!rt.poll_with(start, || panic!("double sample")));
    }
    for s in 1..5 {
        rt.poll_with(start + Duration::from_secs(s), Memory::default);
    }
    assert_eq!(rt.pressure(), Pressure::High);
    rt.poll_with(start + Duration::from_secs(5), high);
    for s in 6..11 {
        rt.poll_with(start + Duration::from_secs(s), Memory::default);
    }
    assert_eq!(rt.pressure(), Pressure::Normal);
}
