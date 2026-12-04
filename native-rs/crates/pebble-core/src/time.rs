// UTC timestamps for logs and files, without a date library.
use std::time::{SystemTime, UNIX_EPOCH};

/// (year, month, day) from days since 1970-01-01 (Howard Hinnant's civil_from_days).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn iso(ms: i64) -> String {
    let (secs, ms) = (ms.div_euclid(1000), ms.rem_euclid(1000));
    let (y, mo, d) = civil(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    format!("{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z", s / 3600, s / 60 % 60, s % 60)
}

pub fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }

pub fn iso_now() -> String { iso(now_ms()) }

fn system_time(ms: i64) -> windows::Win32::Foundation::SYSTEMTIME {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (ms.max(0) as u64 + 11_644_473_600_000) * 10_000; // 100 ns since 1601
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        if SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() { return utc }
    }
    local
}

/// The local wall time of ms: (hour, minute, weekday 0 = Sunday).
pub fn local(ms: i64) -> (u32, u32, u32) {
    let t = system_time(ms);
    (t.wHour as u32, t.wMinute as u32, t.wDayOfWeek as u32)
}

/// "14:05" or "2:05 PM": the time of day in the user's own Windows format, without seconds.
pub fn clock_time(ms: i64) -> String {
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
    let t = system_time(ms);
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(None, TIME_NOSECONDS, Some(&t), None, Some(&mut buf)) };
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { format!("{:02}:{:02}", t.wHour, t.wMinute) }
}

/// "Mon 14:05": a day and time within the week, in the user's format.
pub fn day_time(ms: i64) -> String {
    use windows::Win32::Globalization::GetDateFormatEx;
    let t = system_time(ms);
    let mut buf = [0u16; 32];
    let n = unsafe { GetDateFormatEx(None, Default::default(), Some(&t), windows::core::w!("ddd"), Some(&mut buf), None) };
    let day = if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { String::new() };
    format!("{day} {}", clock_time(ms))
}

#[cfg(test)]
mod tests {
    #[test]
    fn iso() {
        assert_eq!(super::iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(super::iso(1_796_385_600_123), "2026-12-04T12:00:00.123Z");
        assert_eq!(super::iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }
}
