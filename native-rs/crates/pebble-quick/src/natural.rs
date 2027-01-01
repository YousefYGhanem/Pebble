//! A request in plain words ("what's 15% of 80", "set a timer for 10 minutes") rewritten into the bar's own short forms.
use std::sync::LazyLock;

use crate::re;

/// language names → codes: other spellings than the words Pebble has for them
const SPELLINGS: &[(&str, &str)] = &[("english", "en"), ("arabic", "ar"), ("french", "fr"), ("spanish", "es"), ("german", "de"), ("italian", "it"),
    ("portuguese", "pt"), ("turkish", "tr"), ("russian", "ru"), ("chinese", "zh"), ("japanese", "ja"), ("korean", "ko"), ("hindi", "hi"), ("urdu", "ur"),
    ("persian", "fa"), ("farsi", "fa"), ("hebrew", "he"), ("dutch", "nl"), ("indonesian", "id"),
    ("الإنجليزية", "en"), ("الانجليزية", "en"), ("الإنكليزية", "en"), ("العربية", "ar"), ("الفرنسية", "fr"), ("الإسبانية", "es"), ("الاسبانية", "es"),
    ("الألمانية", "de"), ("الالمانية", "de"), ("الإيطالية", "it"), ("الايطالية", "it"), ("البرتغالية", "pt"), ("التركية", "tr"), ("الروسية", "ru"),
    ("الصينية", "zh"), ("اليابانية", "ja"), ("الكورية", "ko"), ("الهندية", "hi"), ("الفارسية", "fa"),
    ("الأردية", "ur"), ("الاردية", "ur"), ("العبرية", "he"), ("الهولندية", "nl"), ("الإندونيسية", "id")];

/// The spellings above and the names in every language Pebble speaks (i18n: lang.*). A Turkish "İngilizce" is kept as
/// written, lowered, and typed with a plain i.
static LANG_WORDS: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let mut all: Vec<(String, String)> = SPELLINGS.iter().map(|(w, c)| (w.to_string(), c.to_string())).collect();
    for (key, name) in pebble_core::i18n::in_every_language("lang.") {
        let low = name.to_lowercase();
        let plain = low.replace('\u{307}', "");
        for n in [name, low, plain] { if !all.iter().any(|(w, _)| *w == n) { all.push((n, key["lang.".len()..].to_string())) } }
    }
    all
});

