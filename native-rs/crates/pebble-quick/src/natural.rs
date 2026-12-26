//! A request in plain words ("what's 15% of 80", "set a timer for 10 minutes") rewritten into the bar's own short forms.
use std::sync::LazyLock;

use crate::re;

const LANG_WORDS: &[(&str, &str)] = &[("english", "en"), ("arabic", "ar"), ("french", "fr"), ("spanish", "es"), ("german", "de"), ("italian", "it"),
    ("portuguese", "pt"), ("turkish", "tr"), ("russian", "ru"), ("chinese", "zh"), ("japanese", "ja"), ("korean", "ko"), ("hindi", "hi"), ("urdu", "ur"),
    ("persian", "fa"), ("farsi", "fa"), ("hebrew", "he"), ("dutch", "nl"), ("indonesian", "id"),
    ("الإنجليزية", "en"), ("الانجليزية", "en"), ("الإنكليزية", "en"), ("العربية", "ar"), ("الفرنسية", "fr"), ("الإسبانية", "es"), ("الاسبانية", "es"),
    ("الألمانية", "de"), ("الالمانية", "de"), ("الإيطالية", "it"), ("الايطالية", "it"), ("البرتغالية", "pt"), ("التركية", "tr"), ("الروسية", "ru"),
    ("الصينية", "zh"), ("اليابانية", "ja"), ("الكورية", "ko"), ("الهندية", "hi"), ("الفارسية", "fa"),
    ("الأردية", "ur"), ("الاردية", "ur"), ("العبرية", "he"), ("الهولندية", "nl"), ("الإندونيسية", "id")];

/// language names, longest first, as a regex alternation
static LANG_RE: LazyLock<String> = LazyLock::new(|| {
    let mut names: Vec<&str> = LANG_WORDS.iter().map(|(w, _)| *w).collect();
    names.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    names.join("|")
});

/// "translate X to French" and "how do you say X in French"
static LANG_TO: LazyLock<(regex::Regex, regex::Regex)> = LazyLock::new(|| {
    let langs = &*LANG_RE;
    (regex::Regex::new(&format!(r"(?is)^(?:translate|ترجم)\s+(.+?)\s+(?:to|into|in|إلى|الى|ل)\s*({langs})$")).expect("regex"),
     regex::Regex::new(&format!(r"(?is)^how (?:do|would) (?:you|i) say\s+(.+?)\s+in\s+({langs})$")).expect("regex"))
});

fn lang_code(word: &str) -> &'static str {
    let w = word.to_lowercase();
    LANG_WORDS.iter().find(|(k, _)| *k == w).map_or("en", |(_, v)| v)
}

/// "pounds" is a weight unless the other side is a currency
fn money_name(w: &str) -> Option<&'static str> {
    Some(match w.to_lowercase().as_str() {
        "dollar" | "dollars" | "$" | "دولار" => "USD", "euro" | "euros" | "€" | "يورو" => "EUR", "sterling" | "£" => "GBP", "yen" | "ين" => "JPY",
        "yuan" => "CNY", "rupee" | "rupees" | "روبية" => "INR", "shekel" | "shekels" | "nis" | "شيكل" => "ILS", "lira" | "liras" | "ليرة" => "TRY",
        "franc" | "francs" => "CHF", "won" => "KRW", "real" | "reais" => "BRL", "rand" => "ZAR", "ringgit" => "MYR", "peso" | "pesos" => "MXN",
        "krona" | "kronor" => "SEK",
        _ => return None,
    })
}

fn arabic_unit(w: &str) -> Option<&'static str> {
    Some(match w {
        "ثانية" | "ثواني" | "ثوان" => "s", "دقيقة" | "دقائق" | "دقيقتين" => "m", "ساعة" | "ساعات" | "ساعتين" => "h",
        _ => return None,
    })
}

