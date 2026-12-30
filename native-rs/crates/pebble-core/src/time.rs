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

/// The locale to write times and dates in: Windows' own format while Pebble speaks Windows' language, else its language's.
fn locale() -> windows::core::PCWSTR {
    use windows::core::{PCWSTR, w};
    static WINDOWS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let own = WINDOWS.get_or_init(|| {
        let mut buf = [0u16; 85];
        let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    });
    let lang = crate::i18n::language();
    if own.get(..2) == lang.get(..2) { return PCWSTR::null() }
    match lang {
        "ar" => w!("ar-EG"), "es" => w!("es-ES"), "fr" => w!("fr-FR"), "de" => w!("de-DE"), "pt-BR" => w!("pt-BR"), "tr" => w!("tr-TR"),
        "ru" => w!("ru-RU"), "zh-CN" => w!("zh-CN"),
        _ => PCWSTR::null(), // English: Windows' own format, as before there were languages
    }
}

/// "14:05" or "2:05 PM": the time of day, without seconds.
pub fn clock_time(ms: i64) -> String {
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
    let t = system_time(ms);
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(locale(), TIME_NOSECONDS, Some(&t), None, Some(&mut buf)) };
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { format!("{:02}:{:02}", t.wHour, t.wMinute) }
}

/// ms in a date pattern ("dddd d MMMM").
pub fn date(ms: i64, pattern: &str) -> String {
    use windows::Win32::Globalization::GetDateFormatEx;
    let mut buf = [0u16; 80];
    let n = unsafe { GetDateFormatEx(locale(), Default::default(), Some(&system_time(ms)), &windows::core::HSTRING::from(pattern), Some(&mut buf), None) };
    if n > 1 { String::from_utf16_lossy(&buf[..n as usize - 1]) } else { String::new() }
}

/// "Mon": the short weekday.
pub fn weekday(ms: i64) -> String { date(ms, "ddd") }

/// "Mon 14:05": a day and time within the week.
pub fn day_time(ms: i64) -> String { format!("{} {}", weekday(ms), clock_time(ms)) }

/// "Friday 4 December": the weekday, day and month, as the language writes them.
pub fn long_date(ms: i64) -> String {
    date(ms, match crate::i18n::language() {
        "ar" => "dddd، d MMMM", "de" => "dddd, d. MMMM", "es" | "pt-BR" => "dddd, d 'de' MMMM", "ru" => "dddd, d MMMM", "tr" => "d MMMM dddd",
        "zh-CN" => "M月d日 dddd", _ => "dddd d MMMM",
    })
}

/// "Fri 4": the short weekday and the day.
pub fn short_date(ms: i64) -> String { date(ms, if crate::i18n::language() == "zh-CN" { "d日 ddd" } else { "ddd d" }) }

/// Minutes the local clock is ahead of UTC at ms (daylight saving included).
pub fn utc_offset_minutes(ms: i64) -> i32 {
    let t = system_time(ms);
    let (y, m, d) = civil(ms.div_euclid(86_400_000));
    // the local wall time as if it were UTC, minus the real UTC instant
    let local_days = days_from_civil(t.wYear as i64, t.wMonth as u32, t.wDay as u32);
    let utc_days = days_from_civil(y, m, d);
    let local_min = local_days * 1440 + t.wHour as i64 * 60 + t.wMinute as i64;
    let utc_min = utc_days * 1440 + ms.rem_euclid(86_400_000) / 60_000;
    (local_min - utc_min) as i32
}

/// UTC ms of a local wall time.
pub fn local_to_utc(y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
    let wall = (days_from_civil(y, mo, d) * 86_400 + i64::from(h * 3600 + mi * 60 + s)) * 1000;
    let guess = wall - i64::from(utc_offset_minutes(wall)) * 60_000;
    wall - i64::from(utc_offset_minutes(guess)) * 60_000
}

/// Days since 1970-01-01 of a calendar date (the inverse of `civil`).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_round_trips_and_offset_is_sane() {
        for days in [-1000, 0, 11_016, 20_000, 20_791] {
            let (y, m, d) = super::civil(days);
            assert_eq!(super::days_from_civil(y, m, d), days);
        }
        let off = super::utc_offset_minutes(super::now_ms());
        assert!((-14 * 60..=14 * 60).contains(&off));
    }

    #[test]
    fn iso() {
        assert_eq!(super::iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(super::iso(1_796_385_600_123), "2026-12-04T12:00:00.123Z");
        assert_eq!(super::iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }
}
