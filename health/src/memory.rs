/// All sizes are bytes. The OS high water mark is per process, not a sum of subprocess peaks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub resident: Option<u64>,
    pub peak: Option<u64>,
    pub available: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pressure {
    #[default]
    Normal,
    Elevated,
    High,
}

const MIB: u64 = 1 << 20;
impl Memory {
    pub fn sample() -> Self {
        platform()
    }

    pub fn pressure(self) -> Pressure {
        let total = self.total.unwrap_or(0);
        let available = self.available.unwrap_or(u64::MAX);
        let used = self.resident.unwrap_or(0);
        // Guard small devices sooner. Avoid treating a large machine's normal file
        // cache as pressure or basing recovery on a historical RSS peak.
        if available < (total / 20).clamp(96 * MIB, 384 * MIB) || total > 0 && used >= total / 3 {
            Pressure::High
        } else if available < (total / 8).clamp(192 * MIB, 768 * MIB)
            || total > 0 && used >= total / 5
        {
            Pressure::Elevated
        } else {
            Pressure::Normal
        }
    }

    #[cfg(any(test, target_os = "linux"))]
    fn constrain(&mut self, limit: u64, current: u64) {
        self.total = Some(self.total.unwrap_or(u64::MAX).min(limit));
        self.available = Some(
            self.available
                .unwrap_or(u64::MAX)
                .min(limit.saturating_sub(current)),
        );
    }
}

#[cfg(any(target_os = "linux", target_os = "android", test))]
fn proc_memory(status: &str, info: &str) -> Memory {
    fn bytes(data: &str, key: &str) -> Option<u64> {
        let mut row = data
            .lines()
            .find_map(|s| s.strip_prefix(key))?
            .split_whitespace();
        let value = row.next()?.parse::<u64>().ok()?;
        if row.next()? != "kB" {
            return None;
        }
        value.checked_mul(1024)
    }
    Memory {
        resident: bytes(status, "VmRSS:"),
        peak: bytes(status, "VmHWM:"),
        available: bytes(info, "MemAvailable:"),
        total: bytes(info, "MemTotal:").filter(|v| *v != 0),
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn platform() -> Memory {
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    let memory = proc_memory(&read("/proc/self/status"), &read("/proc/meminfo"));
    #[cfg(target_os = "linux")]
    let memory = {
        let mut m = memory;
        apply_cgroup(
            &mut m,
            &read("/proc/self/cgroup"),
            std::path::Path::new("/sys/fs/cgroup"),
        );
        m
    };
    memory
}

// A MemCordon worker, container or systemd scope may have less headroom than
// the host. Honor the tightest finite ancestor. Ignore inaccessible controllers.
#[cfg(any(target_os = "linux", test))]
fn apply_cgroup(mem: &mut Memory, membership: &str, root: &std::path::Path) {
    let Some(path) = membership.lines().find_map(|s| s.strip_prefix("0::/")) else {
        return;
    };
    let path = std::path::Path::new(path);
    if !path
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return;
    }
    for ancestor in path.ancestors() {
        let dir = root.join(ancestor);
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        if let Some(limit) = read("memory.max") {
            if let Some(current) = read("memory.current") {
                mem.constrain(limit, current);
            }
        }
    }
}

#[cfg(windows)]
fn platform() -> Memory {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetCurrentProcess,
    };
    let mut m = Memory::default();
    let mut ram = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let mut rss = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: both output buffers are initialized with the API layout and live
    // through the calls. The pseudo-handle belongs to the current process.
    unsafe {
        if GlobalMemoryStatusEx(&mut ram) != 0 {
            m.total = Some(ram.ullTotalPhys);
            m.available = Some(ram.ullAvailPhys);
        }
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut rss, size) != 0 {
            m.resident = Some(rss.WorkingSetSize as u64);
            m.peak = Some(rss.PeakWorkingSetSize as u64);
        }
    }
    m
}

#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
fn platform() -> Memory {
    Memory::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_or_invalid_counters_are_unknown() {
        let m = proc_memory(
            "VmHWM: 12000 kB\nVmRSS: 4096 kB",
            "MemTotal: 18446744073709551615 kB\nMemAvailable: 16 MB",
        );
        assert_eq!((m.resident, m.peak), (Some(4 * MIB), Some(12000 * 1024)));
        assert_eq!((m.total, m.available), (None, None));
        assert_eq!(m.pressure(), Pressure::Normal);
    }
    #[test]
    fn pressure_recovers_despite_old_peak() {
        let mut m = Memory {
            total: Some(2048 * MIB),
            peak: Some(1800 * MIB),
            ..Default::default()
        };
        assert_eq!(m.pressure(), Pressure::Normal);
        m.resident = Some(500 * MIB);
        assert_eq!(m.pressure(), Pressure::Elevated);
        m.constrain(1200 * MIB, 1250 * MIB);
        assert_eq!(m.available, Some(0));
        assert_eq!(m.pressure(), Pressure::High);
    }
    #[test]
    fn cgroup_respects_ancestors_and_unlimited_leaf() {
        let dir = std::env::temp_dir().join(format!("exo-health-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(dir.join("child")).unwrap();
        for (name, data) in [
            ("memory.max", "500000000"),
            ("memory.current", "490000000"),
            ("child/memory.max", "max"),
        ] {
            std::fs::write(dir.join(name), data).unwrap();
        }
        let mut m = Memory::default();
        apply_cgroup(&mut m, "0::/../child", &dir);
        assert_eq!(m.total, None);
        apply_cgroup(&mut m, "0::/child", &dir);
        assert_eq!(m.available, Some(10000000));
        assert_eq!(m.pressure(), Pressure::High);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
