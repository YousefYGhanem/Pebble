//! Prayer times, worked out on this PC: a port of the parts of the `adhan` npm library (MIT, Batoul Apps) that
//! Pebble uses (`app/main/prayer.ts`), plus the city lookup. Same arithmetic as adhan, so the results match it to the minute.

mod astro;
mod city;

pub use city::{city_url, find_city, parse_city};

/// One of the five prayers (sunrise is not one of them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prayer { Fajr, Dhuhr, Asr, Maghrib, Isha }

impl Prayer {
    /// The five prayers of a day, in order.
    pub const ALL: [Prayer; 5] = [Prayer::Fajr, Prayer::Dhuhr, Prayer::Asr, Prayer::Maghrib, Prayer::Isha];
    /// The lowercase name Pebble uses ("fajr", "dhuhr", ...).
    pub fn name(self) -> &'static str {
        ["fajr", "dhuhr", "asr", "maghrib", "isha"][self as usize]
    }
}

/// The 12 calculation methods, named as in Settings (`PRAYER_METHODS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method { MuslimWorldLeague, Egyptian, Karachi, UmmAlQura, Dubai, MoonsightingCommittee, NorthAmerica, Kuwait, Qatar, Singapore, Tehran, Turkey }

impl Method {
    /// Every method, in the order of Settings' list.
    pub const ALL: [Method; 12] = [Method::MuslimWorldLeague, Method::Egyptian, Method::Karachi, Method::UmmAlQura, Method::Dubai, Method::MoonsightingCommittee, Method::NorthAmerica, Method::Kuwait, Method::Qatar, Method::Singapore, Method::Tehran, Method::Turkey];
    /// The Settings string ("MuslimWorldLeague", "UmmAlQura", ...).
    pub fn as_str(self) -> &'static str {
        ["MuslimWorldLeague", "Egyptian", "Karachi", "UmmAlQura", "Dubai", "MoonsightingCommittee", "NorthAmerica", "Kuwait", "Qatar", "Singapore", "Tehran", "Turkey"][self as usize]
    }
    /// From a Settings string; `None` if it is not one of the 12.
    pub fn parse(s: &str) -> Option<Method> {
        Method::ALL.into_iter().find(|m| m.as_str() == s)
    }
    /// (fajr angle, isha angle, isha interval minutes after maghrib, maghrib angle, dhuhr/asr/maghrib adjustments in minutes, round up)
    fn params(self) -> astro::Params {
        use Method::*;
        let p = |fajr_angle, isha_angle| astro::Params { fajr_angle, isha_angle, isha_interval: 0.0, maghrib_angle: 0.0, dhuhr: 0.0, asr: 0.0, maghrib: 0.0, round_up: false };
        match self {
            MuslimWorldLeague => astro::Params { dhuhr: 1.0, ..p(18.0, 17.0) },
            Egyptian => astro::Params { dhuhr: 1.0, ..p(19.5, 17.5) },
            Karachi => astro::Params { dhuhr: 1.0, ..p(18.0, 18.0) },
            UmmAlQura => astro::Params { isha_interval: 90.0, ..p(18.5, 0.0) },
            Dubai => astro::Params { dhuhr: 3.0, asr: 3.0, maghrib: 3.0, ..p(18.2, 18.2) },
            MoonsightingCommittee => astro::Params { dhuhr: 5.0, maghrib: 3.0, ..p(18.0, 18.0) },
            NorthAmerica => astro::Params { dhuhr: 1.0, ..p(15.0, 15.0) },
            Kuwait => p(18.0, 17.5),
            Qatar => astro::Params { isha_interval: 90.0, ..p(18.0, 0.0) },
            Singapore => astro::Params { dhuhr: 1.0, round_up: true, ..p(20.0, 18.0) },
            Tehran => astro::Params { maghrib_angle: 4.5, ..p(17.7, 14.0) },
            Turkey => astro::Params { dhuhr: 5.0, asr: 4.0, maghrib: 7.0, ..p(18.0, 17.0) },
        }
    }
}

/// How Asr's shadow is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Madhab { Shafi, Hanafi }

impl Madhab {
    /// From Settings' "shafi" / "hanafi"; anything else is Shafi (as prayer.ts).
    pub fn parse(s: &str) -> Madhab {
        if s == "hanafi" { Madhab::Hanafi } else { Madhab::Shafi }
    }
}

/// A calendar day on the wall clock of the place: the day the prayers are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day { /** the year */ pub year: i32, /** 1-12 */ pub month: u32, /** 1-31 */ pub day: u32 }

impl Day {
    /// The local day of a Unix-ms instant, for a UTC offset in minutes (east positive).
    pub fn of_ms(ms: i64, utc_offset_minutes: i32) -> Day {
        let (year, month, day) = astro::civil_from_days((ms + utc_offset_minutes as i64 * 60_000).div_euclid(86_400_000));
        Day { year, month, day }
    }
    /// The next calendar day.
    pub fn next(self) -> Day {
        let (year, month, day) = astro::civil_from_days(astro::days_from_civil(self.year, self.month, self.day) + 1);
        Day { year, month, day }
    }
}

