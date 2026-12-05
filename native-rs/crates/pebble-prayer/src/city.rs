//! Your city's coordinates (Open-Meteo's free geocoding: only the name you typed is sent).

use std::time::Duration;

/// The lookup URL, encoded like `URLSearchParams` (space is `+`).
pub fn city_url(name: &str, language: &str) -> String {
    let enc = |s: &str| s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect::<String>();
    format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language={}", enc(name), enc(language))
}

/// The first result of a geocoding answer as ("Name, Country", lat, lng).
pub fn parse_city(json: &serde_json::Value) -> Option<(String, f64, f64)> {
    let x = json.get("results")?.get(0)?;
    let name = x.get("name")?.as_str()?;
    let city = match x.get("country").and_then(|c| c.as_str()).filter(|c| !c.is_empty()) { Some(c) => format!("{name}, {c}"), None => name.to_string() };
    Some((city, x.get("latitude")?.as_f64()?, x.get("longitude")?.as_f64()?))
}

/// Looks a city up by name (10 s timeout). `None` when nothing is found or the lookup fails.
pub fn find_city(name: &str, language: &str) -> Option<(String, f64, f64)> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("PebbleNative")
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build().into();
    let mut r = agent.get(&city_url(name, language)).call().ok()?;
    if !r.status().is_success() { return None; }
    parse_city(&serde_json::from_str(&r.body_mut().read_to_string().ok()?).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_is_encoded_like_url_search_params() {
        assert_eq!(city_url("Tromsø", "en"), "https://geocoding-api.open-meteo.com/v1/search?name=Troms%C3%B8&count=1&language=en");
        assert_eq!(city_url("New York", "ar"), "https://geocoding-api.open-meteo.com/v1/search?name=New+York&count=1&language=ar");
    }

    #[test]
    fn parses_the_first_result() {
        let j = serde_json::json!({ "results": [{ "name": "Cairo", "country": "Egypt", "latitude": 30.05, "longitude": 31.25 }, { "name": "Other", "latitude": 1.0, "longitude": 2.0 }] });
        assert_eq!(parse_city(&j), Some(("Cairo, Egypt".into(), 30.05, 31.25)));
        let j = serde_json::json!({ "results": [{ "name": "Atlantis", "latitude": 1.0, "longitude": 2.0 }] });
        assert_eq!(parse_city(&j), Some(("Atlantis".into(), 1.0, 2.0)));
        assert_eq!(parse_city(&serde_json::json!({})), None);
        assert_eq!(parse_city(&serde_json::json!({ "results": [] })), None);
    }
}
