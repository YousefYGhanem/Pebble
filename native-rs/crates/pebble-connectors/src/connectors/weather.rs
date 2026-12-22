// Weather (plugins/weather) from Open-Meteo: the city's coordinates once, then the weather every 15 minutes. A blank
// city means your prayer city (the app's Context), or its coordinates.
use super::*;
use crate::api::{enc, js_round};

pub(crate) const DEF: Def = Def {
    id: "weather", name: "Weather", icon: "⛅",
    description: "The weather where you are, from Open-Meteo (free, no account). A chip with the temperature, and a heads-up when rain is coming.",
    secrets: &[],
    fields: || vec![
        field("city", "Your city, e.g. Amsterdam (blank: the one in Settings → Reminders)", FieldKind::Text, true, Value::Null),
        field("unit", "celsius or fahrenheit", FieldKind::Choice(vec!["celsius".into(), "fahrenheit".into()]), false, json!("celsius")),
        field("rainAlert", "Tell me when rain is coming in the next hour", FieldKind::Bool, false, json!(true)),
    ],
    make: || Box::new(Weather::default()),
};

pub(crate) fn icon(code: i64) -> &'static str {
    match code { ..=0 => "☀️", 1..=3 => "⛅", 4..=48 => "🌫️", 49..=67 => "🌧️", 68..=77 => "❄️", 78..=82 => "🌦️", _ => "⛈️" }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Place { pub name: String, pub lat: f64, pub lon: f64 }

pub(crate) fn read_place(geo: &Value) -> Option<Place> {
    let p = &geo["results"][0];
    Some(Place { name: p["name"].as_str()?.into(), lat: p["latitude"].as_f64()?, lon: p["longitude"].as_f64()? })
}

/// (temperature rounded, weather code, rain in the next hour)
pub(crate) fn read_forecast(w: &Value) -> Option<(i64, i64, bool)> {
    let t = js_round(w["current"]["temperature_2m"].as_f64()?);
    let code = w["current"]["weather_code"].as_i64().unwrap_or(0);
    let rain = w["minutely_15"]["precipitation"].as_array().is_some_and(|p| p.iter().take(4).any(|x| x.as_f64().unwrap_or(0.0) >= 0.2));
    Some((t, code, rain))
}

#[derive(Default)]
pub(crate) struct Weather { place: Option<(String, Place)> }

impl Weather {
    fn place(&mut self, cx: &Cx) -> Result<Place, String> {
        let city = cx.str("city");
        if city.is_empty() {
            let (lat, lon) = cx.context.lat_lon.ok_or("Fill in \"city\" in connectors.json")?;
            return Ok(Place { name: cx.context.city.clone().unwrap_or_else(|| "Here".into()), lat, lon });
        }
        if let Some((c, p)) = &self.place && *c == city { return Ok(p.clone()) }
        let lang = cx.context.locale.as_deref().and_then(|l| l.split(['-', '_']).next()).map(|l| format!("&language={}", enc(l))).unwrap_or_default();
        let geo = cx.json(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}{lang}", enc(&city)), &[])?;
        let p = read_place(&geo).ok_or_else(|| format!("Open-Meteo does not know the city \"{city}\""))?;
        self.place = Some((city, p.clone()));
        Ok(p)
    }
}

/// The place's page on MSN Weather: base64 JSON is how that site takes a name and coordinates.
fn forecast_link(p: &Place, unit: &str) -> String {
    use base64::Engine;
    let place = json!({ "l": p.name, "x": p.lon.to_string(), "y": p.lat.to_string() }).to_string();
    let loc = base64::engine::general_purpose::STANDARD.encode(place);
    format!("https://www.msn.com/en-us/weather/forecast/in-{}?loc={}&weadegreetype={}", enc(&p.name), enc(&loc), if unit == "fahrenheit" { "F" } else { "C" })
}