/// language names, longest first, as a regex alternation
static LANG_RE: LazyLock<String> = LazyLock::new(|| {
    let mut names: Vec<&str> = LANG_WORDS.iter().map(|(w, _)| w.as_str()).collect();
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
    LANG_WORDS.iter().find(|(k, _)| *k == w).map_or("en", |(_, v)| v.as_str())
}

/// "pounds" is a weight unless the other side is a currency
fn money_name(w: &str) -> Option<&'static str> {
    Some(match w.to_lowercase().as_str() {
        "dollar" | "dollars" | "$" | "دولار" | "dólar" | "dólares" | "dolar" | "доллар" | "доллара" | "долларов" | "美元" => "USD", "euro" | "euros" | "€" | "يورو" | "евро" | "avro" | "欧元" => "EUR", "sterling" | "£" => "GBP", "yen" | "ين" | "日元" => "JPY",
        "yuan" | "人民币" => "CNY", "rupee" | "rupees" | "روبية" => "INR", "shekel" | "shekels" | "nis" | "شيكل" => "ILS", "lira" | "liras" | "ليرة" => "TRY",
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

/// City names that are not the time zone's own.
fn city(name: &str) -> &str {
    match name.to_lowercase().as_str() {
        "tokio" | "tóquio" | "токио" | "东京" | "طوكيو" => "tokyo",
        "londres" | "londra" | "лондон" | "лондоне" | "伦敦" | "لندن" => "london",
        "nueva york" | "nova york" | "нью-йорке" | "纽约" | "نيويورك" => "new york",
        "париже" | "巴黎" | "باريس" => "paris",
        "moscú" | "moscou" | "moskau" | "moskova" | "москве" | "莫斯科" | "موسكو" => "moscow",
        "北京" | "上海" => "shanghai",
        "berlín" | "berlim" | "柏林" | "берлине" => "berlin",
        _ => name,
    }
}

/// Stunde and saat are hours, saniye seconds, dakika minutes.
fn timer_unit(u: &str) -> char {
    let u = u.to_lowercase();
    if u.starts_with("sa") && !u.starts_with("san") || u.starts_with("st") { return 'h' }
    match u.chars().next() { Some('s' | 'с' | '秒') => 's', Some('m' | 'м' | 'd' | '分') => 'm', _ => 'h' }
}

/// The requests of `local` that name a language: "traduce X al francés", "把X翻译成法语", "X Fransızcaya çevir".
static LOCAL_TO: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| {
    let langs = &*LANG_RE;
    [format!(r"(?is)^(?:{ASK})\s+(.+?)\s+(?:al?|en|ins?|auf|para(?: o)?|на)\s+({langs})$"), format!(r"(?is)^(?:把|将)?(.+?)(?:翻译|译)[成为]({langs})$"),
        format!(r"(?is)^(.+?)\s+({langs})['’]?\p{L}*\s+çevir$", L = "{L}")].map(|r| regex::Regex::new(&r).expect("regex"))
});
const ASK: &str = "traduce|traducir|traduis|traduire|übersetze?|traduza|traduz|traduzir|переведи|перевести";

/// The same requests in Spanish, French, German, Portuguese, Turkish, Russian and Chinese, in the bar's own forms;
/// Err: not a whole request, only its words put in the bar's order (or as they were).
fn local(s: &str) -> Result<String, String> {
    for r in LOCAL_TO.iter() {
        if let Some(m) = r.captures(s) { return Ok(format!("tr {} {}", lang_code(&m[2]), &m[1])) }
    }
    if let Some(m) = re!(r"(?is)^(?:traduce|traducir|traduis|traduire|übersetze?|traduza|traduz|traduzir|переведи|перевести|翻译)\s+(.+)$").captures(s) { return Ok(format!("tr {}", &m[1])) }
    if let Some(m) = re!(r"(?i)^(?:temporizador|minuteur|timer|таймер)\s+(?:de|für|para|pour|von|на)?\s*([0-9]+)\s*((?:se[cgk]|min|heure|hora|stunde|сек|мин|час)\p{L}*)$").captures(s)
        .or_else(|| re!(r"(?i)^([0-9]+)\s*(saniye|dakika|saat)(?:lik)?\s+(?:zamanlayıcı|sayaç)$").captures(s))
        .or_else(|| re!(r"^([0-9]+)\s*(秒|分|小时)钟?的?(?:计时器?|定时器?|倒计时)$").captures(s)) { return Ok(format!("timer {}{}", &m[1], timer_unit(&m[2]))) }
    if let Some(m) = re!(r"(?i)^(?:qué hora es en|quelle heure est-il à|wie spät ist es in|wie viel uhr ist es in|que horas são em|который час в|сколько времени в|كم الساعة في)\s+(.+)$").captures(s)
        .or_else(|| re!(r"(?i)^(.+?)['’]\p{L}+\s+saat kaç$").captures(s))
        .or_else(|| re!(r"^(.+?)(?:现在)?(?:是)?几点了?$").captures(s)) { return Ok(format!("time in {}", city(&m[1]))) }
    let s = re!(r"(?i)^(?:cuánto (?:es|son)|combien font|wie viel (?:ist|sind)|quanto (?:é|são)|сколько будет)\s+").replace(s, "");
    let s = re!(r"(?i)([0-9]\s*%)\s*(?:de|von|от|من)\s+").replace(&s, "${1} of ").into_owned();
    if let Some(m) = re!(r"^([0-9.,]+)\s*(\D+?)(?:兑换成|换成|是多少)\s*(\D+)$").captures(&s)
        .or_else(|| re!(r"(?i)^([0-9.,]+)\s*(\S+)\s+(?:en|em|в|→|kaç)\s+(\S+)$").captures(&s)) { return Err(format!("{} {} in {}", &m[1], m[2].trim(), &m[3])) }
    Err(s)
}

/// "1.234,5" as most of Europe and Brazil write it → "1234.5" (a colour's commas stay).
pub(crate) fn points(s: &str, locale: &str) -> String {
    if !["es", "fr", "de", "pt", "tr", "ru"].iter().any(|l| locale.starts_with(l)) || re!(r"(?i)^(?:rgb|hsl)").is_match(s) { return s.into() }
    re!(r"[0-9]+(?:[.,][0-9]+)+").replace_all(s, |m: &regex::Captures| {
        let n = &m[0];
        if re!(r"^(?:[0-9]{1,3}(?:\.[0-9]{3})+(?:,[0-9]+)?|[0-9]+,[0-9]+)$").is_match(n) { n.replace('.', "").replace(',', ".") } else { n.to_string() }
    }).into_owned()
}

/// A request in plain words, rewritten into the bar's own short forms (anything else stays as it was).
pub(crate) fn natural(input: &str) -> String {
    let s = re!(r"[?؟!.？。！]+$").replace(input.trim(), "").trim_start_matches('¿').trim().to_string();
    // polite openings: "hey pip, please", "can you", "could you"
    let s = re!(r"(?i)^(?:(?:hey|hi|ok|okay)\s+)?(?:pip[,:]?\s+)?(?:please\s+|pls\s+|(?:can|could|would) you\s+)?(?:please\s+)?").replace(&s, "").into_owned();
    let mut s = re!(r"^(?:من فضلك|لو سمحت)\s+").replace(&s, "").into_owned();
    // translate: "translate X to/into French", "how do you say X in French"
    for r in [&LANG_TO.0, &LANG_TO.1] {
        if let Some(m) = r.captures(&s) { return format!("tr {} {}", lang_code(&m[2]), &m[1]) }
    }
    if let Some(m) = re!(r"(?is)^translate\s+(.+)$").captures(&s) { return format!("tr {}", &m[1]) }
    s = match local(&s) { Ok(whole) => return whole, Err(words) => words };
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
    s = re!(r"\s+(?:into|إلى|الى)\s+").replace_all(&s, " in ").into_owned();
    s = re!(r"^([0-9.,]+\s*\S+)\s+بال?\s*(\S+)$").replace(&s, "${1} in ${2}").into_owned(); // "100 دولار باليورو"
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
