//! Time in another city: "time in tokyo", "9am tokyo in hebron". Rust has no time zone database, so the cities
//! are a table (name → Windows zone id) and the offsets come from Windows' own zone rules.
//! Shortcut: only the zones below are known (the main city of each Windows zone and more); add a line to know another.
use pebble_core::time::{civil, days_from_civil};

use crate::{Answer, Ctx, Kind, hm, parts, re};

/// (IANA name, Windows zone id)
const TABLE: &[(&str, &str)] = &[
    ("Africa/Abidjan", "Greenwich Standard Time"), ("Africa/Accra", "Greenwich Standard Time"), ("Africa/Addis_Ababa", "E. Africa Standard Time"),
    ("Africa/Algiers", "W. Central Africa Standard Time"), ("Africa/Cairo", "Egypt Standard Time"), ("Africa/Casablanca", "Morocco Standard Time"),
    ("Africa/Johannesburg", "South Africa Standard Time"), ("Africa/Khartoum", "Sudan Standard Time"), ("Africa/Lagos", "W. Central Africa Standard Time"),
    ("Africa/Nairobi", "E. Africa Standard Time"), ("Africa/Tripoli", "Libya Standard Time"), ("Africa/Tunis", "W. Central Africa Standard Time"),
    ("America/Anchorage", "Alaskan Standard Time"), ("America/Argentina/Buenos_Aires", "Argentina Standard Time"), ("America/Bogota", "SA Pacific Standard Time"),
    ("America/Caracas", "Venezuela Standard Time"), ("America/Chicago", "Central Standard Time"), ("America/Costa_Rica", "Central America Standard Time"),
    ("America/Denver", "Mountain Standard Time"), ("America/Detroit", "Eastern Standard Time"), ("America/Edmonton", "Mountain Standard Time"),
    ("America/Guatemala", "Central America Standard Time"), ("America/Halifax", "Atlantic Standard Time"), ("America/Havana", "Cuba Standard Time"),
    ("America/La_Paz", "SA Western Standard Time"), ("America/Lima", "SA Pacific Standard Time"), ("America/Los_Angeles", "Pacific Standard Time"),
    ("America/Mexico_City", "Central Standard Time (Mexico)"), ("America/Montevideo", "Montevideo Standard Time"), ("America/New_York", "Eastern Standard Time"),
    ("America/Panama", "SA Pacific Standard Time"), ("America/Phoenix", "US Mountain Standard Time"), ("America/Puerto_Rico", "SA Western Standard Time"),
    ("America/Santiago", "Pacific SA Standard Time"), ("America/Sao_Paulo", "E. South America Standard Time"), ("America/St_Johns", "Newfoundland Standard Time"),
    ("America/Toronto", "Eastern Standard Time"), ("America/Vancouver", "Pacific Standard Time"), ("America/Winnipeg", "Central Standard Time"),
    ("Asia/Almaty", "Central Asia Standard Time"), ("Asia/Amman", "Jordan Standard Time"), ("Asia/Baghdad", "Arabic Standard Time"),
    ("Asia/Bahrain", "Arab Standard Time"), ("Asia/Baku", "Azerbaijan Standard Time"), ("Asia/Bangkok", "SE Asia Standard Time"),
    ("Asia/Beirut", "Middle East Standard Time"), ("Asia/Colombo", "Sri Lanka Standard Time"), ("Asia/Damascus", "Syria Standard Time"),
    ("Asia/Dhaka", "Bangladesh Standard Time"), ("Asia/Dubai", "Arabian Standard Time"), ("Asia/Gaza", "West Bank Standard Time"),
    ("Asia/Hebron", "West Bank Standard Time"), ("Asia/Ho_Chi_Minh", "SE Asia Standard Time"), ("Asia/Hong_Kong", "China Standard Time"),
    ("Asia/Jakarta", "SE Asia Standard Time"), ("Asia/Jerusalem", "Israel Standard Time"), ("Asia/Kabul", "Afghanistan Standard Time"),
    ("Asia/Karachi", "Pakistan Standard Time"), ("Asia/Kathmandu", "Nepal Standard Time"), ("Asia/Kolkata", "India Standard Time"),
    ("Asia/Kuala_Lumpur", "Singapore Standard Time"), ("Asia/Kuwait", "Arab Standard Time"), ("Asia/Manila", "Singapore Standard Time"),
    ("Asia/Muscat", "Arabian Standard Time"), ("Asia/Novosibirsk", "N. Central Asia Standard Time"), ("Asia/Qatar", "Arab Standard Time"),
    ("Asia/Riyadh", "Arab Standard Time"), ("Asia/Seoul", "Korea Standard Time"), ("Asia/Shanghai", "China Standard Time"),
    ("Asia/Singapore", "Singapore Standard Time"), ("Asia/Taipei", "Taipei Standard Time"), ("Asia/Tashkent", "West Asia Standard Time"),
    ("Asia/Tbilisi", "Georgian Standard Time"), ("Asia/Tehran", "Iran Standard Time"), ("Asia/Tokyo", "Tokyo Standard Time"),
    ("Asia/Ulaanbaatar", "Ulaanbaatar Standard Time"), ("Asia/Vladivostok", "Vladivostok Standard Time"), ("Asia/Yangon", "Myanmar Standard Time"),
    ("Asia/Yerevan", "Caucasus Standard Time"),
    ("Atlantic/Azores", "Azores Standard Time"), ("Atlantic/Reykjavik", "Greenwich Standard Time"),
    ("Australia/Adelaide", "Cen. Australia Standard Time"), ("Australia/Brisbane", "E. Australia Standard Time"), ("Australia/Darwin", "AUS Central Standard Time"),
    ("Australia/Hobart", "Tasmania Standard Time"), ("Australia/Melbourne", "AUS Eastern Standard Time"), ("Australia/Perth", "W. Australia Standard Time"),
    ("Australia/Sydney", "AUS Eastern Standard Time"),
    ("Europe/Amsterdam", "W. Europe Standard Time"), ("Europe/Athens", "GTB Standard Time"), ("Europe/Belgrade", "Central Europe Standard Time"),
    ("Europe/Berlin", "W. Europe Standard Time"), ("Europe/Brussels", "Romance Standard Time"), ("Europe/Bucharest", "GTB Standard Time"),
    ("Europe/Budapest", "Central Europe Standard Time"), ("Europe/Copenhagen", "Romance Standard Time"), ("Europe/Dublin", "GMT Standard Time"),
    ("Europe/Helsinki", "FLE Standard Time"), ("Europe/Istanbul", "Turkey Standard Time"), ("Europe/Kyiv", "FLE Standard Time"),
    ("Europe/Lisbon", "GMT Standard Time"), ("Europe/London", "GMT Standard Time"), ("Europe/Madrid", "Romance Standard Time"),
    ("Europe/Minsk", "Belarus Standard Time"), ("Europe/Moscow", "Russian Standard Time"), ("Europe/Oslo", "W. Europe Standard Time"),
    ("Europe/Paris", "Romance Standard Time"), ("Europe/Prague", "Central Europe Standard Time"), ("Europe/Rome", "W. Europe Standard Time"),
    ("Europe/Sofia", "FLE Standard Time"), ("Europe/Stockholm", "W. Europe Standard Time"), ("Europe/Vienna", "W. Europe Standard Time"),
    ("Europe/Warsaw", "Central European Standard Time"), ("Europe/Zurich", "W. Europe Standard Time"),
    ("Indian/Maldives", "West Asia Standard Time"), ("Indian/Mauritius", "Mauritius Standard Time"),
    ("Pacific/Auckland", "New Zealand Standard Time"), ("Pacific/Fiji", "Fiji Standard Time"), ("Pacific/Guam", "West Pacific Standard Time"),
    ("Pacific/Honolulu", "Hawaiian Standard Time"),
];

