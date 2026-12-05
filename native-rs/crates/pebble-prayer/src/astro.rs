//! The maths of adhan (Meeus, Astronomical Algorithms), step for step. Dates are f64 Unix ms like JS `Date`
//! values (NaN = invalid), so every comparison and truncation behaves as in adhan.

use crate::{Day, Method};

/// What a method needs beyond its name.
pub struct Params { pub fajr_angle: f64, pub isha_angle: f64, pub isha_interval: f64, pub maghrib_angle: f64, pub dhuhr: f64, pub asr: f64, pub maghrib: f64, pub round_up: bool }

fn rad(d: f64) -> f64 { d * std::f64::consts::PI / 180.0 }
fn deg(r: f64) -> f64 { r * 180.0 / std::f64::consts::PI }
fn scale(n: f64, max: f64) -> f64 { n - max * (n / max).floor() }
fn unwind(a: f64) -> f64 { scale(a, 360.0) }
fn quadrant_shift(a: f64) -> f64 { if (-180.0..=180.0).contains(&a) { a } else { a - 360.0 * (a / 360.0).round_js() } }
fn js_round(x: f64) -> f64 { (x + 0.5).floor() }
trait RoundJs { fn round_js(self) -> f64; }
impl RoundJs for f64 { fn round_js(self) -> f64 { js_round(self) } }

/// Days since 1970-01-01 of a proleptic Gregorian date (month 1-12).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - (m <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m as i64 + if m > 2 { -3 } else { 9 }) + 2) / 5 + d as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The date of a day number (inverse of `days_from_civil`).
pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m, d)
}