/// A day's five prayers, in order, as Unix ms (UTC). adhan builds each time on the UTC clock of the given calendar
/// day, so it does not depend on the PC's time zone; the offset only matters to pick the day. A time that cannot be
/// worked out is `None` (does not happen with the polar rule below). Near the poles it uses the nearest day with a sunset
/// (AqrabYaum, as Pebble sets); the high-latitude rule is adhan's default, the middle of the night.
pub fn prayer_day(lat: f64, lng: f64, method: Method, madhab: Madhab, day: Day) -> [(Prayer, Option<i64>); 5] {
    let t = astro::times(lat, lng, method, method.params(), madhab == Madhab::Hanafi, day);
    std::array::from_fn(|i| (Prayer::ALL[i], t[i].is_finite().then_some(t[i] as i64)))
}

/// The next prayer after `now_ms` (tomorrow's Fajr after Isha), the day taken at `utc_offset_minutes`.
pub fn next_prayer(lat: f64, lng: f64, method: Method, madhab: Madhab, now_ms: i64, utc_offset_minutes: i32) -> Option<(Prayer, i64)> {
    let today = Day::of_ms(now_ms, utc_offset_minutes);
    [today, today.next()].into_iter()
        .flat_map(|d| prayer_day(lat, lng, method, madhab, d))
        .find_map(|(p, at)| at.filter(|&at| at > now_ms).map(|at| (p, at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2112 rows made by the real adhan (testdata/gen.mjs): cities, all methods, both madhabs, dates across the year.
    #[test]
    fn matches_adhan_to_the_minute() {
        let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/reference.json")).unwrap();
        let mut bad = Vec::new();
        for r in &rows {
            let (lat, lng) = (r[0].as_f64().unwrap(), r[1].as_f64().unwrap());
            let (method, madhab) = (Method::parse(r[2].as_str().unwrap()).unwrap(), Madhab::parse(r[3].as_str().unwrap()));
            let day = Day { year: r[4].as_i64().unwrap() as i32, month: r[5].as_u64().unwrap() as u32, day: r[6].as_u64().unwrap() as u32 };
            let want: Vec<i64> = r[7].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
            let got: Vec<Option<i64>> = prayer_day(lat, lng, method, madhab, day).iter().map(|x| x.1).collect();
            if got != want.iter().map(|&w| Some(w)).collect::<Vec<_>>() { bad.push(format!("{lat},{lng} {} {madhab:?} {day:?}: got {got:?} want {want:?}", method.as_str())); }
        }
        assert!(bad.is_empty(), "{} of {} differ, first: {:?}", bad.len(), rows.len(), &bad[..bad.len().min(3)]);
    }

    #[test]
    fn method_names_round_trip() {
        for m in Method::ALL { assert_eq!(Method::parse(m.as_str()), Some(m)); }
        assert_eq!(Method::parse("Nope"), None);
        assert_eq!(Madhab::parse("hanafi"), Madhab::Hanafi);
        assert_eq!(Madhab::parse("x"), Madhab::Shafi);
    }

    #[test]
    fn next_prayer_goes_through_the_day_and_wraps_to_fajr() {
        let (lat, lng, off) = (21.4225, 39.8262, 180);
        let day = Day { year: 2025, month: 3, day: 20 };
        let t = prayer_day(lat, lng, Method::UmmAlQura, Madhab::Shafi, day).map(|x| x.1.unwrap());
        let next = |now| next_prayer(lat, lng, Method::UmmAlQura, Madhab::Shafi, now, off).unwrap();
        assert_eq!(next(t[0] - 1), (Prayer::Fajr, t[0]));
        assert_eq!(next(t[0]), (Prayer::Dhuhr, t[1]));
        assert_eq!(next(t[3] + 1000), (Prayer::Isha, t[4]));
        let (p, at) = next(t[4] + 1000);
        assert_eq!(p, Prayer::Fajr);
        assert_eq!(at, prayer_day(lat, lng, Method::UmmAlQura, Madhab::Shafi, day.next())[0].1.unwrap());
        assert!(at > t[4]);
    }

    #[test]
    fn local_day_follows_the_offset() {
        // 2025-03-20 22:00 UTC is already the 21st at +03:00
        let ms = astro::days_from_civil(2025, 3, 20) * 86_400_000 + 22 * 3_600_000;
        assert_eq!(Day::of_ms(ms, 180), Day { year: 2025, month: 3, day: 21 });
        assert_eq!(Day::of_ms(ms, 0), Day { year: 2025, month: 3, day: 20 });
        assert_eq!(Day { year: 2025, month: 12, day: 31 }.next(), Day { year: 2026, month: 1, day: 1 });
    }
}