/// (IANA name, Windows zone id) of a city or zone as typed: the last part of the name, or all of it ("tokyo", "new york", "utc").
pub fn zone(name: &str) -> Option<(&'static str, &'static str)> {
    let key = name.split_whitespace().collect::<Vec<_>>().join("_").to_lowercase();
    if key == "utc" || key == "gmt" { return Some(("UTC", "UTC")) }
    let tail = format!("/{key}");
    TABLE.iter().copied().find(|(iana, _)| { let l = iana.to_lowercase(); l == key || l.ends_with(&tail) })
}

fn place(iana: &str) -> String { iana.rsplit('/').next().unwrap_or(iana).replace('_', " ") }

/// "07:00 PM" at a moment in a zone
fn clock(at: i64, id: &str, c: &Ctx) -> Option<String> {
    let (_, _, _, h, m, _) = parts(at, (c.zone_offset)(id, at)?);
    Some(hm(h, m, &c.locale))
}

pub(crate) fn answer(s: &str, c: &Ctx) -> Option<Answer> {
    if let Some(m) = re!(r"(?i)^(?:time|الوقت|الساعة)\s+(?:in|at|في)\s+(.+)$").captures(s) {
        let (iana, id) = zone(&m[1])?;
        return Some(Answer::Text { kind: Kind::Time, text: clock(c.now, id, c)?, sub: place(iana) });
    }
    let m = re!(r"(?i)^([0-9]{1,2})(?::([0-9]{2}))?\s*(am|pm)?\s+(?:in\s+)?(.+?)\s+(?:in|to)\s+(.+)$").captures(s)?;
    let (from, to) = (zone(&m[4])?, zone(&m[5])?);
    let (mut h, min): (i64, i64) = (m[1].parse().ok()?, m.get(2).map_or(Some(0), |x| x.as_str().parse().ok())?);
    let ampm = m.get(3).map(|x| x.as_str().to_lowercase());
    if h > 23 || min > 59 || (ampm.is_some() && !(1..=12).contains(&h)) { return None }
    if ampm.as_deref() == Some("pm") && h < 12 { h += 12 }
    if ampm.as_deref() == Some("am") && h == 12 { h = 0 }
    // that wall-clock time today in the first zone, as one moment
    let today = (c.now + (c.zone_offset)(from.1, c.now)? * 60_000).div_euclid(86_400_000);
    let (y, mo, d) = civil(today);
    let guess = (days_from_civil(y, mo, d) * 1440 + h * 60 + min) * 60_000;
    let at = guess - (c.zone_offset)(from.1, guess)? * 60_000;
    Some(Answer::Text { kind: Kind::Time, text: clock(at, to.1, c)?, sub: format!("{} · {} {}", place(to.0), clock(at, from.1, c)?, place(from.0)) })
}

