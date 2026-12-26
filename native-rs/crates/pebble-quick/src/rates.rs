//! Today's exchange rates (the European Central Bank's, through Frankfurter: free, no key).
use std::collections::HashMap;
use std::time::Duration;

/// units per 1 EUR from Frankfurter's `{"rates": {...}}`, with EUR itself as 1.
pub fn parse_rates(body: &str) -> Option<HashMap<String, f64>> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let mut rates: HashMap<String, f64> = v.get("rates")?.as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect();
    if rates.is_empty() { return None }
    rates.insert("EUR".into(), 1.0);
    Some(rates)
}

/// Fetches the day's rates (the caller keeps them for the day). Err with the reason when it could not.
pub fn fetch_rates() -> Result<HashMap<String, f64>, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("PebbleNative")
        .timeout_global(Some(Duration::from_secs(10)))
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build().into();
    let body = agent.get("https://api.frankfurter.dev/v1/latest").call().map_err(|e| e.to_string())?.body_mut().read_to_string().map_err(|e| e.to_string())?;
    parse_rates(&body).ok_or_else(|| "no rates in the answer".into())
}

#[cfg(test)]
mod live {
    /// Today's real rates from Frankfurter. Run by hand: cargo test -p pebble-quick -- --ignored
    #[test]
    #[ignore = "network"]
    fn live_rates() {
        let r = super::fetch_rates().expect("rates");
        assert!(r["USD"] > 0.5 && r["EUR"] == 1.0);
    }
}
