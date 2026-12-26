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
            && !find.contains(['\r', '\n']) && !replace.contains(['\r', '\n']) && find != replace;
        if !ok { return None }
        Some(Fix { find: in_text(&find, text)?, replace, reason })
    }).take(MAX_FIXES).collect()
}

/// Curly and straight quotes as one letter (an AI often writes ' where Word has ’); each maps to one char, so the
/// char positions of the two strings match.
fn plain(s: &str) -> Vec<char> { s.chars().map(|c| match c { '‘' | '’' => '\'', '“' | '”' => '"', c => c }).collect() }

/// `find` as the document spells it: itself, or the same text with the document's own quotes.
fn in_text(find: &str, text: &str) -> Option<String> {
    if text.contains(find) { return Some(find.to_string()) }
    let (t, f) = (plain(text), plain(find));
    let at = t.windows(f.len()).position(|w| w == f.as_slice())?;
    Some(text.chars().skip(at).take(f.len()).collect())
}

/// What the AI answered, read: an answer that can't be read, or fixes that all missed the text, are errors, so they
/// never show as "nothing to fix".
pub fn read_answer(answer: &str, text: &str) -> Result<Vec<Fix>, String> {
    let unreadable = || "The AI's answer could not be read. Try again.".to_string();
    let (Some(a), Some(b)) = (answer.find('['), answer.rfind(']')) else { return Err(unreadable()) };
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(answer.get(a..=b).ok_or_else(unreadable)?) else { return Err(unreadable()) };
    let fixes = parse_fixes(answer, text);
    if !list.is_empty() && fixes.is_empty() { return Err("The AI's fixes didn't match the document's text. Try again.".into()) }
    Ok(fixes)
}

/// Asks the chosen provider for fixes of `text` (cut at `MAX_TEXT`). Blocking.
pub fn fixes_for(chat: &Chat, s: &settings::Chat, text: &str, stop: &std::sync::atomic::AtomicBool) -> Result<Vec<Fix>, AiError> {
    let text = limit(text);
    read_answer(&chat.complete(s, FIX_PROMPT, text, stop)?, text).map_err(AiError::Provider)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Teh cat sat on the mat. It were happy.";

    #[test]
    fn unreadable_or_all_missed_is_an_error_and_quotes_match_loosely() {
        assert_eq!(read_answer("[]", TEXT), Ok(vec![]));
        assert!(read_answer("no JSON", TEXT).unwrap_err().contains("could not be read"));
        assert!(read_answer(r#"[{"find":"nowhere","replace":"x","why":"?"}]"#, TEXT).unwrap_err().contains("didn't match"));
        let f = read_answer(r#"[{"find":"it's mat","replace":"its mat","why":"grammar"}]"#, "On it’s mat.").unwrap();
        assert_eq!(f[0].find, "it’s mat");
    }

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
        let f = fixes_for(&chat, &settings::Chat { provider: "free".into(), model: String::new(), actions: true, voice_send: true, read_aloud: false, voice: String::new() }, &"aa".repeat(MAX_TEXT), &Default::default()).unwrap();
        assert_eq!(f.len(), 1);
    }
}