/// A request in plain words, rewritten into the bar's own short forms (anything else stays as it was).
pub(crate) fn natural(input: &str) -> String {
    let s = re!(r"[?؟!.]+$").replace(input.trim(), "").trim().to_string();
    // polite openings: "hey pip, please", "can you", "could you"
    let s = re!(r"(?i)^(?:(?:hey|hi|ok|okay)\s+)?(?:pip[,:]?\s+)?(?:please\s+|pls\s+|(?:can|could|would) you\s+)?(?:please\s+)?").replace(&s, "").into_owned();
    let mut s = re!(r"^(?:من فضلك|لو سمحت)\s+").replace(&s, "").into_owned();
    // translate: "translate X to/into French", "how do you say X in French"
    for r in [&LANG_TO.0, &LANG_TO.1] {
        if let Some(m) = r.captures(&s) { return format!("tr {} {}", lang_code(&m[2]), &m[1]) }
    }
    if let Some(m) = re!(r"(?is)^translate\s+(.+)$").captures(&s) { return format!("tr {}", &m[1]) }
    // timers: "set a timer for 10 minutes (for tea)", "a 25 minute timer", "remind me in 5 min to stretch", "مؤقت 10 دقائق"
    let first = |m: &regex::Match<'_>| m.as_str().chars().next().unwrap_or('m');
    if let Some(m) = re!(r"(?i)^(?:set |start )?(?:a |an )?timer (?:for |of )?([0-9]+(?:\.[0-9]+)?)\s*(s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?)?(?:\s+(?:for|called|named)\s+(.+))?$").captures(&s) {
        return format!("timer {}{} {}", &m[1], m.get(2).map_or('m', |u| first(&u)), m.get(3).map_or("", |x| x.as_str())).trim().into()
    }
    if let Some(m) = re!(r"(?i)^(?:set |start )?(?:a |an )?([0-9]+(?:\.[0-9]+)?)[ -]?(second|sec|minute|min|hour|hr)s? timer(?:\s+(?:for|called|named)\s+(.+))?$").captures(&s) {
        return format!("timer {}{} {}", &m[1], first(&m.get(2).expect("group")), m.get(3).map_or("", |x| x.as_str())).trim().into()
    }
    if let Some(m) = re!(r"(?i)^remind me in ([0-9]+(?:\.[0-9]+)?)\s*(s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?)(?:\s+(?:to|about)\s+(.+))?$").captures(&s) {
        return format!("timer {}{} {}", &m[1], first(&m.get(2).expect("group")), m.get(3).map_or("", |x| x.as_str())).trim().into()
    }
    if let Some(m) = re!(r"^(?:مؤقت|ذكرني بعد)\s+([0-9]+(?:\.[0-9]+)?)?\s*(\S+)(?:\s+(?:لـ\s*|عن\s+)?(.+))?$").captures(&s)
        && let Some(u) = arabic_unit(&m[2])
    {
        let n = m.get(1).map_or(if m[2].ends_with("ين") { "2" } else { "1" }, |x| x.as_str());
        let name = m.get(3).map_or("", |x| x.as_str());
        // "للشاي" (for the tea): "الشاي"
        let name = match name.strip_prefix("لل") { Some(r) if r.chars().next().is_some_and(|c| !c.is_whitespace()) => format!("ال{r}"), _ => name.to_string() };
        return format!("timer {n}{u} {name}").trim().into()
    }
    // the time somewhere: "what time is it in Tokyo"
    if let Some(m) = re!(r"(?i)^what(?:'s| is)? the time in\s+(.+)$|^what time is it in\s+(.+)$").captures(&s) {
        return format!("time in {}", m.get(1).or(m.get(2)).map_or("", |x| x.as_str()))
    }
    // clipboard: "explain this", "summarize what I copied", "format the json"
    if re!(r"(?i)^(?:explain|اشرح)\s+(?:this|it|that|what i copied|the clipboard|هذا|ما نسخته)$").is_match(&s) { return "explain".into() }
    if re!(r"(?i)^(?:summari[sz]e|sum up|لخص|لخّص)\s+(?:this|it|that|what i copied|the clipboard|هذا|ما نسخته)$").is_match(&s) { return "summarize".into() }
    if re!(r"(?i)^(?:format|pretty ?print|beautify)\s+(?:the |this |my )?json$").is_match(&s) { return "json".into() }
    if let Some(m) = re!(r"(?i)^(?:make it |to |convert (?:it|this) to )(upper|lower|title|camel|snake|kebab)\s*case$").captures(&s) { return m[1].to_lowercase() }
    // sums and conversions: "what's 15% of 80", "calculate 12 times 8", "how much is 100 dollars in euros", "how many miles is 5 km"
    s = re!(r"(?i)^(?:what(?:'s| is)|whats|how much is|how much are|calculate|calc|compute|convert|كم يساوي|كم|احسب|حوّل|حول|ما هو|ما هي)\s+").replace(&s, "").into_owned();
    if let Some(m) = re!(r"(?i)^how many\s+(.+?)\s+(?:is|are|in)\s+(.+)$").captures(&s) { s = format!("{} in {}", &m[2], &m[1]) }
    s = re!(r"(?i)([0-9])\s*(?:percent|per cent|٪)").replace_all(&s, "${1}%").into_owned();
    s = re!(r"(?i)\s+(?:times|multiplied by)\s+").replace_all(&s, " * ").into_owned();
    s = re!(r"(?i)\s+divided by\s+").replace_all(&s, " / ").into_owned();
    s = re!(r"(?i)\s+plus\s+").replace_all(&s, " + ").into_owned();
    s = re!(r"(?i)\s+minus\s+").replace_all(&s, " - ").into_owned();
    s = re!(r"(?i)([0-9])\s*x\s*([0-9])").replace_all(&s, "${1}*${2}").into_owned();
    s = re!(r"\s+(?:into|إلى|الى|بال|ب)\s+").replace_all(&s, " in ").into_owned();
    // money words: "100 dollars in euros" → "100 usd in eur"; "$100 to €" works too
    let money = |w: &str| money_name(w).map(String::from).or_else(|| (w.len() == 3 && w.chars().all(|c| c.is_ascii_alphabetic())).then(|| w.to_uppercase()));
    let pound = |w: &str| matches!(w.to_lowercase().as_str(), "pound" | "pounds");
    if let Some(m) = re!(r"(?i)^([$€£]?)\s*([0-9.,]+)\s*([^\s0-9]+)?\s+(?:in|to)\s+([^\s0-9]+)$").captures(&s) {
        let left = if m[1].is_empty() { m.get(3).map_or("", |x| x.as_str()) } else { &m[1] };
        let right = &m[4];
        let named = |w: &str| money_name(w).is_some();
        let (mut from, mut to) = (money(left), money(right));
        if pound(left) && named(right) { from = Some("GBP".into()) } // "pounds" is money only next to money
        if pound(right) && named(left) { to = Some("GBP".into()) }
        // rewritten only when a money word or sign was used (codes like "usd" already work as typed)
        if let (Some(f), Some(t)) = (from, to)
            && (named(left) || named(right))
        {
            return format!("{} {} in {}", &m[2], f.to_lowercase(), t.to_lowercase())
        }
    }
    s
}
