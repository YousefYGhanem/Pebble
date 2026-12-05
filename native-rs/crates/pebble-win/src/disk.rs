// Free space on the Windows drive (app/main/index.ts disk check, shared/extras diskLow): a peek and a notification
// when it is almost full.
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::core::HSTRING;

/// The Windows drive's space, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    /// "C:"
    pub drive: String,
    pub free: u64,
    pub total: u64,
}

/// The drive Windows is on, now. None when Windows does not say (never on a normal PC).
pub fn windows_drive() -> Option<Disk> {
    let mut dir = [0u16; 260];
    // SAFETY: the buffer is sized as passed
    let n = unsafe { GetWindowsDirectoryW(Some(&mut dir)) } as usize;
    if n < 3 || n > dir.len() { return None }
    let root = String::from_utf16_lossy(&dir[..3]); // "C:\"
    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: valid out pointers; free is what this user may use (quotas), as Electron's statfs
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(&root), Some(&mut free), Some(&mut total), None) }.ok()?;
    Some(Disk { drive: root[..2].to_string(), free, total })
}

/// The drive is almost full: under 8% or under 5 GB free.
pub fn low(free: u64, total: u64) -> bool {
    total > 0 && ((free as f64) / (total as f64) < 0.08 || free < 5_000_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_rule() {
        const GB: u64 = 1_000_000_000;
        assert!(!low(0, 0), "unknown size is not low");
        assert!(low(4 * GB, 1000 * GB), "under 5 GB");
        assert!(low(70 * GB, 1000 * GB), "under 8%");
        assert!(!low(90 * GB, 1000 * GB));
        assert!(!low(6 * GB, 50 * GB), "12% and over 5 GB");
    }

    #[test]
    #[ignore = "prints this PC's Windows drive"]
    fn live() {
        let d = windows_drive().expect("the Windows drive");
        println!("disk: {} free {:.1} GB of {:.1} GB, low: {}", d.drive, d.free as f64 / 1e9, d.total as f64 / 1e9, low(d.free, d.total));
        assert!(d.free <= d.total);
    }
}