/// Minutes the Windows zone `id` ("Tokyo Standard Time") is ahead of UTC at `at` (ms since 1970), daylight saving
/// included; "" is this PC's zone. None for an id Windows does not know.
#[cfg(windows)]
pub fn windows_offset(id: &str, at: i64) -> Option<i64> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation, GetTimeZoneInformationForYear, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION};

    static KNOWN: LazyLock<Mutex<HashMap<String, DYNAMIC_TIME_ZONE_INFORMATION>>> = LazyLock::new(Default::default);
    let (y, mo, d) = civil(at.div_euclid(86_400_000));
    let secs = at.rem_euclid(86_400_000) / 1000;
    let utc = SYSTEMTIME { wYear: y as u16, wMonth: mo as u16, wDay: d as u16, wHour: (secs / 3600) as u16, wMinute: (secs / 60 % 60) as u16, wSecond: (secs % 60) as u16, ..Default::default() };
    let mut local = SYSTEMTIME::default();
    // SAFETY: plain Win32 calls on locals; the zone info structs are filled by Windows.
    unsafe {
        if id.is_empty() {
            SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
        } else {
            let mut known = KNOWN.lock().ok()?;
            if !known.contains_key(id) {
                let mut i = 0;
                loop {
                    let mut dtzi = DYNAMIC_TIME_ZONE_INFORMATION::default();
                    if EnumDynamicTimeZoneInformation(i, &mut dtzi) != 0 { return None }
                    let name = &dtzi.TimeZoneKeyName;
                    if String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())]) == id { known.insert(id.into(), dtzi); break }
                    i += 1;
                }
            }
            let mut tzi = TIME_ZONE_INFORMATION::default();
            GetTimeZoneInformationForYear(y as u16, Some(&known[id]), &mut tzi).ok()?;
            SystemTimeToTzSpecificLocalTime(Some(&tzi), &utc, &mut local).ok()?;
        }
    }
    let wall = days_from_civil(i64::from(local.wYear), u32::from(local.wMonth), u32::from(local.wDay)) * 1440 + i64::from(local.wHour) * 60 + i64::from(local.wMinute);
    Some(wall - at.div_euclid(60_000))
}

#[cfg(not(windows))]
pub fn windows_offset(_id: &str, _at: i64) -> Option<i64> { None }
