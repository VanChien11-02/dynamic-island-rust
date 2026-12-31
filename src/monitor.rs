use std::{
    collections::VecDeque,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    Storage::FileSystem::GetDiskFreeSpaceExW,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};
#[derive(Clone, Debug)]
pub struct Disk {
    pub label: String,
    pub percent: u8,
    pub free_gib: f64,
    pub total_gib: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub cpu: Option<u8>,
    pub ram: Option<u8>,
    pub ram_used: f64,
    pub ram_total: f64,
    pub disks: Vec<Disk>,
    pub history: VecDeque<u8>,
}
pub struct Monitor {
    pub data: Snapshot,
    previous: Option<(u64, u64, u64)>,
    last_disk: Option<Instant>,
    pub running: bool,
}
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn cpu_times() -> Option<(u64, u64, u64)> {
    unsafe {
        let (mut idle, mut kernel, mut user) = (zeroed(), zeroed(), zeroed());
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return None;
        }
        Some((ticks(idle), ticks(kernel), ticks(user)))
    }
}
fn usage(old: (u64, u64, u64), new: (u64, u64, u64)) -> Option<u8> {
    let idle = new.0.checked_sub(old.0)?;
    let total = new
        .1
        .checked_sub(old.1)?
        .checked_add(new.2.checked_sub(old.2)?)?;
    if total == 0 || idle > total {
        return None;
    }
    Some(((total - idle) as f64 / total as f64 * 100.).round() as u8)
}
fn read_disk(root: &str) -> Option<Disk> {
    let wide: Vec<u16> = Path::new(root)
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let (mut total, mut free) = (0u64, 0u64);
    if unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), null_mut(), &mut total, &mut free) } == 0
        || total == 0
    {
        return None;
    }
    Some(Disk {
        label: root.trim_end_matches('\\').to_string(),
        percent: ((total.saturating_sub(free)) as f64 / total as f64 * 100.).round() as u8,
        free_gib: free as f64 / 1073741824.,
        total_gib: total as f64 / 1073741824.,
    })
}
fn roots() -> Vec<String> {
    let mut result = vec![format!(
        "{}\\",
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
    )];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(prefix) = exe.components().next() {
            let p = format!("{}\\", prefix.as_os_str().to_string_lossy());
            if !result.iter().any(|r| r.eq_ignore_ascii_case(&p)) {
                result.push(p);
            }
        }
    }
    result
}
impl Monitor {
    pub fn new() -> Self {
        Self {
            data: Snapshot::default(),
            previous: None,
            last_disk: None,
            running: false,
        }
    }
    pub fn start(&mut self) {
        if !self.running {
            self.running = true;
            self.previous = None;
            self.last_disk = None;
            self.data.history.clear();
            self.sample();
        }
    }
    pub fn stop(&mut self) {
        self.running = false;
        self.previous = None;
        self.last_disk = None;
    }
    pub fn sample(&mut self) {
        if !self.running {
            return;
        }
        if let Some(now) = cpu_times() {
            self.data.cpu = self.previous.and_then(|old| usage(old, now));
            self.previous = Some(now);
            if let Some(cpu) = self.data.cpu {
                if self.data.history.len() >= 24 {
                    self.data.history.pop_front();
                }
                self.data.history.push_back(cpu);
            }
        }
        unsafe {
            let mut m: MEMORYSTATUSEX = zeroed();
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 && m.ullTotalPhys > 0 {
                self.data.ram = Some(m.dwMemoryLoad.min(100) as u8);
                self.data.ram_total = m.ullTotalPhys as f64 / 1073741824.;
                self.data.ram_used =
                    m.ullTotalPhys.saturating_sub(m.ullAvailPhys) as f64 / 1073741824.;
            }
        }
        if self
            .last_disk
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(5))
        {
            self.data.disks = roots().iter().filter_map(|r| read_disk(r)).collect();
            self.last_disk = Some(Instant::now());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_delta_uses_kernel_including_idle() {
        assert_eq!(usage((100, 200, 100), (150, 270, 130)), Some(50));
        assert_eq!(usage((1, 1, 1), (1, 1, 1)), None);
        assert_eq!(usage((100, 100, 100), (200, 110, 110)), None);
    }
}
