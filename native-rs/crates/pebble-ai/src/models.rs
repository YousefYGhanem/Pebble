//! The models you can pick in Settings, from the provider's own list (app/main/ai/models.ts). Empty settings mean
//! "Default ({the provider's `model`})", which the UI shows first.
use crate::AiError;
use crate::providers::{agent, net};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelChoice { pub id: String, pub name: String }

fn choice(id: &str, name: &str) -> ModelChoice { ModelChoice { id: id.into(), name: name.into() } }

/// Chat models of that provider, newest first where it says. API providers need their key. Blocking (15 s at most).
pub fn list_models(provider: &str, key: Option<&str>) -> Result<Vec<ModelChoice>, AiError> {
    let key = key.unwrap_or("");
    match provider {
        // the CLI takes these names itself and keeps them pointed at the newest model of each kind
        "claude-cli" => Ok(vec![choice("opus", "Opus (newest)"), choice("sonnet", "Sonnet (newest)"), choice("haiku", "Haiku (newest)")]),
        // shortcut: one page of 1000 models; Anthropic lists far fewer
        "anthropic" => Ok(anthropic(&get("https://api.anthropic.com/v1/models?limit=1000", &[("x-api-key", key), ("anthropic-version", "2023-06-01")])?)),
        "openai" => Ok(openai(&get("https://api.openai.com/v1/models", &[("authorization", &format!("Bearer {key}"))])?)),
        "deepseek" => Ok(ids(&get("https://api.deepseek.com/models", &[("authorization", &format!("Bearer {key}"))])?)),
        "gemini" => Ok(gemini(&get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=200", &[("x-goog-api-key", key)])?)),
        _ => Ok(vec![]), // free: one model, picked by the service; codex: the one that goes with your ChatGPT plan
    }
}

/// What a Claude model takes, from Anthropic's model list (asked once per model): its max_tokens (at most 64k) and
/// whether it takes effort. Not known now (offline, refused): as before, and asked again next time.
pub(crate) fn anthropic_limits(model: &str, key: &str) -> (u64, bool) {
    static KNOWN: std::sync::Mutex<Option<std::collections::HashMap<String, (u64, bool)>>> = std::sync::Mutex::new(None);
    if let Some(l) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().get(model) { return *l }
    let Ok(m) = get(&format!("https://api.anthropic.com/v1/models/{model}"), &[("x-api-key", key), ("anthropic-version", "2023-06-01")]) else { return (64000, true) };
    let l = limits_of(&m);
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(model.into(), l);
    l
}

fn limits_of(m: &Value) -> (u64, bool) {
    (m["max_tokens"].as_u64().unwrap_or(64000).min(64000), m["capabilities"]["effort"]["low"]["supported"].as_bool() == Some(true))
}

fn get(url: &str, headers: &[(&str, &str)]) -> Result<Value, AiError> {
    let mut req = agent(Some(Duration::from_secs(15))).get(url);
    for (k, v) in headers { req = req.header(*k, *v); }
    let mut res = req.call().map_err(net)?;
    let s = res.status();
    if s == 401 || s == 403 { return Err(AiError::Provider(pebble_core::t("x.chat.keyRefused", &[]))) }
    if !s.is_success() { return Err(AiError::Provider(format!("{} {}", s.as_u16(), s.canonical_reason().unwrap_or("")).trim().into())) }
    serde_json::from_str(&res.body_mut().read_to_string().map_err(net)?).map_err(net)
}

fn list<'a>(v: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> { v[field].as_array().into_iter().flatten() }

fn anthropic(v: &Value) -> Vec<ModelChoice> {
    list(v, "data").filter_map(|m| Some(choice(m["id"].as_str()?, m["display_name"].as_str().or(m["id"].as_str())?))).collect()
}

fn ids(v: &Value) -> Vec<ModelChoice> { list(v, "data").filter_map(|m| m["id"].as_str()).map(|id| choice(id, id)).collect() }

/// Chat models only (not embeddings, speech, images, moderation…), newest first.
fn openai(v: &Value) -> Vec<ModelChoice> {
    let chat = |id: &str| {
        let o_digit = id.strip_prefix('o').and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii_digit());
        (id.starts_with("gpt-") || id.starts_with("chatgpt-") || o_digit)
            && !["audio", "realtime", "transcribe", "tts", "image", "search", "embedding", "instruct"].iter().any(|w| id.contains(w))
    };
    let mut models: Vec<(&str, i64)> = list(v, "data").filter_map(|m| Some((m["id"].as_str()?, m["created"].as_i64().unwrap_or(0)))).filter(|(id, _)| chat(id)).collect();
    models.sort_by_key(|&(_, created)| std::cmp::Reverse(created));
    models.into_iter().map(|(id, _)| choice(id, id)).collect()
}

fn gemini(v: &Value) -> Vec<ModelChoice> {
    let mut out: Vec<ModelChoice> = list(v, "models")
        .filter(|m| list(m, "supportedGenerationMethods").any(|g| g == "generateContent") && m["name"].as_str().is_some_and(|n| n.contains("gemini")))
        .filter_map(|m| { let name = m["name"].as_str()?; Some(choice(name.strip_prefix("models/").unwrap_or(name), m["displayName"].as_str().unwrap_or(name))) })
        .collect();
    out.reverse(); // the API lists older models first
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_providers_list_becomes_chat_models() {
        let o = json!({ "data": [
            { "id": "gpt-4o", "created": 1 }, { "id": "gpt-5-mini", "created": 3 }, { "id": "o3", "created": 2 },
            { "id": "text-embedding-3", "created": 9 }, { "id": "gpt-4o-audio-preview", "created": 9 }, { "id": "omni-moderation", "created": 9 }
        ] });
        assert_eq!(openai(&o).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gpt-5-mini", "o3", "gpt-4o"]);
        let g = json!({ "models": [
            { "name": "models/gemini-1.5", "displayName": "Gemini 1.5", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/embedding-001", "displayName": "E", "supportedGenerationMethods": ["embedContent"] },
            { "name": "models/gemini-2.5-flash", "displayName": "Gemini 2.5 Flash", "supportedGenerationMethods": ["generateContent", "countTokens"] }
        ] });
        assert_eq!(gemini(&g), [choice("gemini-2.5-flash", "Gemini 2.5 Flash"), choice("gemini-1.5", "Gemini 1.5")]);
        assert_eq!(anthropic(&json!({ "data": [{ "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5" }] })), [choice("claude-opus-5-5", "Claude Opus 5.5")]);
        assert_eq!(limits_of(&json!({ "max_tokens": 8192, "capabilities": { "effort": { "low": { "supported": false } } } })), (8192, false));
        assert_eq!(limits_of(&json!({ "max_tokens": 128000, "capabilities": { "effort": { "low": { "supported": true } } } })), (64000, true));
        assert_eq!(limits_of(&json!({ "max_tokens": null, "capabilities": null })), (64000, false));
        assert_eq!(ids(&json!({ "data": [{ "id": "deepseek-chat" }] })), [choice("deepseek-chat", "deepseek-chat")]);
        assert_eq!(list_models("claude-cli", None).unwrap().len(), 3);
        assert!(list_models("free", None).unwrap().is_empty() && list_models("codex-cli", None).unwrap().is_empty());
    }
}
