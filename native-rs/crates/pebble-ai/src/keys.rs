//! API keys for Pip's chat, in the data folder's `keys.secrets`: `{ provider: DPAPI-encrypted hex }`. Each key is
//! handed only to its own provider, and never logged.
use pebble_core::secrets;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Keys { file: PathBuf, stored: BTreeMap<String, String> }

impl Keys {
    pub fn open(data_dir: &Path) -> Keys {
        let file = data_dir.join("keys.secrets");
        let stored = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Keys { file, stored }
    }

    pub fn has(&self, provider: &str) -> bool { self.stored.contains_key(provider) }

    /// None when there is none, or it is not this Windows user's.
    pub fn get(&self, provider: &str) -> Option<String> { secrets::unprotect(self.stored.get(provider)?) }

    /// Keeps the key (trimmed); an empty one removes it.
    pub fn set(&mut self, provider: &str, key: &str) -> Result<(), String> {
        if !crate::PROVIDERS.iter().any(|p| p.id == provider && p.key) { return Err("this provider needs no key".into()) }
        match key.trim() {
            "" => { self.stored.remove(provider); }
            k => { self.stored.insert(provider.into(), secrets::protect(k).ok_or("could not encrypt the key")?); }
        }
        let value = Value::Object(self.stored.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect());
        pebble_core::store::write_json_atomic(&self.file, &value).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_kept_encrypted_and_only_for_providers_that_take_one() {
        let d = tempfile::tempdir().unwrap();
        let mut k = Keys::open(d.path());
        assert!(!k.has("deepseek"));
        k.set("deepseek", " sk-123 ").unwrap();
        assert!(!std::fs::read_to_string(d.path().join("keys.secrets")).unwrap().contains("sk-123"));
        let k2 = Keys::open(d.path());
        assert_eq!(k2.get("deepseek").as_deref(), Some("sk-123"));
        assert_eq!(k2.get("openai"), None);
        assert!(k.set("claude-cli", "x").is_err());
        k.set("deepseek", "  ").unwrap();
        assert!(!Keys::open(d.path()).has("deepseek"));
    }
}
