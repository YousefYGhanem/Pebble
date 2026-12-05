//! Which language a message is in (app/shared/speech.ts), to read it aloud with a voice of that language: the script
//! most letters are in, and for Latin letters the common little words of each language.
use crate::re;

const LATIN: [(&str, &[&str]); 8] = [
    ("en", &["the", "and", "is", "you", "to", "of", "it", "that", "in", "for", "with", "this", "are", "what", "your"]),
    ("fr", &["le", "la", "les", "et", "est", "vous", "de", "des", "un", "une", "pour", "que", "pas", "je", "bonjour"]),
    ("es", &["el", "la", "los", "y", "es", "que", "de", "en", "un", "una", "para", "por", "con", "no", "hola"]),
    ("de", &["der", "die", "das", "und", "ist", "nicht", "ich", "sie", "mit", "ein", "eine", "zu", "auf", "für", "auch"]),
    ("it", &["il", "lo", "gli", "e", "è", "che", "di", "un", "una", "per", "non", "sono", "ciao", "della", "con"]),
    ("pt", &["o", "os", "as", "e", "é", "que", "de", "um", "uma", "para", "não", "com", "você", "olá", "do"]),
    ("nl", &["de", "het", "en", "is", "een", "van", "niet", "je", "ik", "dat", "met", "voor", "op", "zijn", "hallo"]),
    ("tr", &["ve", "bir", "bu", "da", "de", "için", "ile", "ne", "mi", "çok", "gibi", "var", "yok", "merhaba", "ben"]),
];

/// "ar", "en", "fr"… for the text (English when it cannot tell).
pub fn speech_language(text: &str) -> &'static str {
    let count = |lo: char, hi: char| text.chars().filter(|c| (lo..=hi).contains(c)).count();
    let arabic = count('\u{600}', '\u{6ff}');
    let scripts: [(&str, usize); 9] = [
        (if arabic > 0 && text.contains(['پ', 'چ', 'ژ', 'گ', 'ک']) { "fa" } else { "ar" }, arabic),
        ("he", count('\u{590}', '\u{5ff}')), ("ru", count('\u{400}', '\u{4ff}')), ("el", count('\u{370}', '\u{3ff}')),
        ("hi", count('\u{900}', '\u{97f}')), ("ja", count('\u{3040}', '\u{30ff}') * 3), ("ko", count('\u{ac00}', '\u{d7af}')),
        ("zh", count('\u{4e00}', '\u{9fff}')), ("latin", text.chars().filter(|c| c.is_ascii_alphabetic() || ('À'..='ÿ').contains(c) || "ĞğİıŞş".contains(*c)).count()),
    ];
    // the first of the highest count wins a tie, as a stable sort
    let (script, letters) = scripts.into_iter().fold(scripts[0], |best, s| if s.1 > best.1 { s } else { best });
    if letters == 0 { return "en" } // no letters at all (numbers, symbols)
    if script != "latin" { return script }
    let lower = text.to_lowercase();
    let words: Vec<&str> = re!(r"[a-zà-ÿğıiş]+").find_iter(&lower).map(|m| m.as_str()).collect();
    let (mut best, mut score) = ("en", 0);
    for (lang, list) in LATIN {
        let s = words.iter().filter(|w| list.contains(w)).count();
        if s > score { (best, score) = (lang, s) }
    }
    best
}
