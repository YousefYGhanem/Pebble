//! Fix in Word (app/main/ai/word.ts): the AI reads the document's text and proposes fixes; pebble-win's `word` puts
//! the ticked ones in as tracked changes.
use crate::AiError;
use crate::chat::Chat;
use pebble_core::settings;
use serde_json::Value;

/// Longest text sent (and read from Word), in characters: a long document is cut here.
pub const MAX_TEXT: usize = 30_000;
const MAX_FIXES: usize = 25;
const MAX_LEN: usize = 250;

/// Word for word Pebble's (the AI answers with a "why" key).
pub const FIX_PROMPT: &str = "You proofread documents. Find spelling, grammar and clarity problems in the text the user gives you. \
Answer with JSON only, no other text: [{\"find\": \"exact text from the document\", \"replace\": \"the corrected text\", \"why\": \"a few words\"}]. \
\"find\" must be copied exactly from the document, within one paragraph, short (a few words, at most 200 characters) and unique enough to locate. \
At most 25 fixes. Keep the author's meaning and voice. Answer [] when nothing needs fixing.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix { pub find: String, pub replace: String, pub reason: String }

/// What the island's Fix in Word card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordState {
    /// "Reading the document in Word..." / asking the AI (`doc` is empty until it is read)
    Reading { doc: String },
    /// the fixes found; each can be unticked. Empty: "Nothing to fix. Nice writing!"
    Fixes { doc: String, fixes: Vec<Fix> },
    Applying { doc: String },
    /// how many went in as tracked changes
    Done { doc: String, applied: usize },
    /// Word not open, no document, the AI failed...
    Error { doc: String, message: String },
}

/// The text cut to `MAX_TEXT` characters.
pub fn limit(text: &str) -> &str {
    text.char_indices().nth(MAX_TEXT).map_or(text, |(i, _)| &text[..i])
}

/// The fixes in an AI answer that can really be made: valid, found in the text, actually changing something.
/// The JSON is taken from the first `[` to the last `]`, so code fences and chatter around it do no harm.
pub fn parse_fixes(answer: &str, text: &str) -> Vec<Fix> {
    let (Some(a), Some(b)) = (answer.find('['), answer.rfind(']')) else { return vec![] };
    if b < a { return vec![] }
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&answer[a..=b]) else { return vec![] };
    let s = |f: &Value, k: &str| f.get(k).and_then(Value::as_str).map(str::to_owned);
    list.iter().filter_map(|f| {
        let (find, replace, reason) = (s(f, "find")?, s(f, "replace")?, s(f, "why").or_else(|| s(f, "reason"))?);
        let ok = !find.is_empty() && find.chars().count() <= MAX_LEN && replace.chars().count() <= MAX_LEN
            && !find.contains(['\r', '\n']) && !replace.contains(['\r', '\n']) && find != replace && text.contains(&find);
        ok.then_some(Fix { find, replace, reason })
    }).take(MAX_FIXES).collect()
}

/// Asks the chosen provider for fixes of `text` (cut at `MAX_TEXT`). Blocking.
pub fn fixes_for(chat: &Chat, s: &settings::Chat, text: &str) -> Result<Vec<Fix>, AiError> {
    let text = limit(text);
    Ok(parse_fixes(&chat.complete(s, FIX_PROMPT, text)?, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Teh cat sat on the mat. It were happy.";

    #[test]
    fn parses_through_fences_and_chatter() {
        let a = "Sure!\n```json\n[{\"find\":\"Teh cat\",\"replace\":\"The cat\",\"why\":\"typo\"}]\n```\nDone.";
        assert_eq!(parse_fixes(a, TEXT), vec![Fix { find: "Teh cat".into(), replace: "The cat".into(), reason: "typo".into() }]);
    }

    #[test]
    fn drops_what_cannot_be_made() {
        let a = r#"[{"find":"nope","replace":"x","why":"w"},{"find":"It were","replace":"It were","why":"same"},
            {"find":"","replace":"x","why":"w"},{"find":"mat.\nIt","replace":"x","why":"w"},{"find":"It were","replace":"It was"},
            {"find":"It were","replace":"It was","why":"grammar"}, 7]"#;
        let f = parse_fixes(a, TEXT);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].replace, "It was");
    }

    #[test]
    fn bad_answers_give_nothing() {
        for a in ["", "[]", "no json", "] [", "[{\"find\":", "{\"find\":\"a\"}"] { assert!(parse_fixes(a, TEXT).is_empty(), "{a}") }
    }

    #[test]
    fn long_find_and_the_fix_cap() {
        let long = "a".repeat(251);
        let a = format!("[{{\"find\":\"{long}\",\"replace\":\"b\",\"why\":\"w\"}}]");
        assert!(parse_fixes(&a, &long).is_empty());
        let text: String = (0..40).map(|i| format!("w{i} ")).collect();
        let list: Vec<String> = (0..40).map(|i| format!("{{\"find\":\"w{i} \",\"replace\":\"x{i} \",\"why\":\"w\"}}")).collect();
        assert_eq!(parse_fixes(&format!("[{}]", list.join(",")), &text).len(), 25);
    }

    #[test]
    fn text_is_cut_by_characters() {
        let t = "é".repeat(MAX_TEXT + 5);
        assert_eq!(limit(&t).chars().count(), MAX_TEXT);
        assert_eq!(limit("short"), "short");
    }

    #[test]
    fn asks_with_the_prompt_and_the_cut_text() {
        let d = tempfile::tempdir().unwrap();
        let chat = Chat::with_ask(d.path(), Box::new(|a, on| {
            assert_eq!(a.system, FIX_PROMPT);
            assert_eq!(a.messages[0].text.chars().count(), MAX_TEXT);
            on("[{\"find\":\"aa\",\"replace\":\"bb\",\"why\":\"w\"}]");
            Ok(())
        }));
        let f = fixes_for(&chat, &settings::Chat { provider: "free".into(), model: String::new(), read_aloud: false, voice: String::new() }, &"aa".repeat(MAX_TEXT)).unwrap();
        assert_eq!(f.len(), 1);
    }
}