impl Connector for Weather {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(900)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let place = self.place(cx)?;
        let unit = if cx.str("unit") == "fahrenheit" { "fahrenheit" } else { "celsius" };
        let w = cx.json(&format!("https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code&minutely_15=precipitation&forecast_minutely_15=4&temperature_unit={unit}&timezone=auto", place.lat, place.lon), &[])?;
        let (t, code, rain) = read_forecast(&w).ok_or("Open-Meteo sent no temperature")?;
        let ic = icon(code);
        cx.show("now", Widget { value: Some(format!("{t}°")), ..widget(Kind::Chip, "", format!("{ic} {t}°"), ic, Tone::Plain) });
        let line = if rain { "Rain in the next hour" } else { "Dry for the next hour" };
        cx.show("card", Widget { items: lines([line.to_string()]), link: Some(forecast_link(&place, unit)), ..widget(Kind::Card, &place.name, format!("{t}°"), ic, Tone::Plain) });
        if cx.flag("rainAlert", true) && rain && cx.stored("warned") != Some(&json!(true)) {
            cx.notify("Rain is coming", &format!("Rain in {} within the hour.", place.name), None);
        }
        cx.set_stored("warned", json!(rain));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    const GEO: &str = r#"{"results":[{"name":"Amsterdam","latitude":52.37,"longitude":4.89}]}"#;
    fn forecast(rain: f64) -> String { format!(r#"{{"current":{{"temperature_2m":7.5,"weather_code":61}},"minutely_15":{{"precipitation":[0,{rain},0,0,1]}}}}"#) }
    const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast?latitude=52.37&longitude=4.89&current=temperature_2m,weather_code&minutely_15=precipitation&forecast_minutely_15=4&temperature_unit=celsius&timezone=auto";

    #[test]
    #[ignore = "network"]
    fn open_meteo_live() {
        let mut c = cx("weather", json!({ "city": "Amsterdam" }), std::sync::Arc::new(crate::api::http));
        Weather::default().run(&mut c).unwrap();
        assert!(shown(&c, "now").unwrap().text.ends_with('°'));
    }

    #[test]
    fn open_meteo_answers() {
        assert_eq!(read_place(&serde_json::from_str(GEO).unwrap()), Some(Place { name: "Amsterdam".into(), lat: 52.37, lon: 4.89 }));
        assert_eq!(read_place(&json!({})), None);
        assert_eq!(read_forecast(&serde_json::from_str(&forecast(0.3)).unwrap()), Some((8, 61, true)));
        assert_eq!(read_forecast(&serde_json::from_str(&forecast(0.1)).unwrap()), Some((8, 61, false)));
        assert_eq!((icon(0), icon(2), icon(95)), ("☀️", "⛅", "⛈️"));
    }

    #[test]
    fn the_card_opens_a_forecast_site_at_your_city_in_your_unit() {
        // the same link as Pebble's plugins/weather makes; opened by hand on 22 Dec 2026
        let p = Place { name: "Zürich".into(), lat: 47.36667, lon: 8.55 };
        assert_eq!(forecast_link(&p, "celsius"), "https://www.msn.com/en-us/weather/forecast/in-Z%C3%BCrich?loc=eyJsIjoiWsO8cmljaCIsIngiOiI4LjU1IiwieSI6IjQ3LjM2NjY3In0%3D&weadegreetype=C");
        assert!(forecast_link(&p, "fahrenheit").ends_with("=F"));
    }

    #[test]
    fn chip_card_and_rain_is_coming_once() {
        let geo = "https://geocoding-api.open-meteo.com/v1/search?count=1&name=Amsterdam";
        let (f, asked) = fake(vec![(geo, 200, GEO), (FORECAST_URL, 200, &forecast(0.5))]);
        let mut c = cx("weather", json!({ "city": "Amsterdam", "unit": "celsius", "rainAlert": true }), f);
        let mut w = Weather::default();
        w.run(&mut c).unwrap();
        w.run(&mut c).unwrap();
        assert_eq!(shown(&c, "now").unwrap().text, "🌧️ 8°");
        assert_eq!(shown(&c, "card").unwrap().items[0].text, "Rain in the next hour");
        assert_eq!(notices(&c), [("Rain is coming".to_string(), "Rain in Amsterdam within the hour.".to_string())]);
        assert_eq!(asked.lock().unwrap().iter().filter(|u| u.contains("geocoding")).count(), 1, "the city is looked up once");
    }

    #[test]
    fn a_blank_city_uses_the_prayer_place() {
        let mut c = cx("weather", json!({ "city": "" }), fake(vec![(FORECAST_URL, 200, &forecast(0.0))]).0);
        assert!(Weather::default().run(&mut c).is_err());
        c.context.lat_lon = Some((52.37, 4.89));
        c.context.city = Some("Amsterdam".into());
        Weather::default().run(&mut c).unwrap();
        assert_eq!(shown(&c, "card").unwrap().title, "Amsterdam");
    }
}
