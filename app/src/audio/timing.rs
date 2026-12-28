//! Source positions are the integral of playback rate. Multiplying elapsed
//! time by the current speed makes a slowing clip jump backwards.
use crate::state::{BorderShadowEasing as Ease, Layer};

use crate::animation::{Curve, Motion};
use std::{cell::RefCell, sync::Arc};

// Prefix integrals keep arbitrary easing O(1) per waveform pixel and mix block.
// The same curves recur as the editor rebuilds the clock during scrubbing.
const N: usize = 256;
type Table = Arc<[f64; N + 1]>;
thread_local! {
    static TABLES: RefCell<std::collections::VecDeque<(Curve, Table)>> = const { RefCell::new(std::collections::VecDeque::new()) };
}
fn table(curve: Curve) -> Table {
    TABLES.with_borrow_mut(|cache| {
        if let Some((_, v)) = cache.iter().find(|(c, _)| *c == curve) {
            return v.clone();
        }
        let mut sum = [0.; N + 1];
        for i in 0..N {
            let t = (i as f32 + 0.5) / N as f32;
            sum[i + 1] = sum[i] + f64::from(curve.sample(t).clamp(0., 1.)) / N as f64;
        }
        let v = Arc::new(sum);
        if cache.len() == 16 {
            cache.pop_front();
        }
        cache.push_back((curve, v.clone()));
        v
    })
}

enum Integral {
    Preset(Ease),
    Hold,
    Steps(f64, bool),
    Custom(Table),
}
impl Integral {
    fn new(c: Curve) -> Self {
        match c {
            Curve::Preset(p) => Self::Preset(p),
            Curve::Hold => Self::Hold,
            Curve::Motion {
                mode: Motion::Steps,
                handle: [x, 0.],
                reversed,
            } => Self::Steps((1. / x.clamp(0.04, 1.)).round().min(24.) as f64, reversed),
            _ => Self::Custom(table(c)),
        }
    }
    fn at(&self, x: f64) -> f64 {
        match self {
            Self::Preset(e) => area(*e, x),
            Self::Hold => 0.,
            Self::Steps(n, rev) => {
                let k = (x * n).floor();
                k / n * (x - (k + 1.) / (2. * n)) + if *rev { x / n } else { 0. }
            }
            Self::Custom(table) => {
                let q = x.clamp(0., 1.) * N as f64;
                let i = (q as usize).min(N - 1);
                table[i] + (q - i as f64) * (table[i + 1] - table[i])
            }
        }
    }
}

struct Point {
    integral: Integral,
    time: f64,
    speed: f64,
    elapsed: f64,
}

// Antiderivatives of BorderShadowEasing::sample, all zero at the origin.
fn area(ease: Ease, x: f64) -> f64 {
    match ease {
        Ease::Linear => x * x * 0.5,
        Ease::EaseIn => x.powi(3) / 3.,
        Ease::EaseOut => x * x - x.powi(3) / 3.,
        Ease::EaseInOut if x < 0.5 => 2. * x.powi(3) / 3.,
        Ease::EaseInOut => x - 0.5 + 2. * (1. - x).powi(3) / 3.,
    }
}

impl Point {
    fn through(&self, next: &Point, t: f64) -> f64 {
        let span = next.time - self.time;
        let x = (t - self.time) / span;
        self.elapsed + span * (self.speed * x + (next.speed - self.speed) * self.integral.at(x))
    }
}

pub(crate) struct SourceClock {
    keys: Vec<Point>,
    base: f64,
    start: f64,
    initial: f64,
}

impl SourceClock {
    pub(crate) fn new(layer: &Layer) -> Self {
        let mut keys: Vec<_> = layer
            .speed_keyframes
            .iter()
            .map(|k| Point {
                integral: Integral::new(k.curve.unwrap_or(Curve::Preset(layer.speed_easing))),
                time: k.time_sec.into(),
                speed: k.value.clamp(0.25, 4.).into(),
                elapsed: 0.,
            })
            .collect();
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        keys.dedup_by(|a, b| a.time == b.time);
        for i in 1..keys.len() {
            keys[i].elapsed = keys[i - 1].through(&keys[i], keys[i].time);
        }
        let mut result = Self {
            keys,
            base: layer.speed.clamp(0.25, 4.).into(),
            start: layer.start_sec.into(),
            initial: 0.,
        };
        result.initial = result.at(result.start);
        result
    }

    fn at(&self, t: f64) -> f64 {
        let i = self.keys.partition_point(|k| k.time <= t);
        match (
            i.checked_sub(1).and_then(|n| self.keys.get(n)),
            self.keys.get(i),
        ) {
            (None, None) => t * self.base,
            (Some(k), None) | (None, Some(k)) => k.elapsed + (t - k.time) * k.speed,
            (Some(a), Some(b)) => a.through(b, t),
        }
    }

    // The track stores integer milliseconds. Round the two clock readings
    // separately so adjacent trims telescope, even when a frame is 16⅔ ms.
    // This can be negative when revealing samples before the old in point.
    pub(crate) fn signed_elapsed_ms(&self, t: f64) -> f64 {
        (self.at(t) * 1000.).round() - (self.initial * 1000.).round()
    }

    pub(crate) fn elapsed(&self, t: f64) -> f64 {
        if t <= self.start {
            0.
        } else {
            self.at(t) - self.initial
        }
    }
}

pub(crate) fn source_elapsed(layer: &Layer, at: f32) -> f64 {
    SourceClock::new(layer).elapsed(at.into())
}
