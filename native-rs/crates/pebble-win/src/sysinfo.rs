// CPU and memory use, for the island's system strip (app/main/extras sampleSystem).
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

fn ticks(f: FILETIME) -> u64 { (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime) }

/// (idle, total) busy time of all cores so far, in 100 ns ticks.
fn times() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: valid out pointers; kernel time includes idle time
    if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() { return (0, 0) }
    (ticks(idle), ticks(kernel) + ticks(user))
}

/// CPU use between two samples: keep one and call sample() every second or so.
pub struct Cpu { last: (u64, u64) }

impl Cpu {
    /// Starts measuring from now.
    pub fn new() -> Cpu { Cpu { last: times() } }

    /// Percent of all cores busy since the last call (0–100).
    pub fn sample(&mut self) -> f32 {
        let now = times();
        let (idle, total) = (now.0.saturating_sub(self.last.0), now.1.saturating_sub(self.last.1));
        self.last = now;
        if total == 0 { 0.0 } else { 100.0 * total.saturating_sub(idle) as f32 / total as f32 }
    }
}

impl Default for Cpu { fn default() -> Self { Cpu::new() } }

/// Physical memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory { pub total: u64, pub available: u64 }

impl Memory {
    /// Percent in use (0–100).
    pub fn used_percent(&self) -> f32 {
        if self.total == 0 { 0.0 } else { 100.0 * (self.total - self.available) as f32 / self.total as f32 }
    }
}

/// The physical memory now.
pub fn memory() -> Memory {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: m is sized as the call expects
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() { return Memory { total: 0, available: 0 } }
    Memory { total: m.ullTotalPhys, available: m.ullAvailPhys.min(m.ullTotalPhys) }
}

/// Windows' high contrast mode is on (Settings → Accessibility → Contrast themes).
pub fn high_contrast() -> bool {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: hc is a HIGHCONTRASTW with its size set, as the call needs
    unsafe { windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some((&mut hc as *mut HIGHCONTRASTW).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok()
        && hc.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_and_memory_in_range() {
        let mut cpu = Cpu::new();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!((0.0..=100.0).contains(&cpu.sample()));
        let m = memory();
        assert!(m.total > 0 && m.available <= m.total);
        assert!((0.0..=100.0).contains(&m.used_percent()));
    }
}

/// Windows' "app mode" is dark (Settings → Personalization → Colors); true when it can't be read, as before.
pub fn apps_dark() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut v = 0u32;
    let mut n = 4u32;
    // SAFETY: a DWORD out buffer of the size given
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut n)) };
    r != windows::Win32::Foundation::ERROR_SUCCESS || v == 0
}