fn is_leap(y: i32) -> bool { y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) }
fn day_of_year(d: Day) -> f64 {
    let feb = if is_leap(d.year) { 29 } else { 28 };
    let months = [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    (months[..d.month as usize - 1].iter().sum::<u32>() + d.day) as f64
}

/// `new Date(ms + s * 1000)`: JS drops the fraction of a millisecond.
fn add_secs(ms: f64, s: f64) -> f64 { (ms + s * 1000.0).trunc() }

/// adhan's TimeComponents + utcDate: a decimal hour on the UTC clock of the given day.
fn utc_date(hours: f64, day: Day) -> f64 {
    let h = hours.floor();
    let m = ((hours - h) * 60.0).floor();
    let s = ((hours - (h + m / 60.0)) * 60.0 * 60.0).floor();
    days_from_civil(day.year, day.month, day.day) as f64 * 86_400_000.0 + h * 3_600_000.0 + m * 60_000.0 + s * 1000.0
}

/// adhan's roundedMinute (getUTCSeconds is the floor of the ms to the second, mod 60).
fn rounded(ms: f64, up: bool) -> f64 {
    if ms.is_nan() { return ms; }
    let secs = (ms / 1000.0).floor().rem_euclid(60.0);
    let offset = if up || secs >= 30.0 { 60.0 - secs } else { -secs };
    add_secs(ms, offset)
}

#[derive(Clone, Copy)]
struct Solar { dec: f64, ra: f64, ast: f64 }

fn solar(jd: f64) -> Solar {
    let t = (jd - 2_451_545.0) / 36_525.0;
    let l0 = unwind(280.4664567 + 36000.76983 * t + 0.0003032 * t.powf(2.0));
    let lp = unwind(218.3165 + 481267.8813 * t);
    let omega = unwind(125.04452 - 1934.136261 * t + 0.0020708 * t.powf(2.0) + t.powf(3.0) / 450_000.0);
    let m = unwind(357.52911 + 35999.05029 * t - 0.0001537 * t.powf(2.0));
    let mr = rad(m);
    let center = (1.914602 - 0.004817 * t - 0.000014 * t.powf(2.0)) * mr.sin() + (0.019993 - 0.000101 * t) * (2.0 * mr).sin() + 0.000289 * (3.0 * mr).sin();
    let lambda = rad(unwind(l0 + center - 0.00569 - 0.00478 * rad(125.04 - 1934.136 * t).sin()));
    let jd2 = t * 36_525.0 + 2_451_545.0;
    let theta0 = unwind(280.46061837 + 360.98564736629 * (jd2 - 2_451_545.0) + 0.000387933 * t.powf(2.0) - t.powf(3.0) / 38_710_000.0);
    let d_psi = -17.2 / 3600.0 * rad(omega).sin() - 1.32 / 3600.0 * (2.0 * rad(l0)).sin() - 0.23 / 3600.0 * (2.0 * rad(lp)).sin() + 0.21 / 3600.0 * (2.0 * rad(omega)).sin();
    let d_eps = 9.2 / 3600.0 * rad(omega).cos() + 0.57 / 3600.0 * (2.0 * rad(l0)).cos() + 0.1 / 3600.0 * (2.0 * rad(lp)).cos() - 0.09 / 3600.0 * (2.0 * rad(omega)).cos();
    let eps0 = 23.439291 - 0.013004167 * t - 0.0000001639 * t.powf(2.0) + 0.0000005036 * t.powf(3.0);
    let eps = rad(eps0 + 0.00256 * rad(125.04 - 1934.136 * t).cos());
    Solar {
        dec: deg((eps.sin() * lambda.sin()).asin()),
        ra: unwind(deg((eps.cos() * lambda.sin()).atan2(lambda.cos()))),
        ast: theta0 + d_psi * 3600.0 * rad(eps0 + d_eps).cos() / 3600.0,
    }
}

fn julian_day(y: i32, m: u32, d: u32) -> f64 {
    let yy = if m > 2 { y as f64 } else { y as f64 - 1.0 }.trunc();
    let mm = if m > 2 { m as f64 } else { m as f64 + 12.0 }.trunc();
    let a = (yy / 100.0).trunc();
    let b = (2.0 - a + (a / 4.0).trunc()).trunc();
    (365.25 * (yy + 4716.0)).trunc() + (30.6001 * (mm + 1.0)).trunc() + d as f64 + b - 1524.5
}

fn interpolate(y2: f64, y1: f64, y3: f64, n: f64) -> f64 {
    let (a, b) = (y2 - y1, y3 - y2);
    y2 + n / 2.0 * (a + b + n * (b - a))
}
fn interpolate_angles(y2: f64, y1: f64, y3: f64, n: f64) -> f64 {
    let (a, b) = (unwind(y2 - y1), unwind(y3 - y2));
    y2 + n / 2.0 * (a + b + n * (b - a))
}

/// adhan's SolarTime: sun's transit, sunrise and sunset of a day at a place, in decimal UTC hours.
struct SolarTime { lat: f64, lng: f64, s: Solar, prev: Solar, next: Solar, m0: f64, transit: f64, sunrise: f64, sunset: f64 }

impl SolarTime {
    fn new(day: Day, lat: f64, lng: f64) -> SolarTime {
        let jd = julian_day(day.year, day.month, day.day);
        let (s, prev, next) = (solar(jd), solar(jd - 1.0), solar(jd + 1.0));
        let lw = -lng;
        let mut m0 = scale((s.ra + lw - s.ast) / 360.0, 1.0);
        let expected = scale((12.0 - lng / 15.0) / 24.0, 1.0); // keeps m0 on the right calendar day near the date line
        if m0 - expected > 0.5 { m0 -= 1.0 } else if expected - m0 > 0.5 { m0 += 1.0 }
        let theta = unwind(s.ast + 360.985647 * m0);
        let a = unwind(interpolate_angles(s.ra, prev.ra, next.ra, m0));
        let transit = (m0 + quadrant_shift(theta - lw - a) / -360.0) * 24.0;
        let mut t = SolarTime { lat, lng, s, prev, next, m0, transit, sunrise: 0.0, sunset: 0.0 };
        t.sunrise = t.hour_angle(-50.0 / 60.0, false);
        t.sunset = t.hour_angle(-50.0 / 60.0, true);
        t
    }

    fn hour_angle(&self, angle: f64, after: bool) -> f64 {
        let (s, lw) = (self.s, -self.lng);
        let term1 = rad(angle).sin() - rad(self.lat).sin() * rad(s.dec).sin();
        let term2 = rad(self.lat).cos() * rad(s.dec).cos();
        let h0 = deg((term1 / term2).acos());
        let m = if after { self.m0 + h0 / 360.0 } else { self.m0 - h0 / 360.0 };
        let theta = unwind(s.ast + 360.985647 * m);
        let a = unwind(interpolate_angles(s.ra, self.prev.ra, self.next.ra, m));
        let delta = interpolate(s.dec, self.prev.dec, self.next.dec, m);
        let h_big = theta - lw - a;
        let alt = deg((rad(self.lat).sin() * rad(delta).sin() + rad(self.lat).cos() * rad(delta).cos() * rad(h_big).cos()).asin());
        let dm = (alt - angle) / (360.0 * rad(delta).cos() * rad(self.lat).cos() * rad(h_big).sin());
        (m + dm) * 24.0
    }

    fn afternoon(&self, shadow: f64) -> f64 {
        let inverse = shadow + rad((self.lat - self.s.dec).abs()).tan();
        self.hour_angle(deg((1.0 / inverse).atan()), true)
    }
}

/// The nearest day (+1, -1, +2, -2 ...) with a sunrise and a sunset today and tomorrow (AqrabYaum); `None` after half a year.
fn aqrab_yaum(day: Day, lat: f64, lng: f64) -> Option<(SolarTime, SolarTime)> {
    let base = days_from_civil(day.year, day.month, day.day);
    let at = |n: i64| { let (year, month, d) = civil_from_days(base + n); Day { year, month, day: d } };
    let ok = |t: &SolarTime| !t.sunrise.is_nan() && !t.sunset.is_nan();
    for n in 1..=183 {
        for dir in [1, -1] {
            let (today, tomorrow) = (SolarTime::new(at(dir * n), lat, lng), SolarTime::new(at(dir * n + 1), lat, lng));
            if ok(&today) && ok(&tomorrow) { return Some((today, tomorrow)); }
        }
    }
    None
}

/// Moonsighting Committee's seasonal twilight: minutes before sunrise / after sunset (the "general" shafaq).
fn season_minutes(lat: f64, doy: f64, year: i32, evening: bool) -> f64 {
    let l = lat.abs() / 55.0;
    let (a, b, c, d) = if evening { (75.0 + 25.6 * l, 75.0 + 2.05 * l, 75.0 - 9.21 * l, 75.0 + 6.14 * l) } else { (75.0 + 28.65 * l, 75.0 + 19.44 * l, 75.0 + 32.74 * l, 75.0 + 48.1 * l) };
    let (leap, days) = (is_leap(year), if is_leap(year) { 366.0 } else { 365.0 });
    let dyy = if lat >= 0.0 {
        let v = doy + 10.0;
        if v >= days { v - days } else { v }
    } else {
        let v = doy - if leap { 173.0 } else { 172.0 };
        if v < 0.0 { v + days } else { v }
    };
    if dyy < 91.0 { a + (b - a) / 91.0 * dyy }
    else if dyy < 137.0 { b + (c - b) / 46.0 * (dyy - 91.0) }
    else if dyy < 183.0 { c + (d - c) / 46.0 * (dyy - 137.0) }
    else if dyy < 229.0 { d + (c - d) / 46.0 * (dyy - 183.0) }
    else if dyy < 275.0 { c + (b - c) / 46.0 * (dyy - 229.0) }
    else { b + (a - b) / 91.0 * (dyy - 275.0) }
}

/// The five prayers (fajr, dhuhr, asr, maghrib, isha) of a day as Unix ms; NaN where adhan has an invalid date.
pub fn times(lat: f64, lng: f64, method: Method, p: Params, hanafi: bool, day: Day) -> [f64; 5] {
    let moon = method == Method::MoonsightingCommittee;
    let mut solar_time = SolarTime::new(day, lat, lng);
    let mut dhuhr = utc_date(solar_time.transit, day);
    let mut sunrise = utc_date(solar_time.sunrise, day);
    let mut sunset = utc_date(solar_time.sunset, day);
    let tomorrow = day.next();
    let mut tomorrow_solar = SolarTime::new(tomorrow, lat, lng);
    if (sunrise.is_nan() || sunset.is_nan() || tomorrow_solar.sunrise.is_nan()) && let Some((t, tt)) = aqrab_yaum(day, lat, lng) {
        (solar_time, tomorrow_solar) = (t, tt);
        dhuhr = utc_date(solar_time.transit, day);
        sunrise = utc_date(solar_time.sunrise, day);
        sunset = utc_date(solar_time.sunset, day);
    }
    let asr = utc_date(solar_time.afternoon(if hanafi { 2.0 } else { 1.0 }), day);
    let night = (utc_date(tomorrow_solar.sunrise, tomorrow) - sunset) / 1000.0;
    let doy = day_of_year(day);

    let mut fajr = utc_date(solar_time.hour_angle(-p.fajr_angle, false), day);
    if moon && lat >= 55.0 { fajr = add_secs(sunrise, -(night / 7.0)); }
    // the rule for places where the twilight is too short or never ends: the middle of the night
    let safe_fajr = if moon { add_secs(sunrise, js_round(season_minutes(lat, doy, day.year, false) * -60.0)) } else { add_secs(sunrise, -(0.5 * night)) };
    if fajr.is_nan() || safe_fajr > fajr { fajr = safe_fajr; }

    let isha = if p.isha_interval > 0.0 {
        add_secs(sunset, p.isha_interval * 60.0)
    } else {
        let mut isha = utc_date(solar_time.hour_angle(-p.isha_angle, true), day);
        if moon && lat >= 55.0 { isha = add_secs(sunset, night / 7.0); }
        let safe_isha = if moon { add_secs(sunset, js_round(season_minutes(lat, doy, day.year, true) * 60.0)) } else { add_secs(sunset, 0.5 * night) };
        if isha.is_nan() || safe_isha < isha { isha = safe_isha; }
        isha
    };

    let mut maghrib = sunset;
    if p.maghrib_angle != 0.0 {
        let by_angle = utc_date(solar_time.hour_angle(-p.maghrib_angle, true), day);
        if sunset < by_angle && isha > by_angle { maghrib = by_angle; }
    }
    let at = |t: f64, adj: f64| rounded(add_secs(t, adj * 60.0), p.round_up);
    [at(fajr, 0.0), at(dhuhr, p.dhuhr), at(asr, p.asr), at(maghrib, p.maghrib), at(isha, 0.0)]
}
