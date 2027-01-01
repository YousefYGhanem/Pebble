use std::collections::HashMap;

use pebble_core::time::days_from_civil;
use pebble_quick::{Algo, Answer, Ctx, How, Kind, answer, digest, evaluate, parse_rates};

/// Date.UTC(2026, 10, 17, 10, 0)
const NOW: i64 = 20_774 * 86_400_000 + 10 * 3_600_000;

/// Fixed offsets for the zones the tests use (November: London is on GMT, New York on EST), no Windows call.
fn offset(id: &str, _at: i64) -> Option<i64> {
    match id { "" | "UTC" | "GMT Standard Time" => Some(0), "Tokyo Standard Time" => Some(540), "Eastern Standard Time" => Some(-300), _ => None }
}

fn ctx() -> Ctx {
    let mut c = Ctx::new("en-US", NOW);
    c.zone_offset = offset;
    c
}

fn text(q: &str, c: &Ctx) -> Option<String> {
    match answer(q, c)? { Answer::Text { text, .. } | Answer::Color { text, .. } => Some(text), _ => None }
}

fn with_clip(t: &str) -> Ctx { Ctx { clip: Some(t.into()), ..ctx() } }

fn rated(rates: &[(&str, f64)]) -> Ctx { Ctx { rates: Some(rates.iter().map(|(k, v)| (k.to_string(), *v)).collect::<HashMap<_, _>>()), ..ctx() } }

fn timer(seconds: u64, name: &str) -> Option<Answer> { Some(Answer::Timer { seconds, name: name.into() }) }

fn translate(text: &str, to: &str) -> Option<Answer> { Some(Answer::Translate { text: text.into(), to: to.into() }) }

#[test]
fn now_is_the_vitest_moment() {
    assert_eq!(NOW, days_from_civil(2026, 11, 17) * 86_400_000 + 10 * 3_600_000);
}

#[test]
fn the_calculator_order_brackets_powers_percent_functions_never_eval() {
    let c = ctx();
    assert_eq!(evaluate("2+3*4"), Some(14.0));
    assert_eq!(evaluate("(2+3)*4"), Some(20.0));
    assert_eq!(evaluate("2^3^2"), Some(512.0));
    assert_eq!(evaluate("15% of 80"), Some(12.0));
    assert_eq!(evaluate("50%"), Some(0.5));
    assert_eq!(evaluate("sqrt(16)+abs(-2)"), Some(6.0));
    assert_eq!(evaluate("-(3)"), Some(-3.0));
    assert_eq!(evaluate("1,000 * 2"), Some(2000.0));
    assert_eq!(evaluate("2+"), None);
    assert_eq!(evaluate("alert(1)"), None);
    assert_eq!(evaluate("1/0"), None);
    assert_eq!(text("12*8.5", &c).as_deref(), Some("102"));
    assert_eq!(answer("42", &c), None); // a plain number asks nothing
    assert_eq!(answer("hello world", &c), None);
    assert_eq!(evaluate(&"(".repeat(10_000)), None); // deep brackets end in no answer, not a crash
}

#[test]
fn units_length_mass_temperature_data_not_across_kinds() {
    let c = ctx();
    assert_eq!(text("5 km in miles", &c).as_deref(), Some("3.106856 mi"));
    assert_eq!(text("100 f to c", &c).as_deref(), Some("37.777778 °C"));
    assert_eq!(text("1 gib in mb", &c).as_deref(), Some("1,073.741824 mb"));
    assert_eq!(text("2 kg in lb", &c).as_deref(), Some("4.409245 lb"));
    assert_eq!(answer("5 km in kg", &c), None);
}

#[test]
fn currency_asks_for_the_rates_first_then_converts_through_eur() {
    let c = ctx();
    assert_eq!(answer("100 usd in eur", &c), Some(Answer::Rates));
    let r = rated(&[("EUR", 1.0), ("USD", 1.1), ("ILS", 4.0)]);
    assert_eq!(text("110 usd in eur", &r).as_deref(), Some("100 EUR"));
    assert_eq!(text("11 usd to ils", &r).as_deref(), Some("40 ILS"));
    assert!(matches!(answer("10 kmh in mph", &c), Some(Answer::Text { kind: Kind::Unit, .. }))); // three letters, but a unit
}

#[test]
fn time_zones_the_time_somewhere_and_a_time_from_one_city_in_another() {
    let c = ctx();
    assert_eq!(text("time in tokyo", &c).as_deref(), Some("07:00 PM"));
    assert_eq!(text("9am london in new york", &c).as_deref(), Some("04:00 AM"));
    assert_eq!(answer("9am atlantis in tokyo", &c), None);
    assert!(matches!(answer("time in tokyo", &c), Some(Answer::Text { kind: Kind::Time, sub, .. }) if sub == "Tokyo"));
}

#[cfg(windows)]
#[test]
fn windows_knows_tokyo_has_no_daylight_saving() {
    let c = Ctx::new("en-US", NOW);
    assert_eq!((c.zone_offset)("Tokyo Standard Time", NOW), Some(540));
    assert_eq!((c.zone_offset)("Tokyo Standard Time", NOW + 180 * 86_400_000), Some(540));
    assert_eq!((c.zone_offset)("UTC", NOW), Some(0));
    assert_eq!((c.zone_offset)("No Such Standard Time", NOW), None);
    assert_eq!(text("time in tokyo", &c).as_deref(), Some("07:00 PM"));
}

#[test]
fn translate_tr_text_tr_language_text_arabic_goes_to_english() {
    let c = ctx();
    assert_eq!(answer("tr مرحبا", &c), translate("مرحبا", "en"));
    assert_eq!(answer("tr fr good morning", &c), translate("good morning", "fr"));
    assert_eq!(answer("translate good morning", &c), translate("good morning", "ar"));
    assert_eq!(answer("tr good morning", &Ctx { locale: "ar".into(), ..ctx() }), translate("good morning", "ar"));
}

#[test]
fn clipboard_tools_work_on_what_you_copied_without_a_copy_they_say_so() {
    let c = ctx();
    let clip = |q: &str, t: &str| text(q, &with_clip(t));
    assert_eq!(clip("json", r#"{"a":1}"#).as_deref(), Some("{\n  \"a\": 1\n}"));
    assert_eq!(clip("minify", r#"{ "a": [1, 2] }"#).as_deref(), Some(r#"{"a":[1,2]}"#));
    assert!(matches!(answer("json", &with_clip("not json")), Some(Answer::Text { kind: Kind::Tool, text, .. }) if text.is_empty()));
    assert_eq!(clip("camel", "hello big world").as_deref(), Some("helloBigWorld"));
    assert_eq!(clip("snake", "helloBigWorld").as_deref(), Some("hello_big_world"));
    assert_eq!(clip("kebab", "Hello Big World").as_deref(), Some("hello-big-world"));
    assert_eq!(clip("title", "hello big world").as_deref(), Some("Hello Big World"));
    assert_eq!(clip("base64", "مرحبا").as_deref(), Some("2YXYsdit2KjYpw=="));
    assert_eq!(clip("unbase64", "2YXYsdit2KjYpw==").as_deref(), Some("مرحبا"));
    assert_eq!(clip("url", "a b&c").as_deref(), Some("a%20b%26c"));
    assert_eq!(clip("unurl", "a%20b%26c").as_deref(), Some("a b&c"));
    assert_eq!(clip("count", "one two\nthree").as_deref(), Some("3 words · 13 characters · 2 lines"));
    assert_eq!(clip("count", "hi").as_deref(), Some("1 word · 2 characters · 1 line"));
    assert_eq!(answer("sha256", &with_clip("x")), Some(Answer::Hash { algo: Algo::Sha256, text: "x".into() }));
    assert_eq!(digest(Algo::Sha256, "abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(digest(Algo::Sha1, "abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(answer("upper", &c), Some(Answer::Clip));
    assert!(matches!(answer("uuid", &c), Some(Answer::Text { kind: Kind::Tool, sub, .. }) if sub == "uuid"));
    assert!(text("1731840000", &c).unwrap().contains("2024"));
}

#[test]
fn json_keeps_key_order_empties_and_strings_with_braces() {
    let t = |q: &str, j: &str| text(q, &with_clip(j)).unwrap();
    assert_eq!(t("json", r#"{"b":"{x, y}","a":[],"c":{}}"#), "{\n  \"b\": \"{x, y}\",\n  \"a\": [],\n  \"c\": {}\n}");
    assert_eq!(t("minify", "{\"s\": \"a \\\" b\"}"), "{\"s\":\"a \\\" b\"}");
}

#[test]
fn colours_hex_rgb_and_hsl_into_each_other_pick_asks_main() {
    let c = ctx();
    assert!(matches!(answer("#ff8800", &c), Some(Answer::Color { text, color, .. }) if text == "rgb(255, 136, 0)" && color == "#ff8800"));
    assert_eq!(text("rgb(83, 228, 255)", &c).as_deref(), Some("#53e4ff"));
    assert_eq!(text("hsl(0, 100%, 50%)", &c).as_deref(), Some("#ff0000"));
    assert!(matches!(answer("#abc", &c), Some(Answer::Color { color, .. }) if color == "#aabbcc"));
    assert_eq!(answer("123", &c), None); // a number, not a colour
    assert_eq!(answer("pick", &c), Some(Answer::Pick));
}

#[test]
fn ask_pip_a_question_alone_explain_and_summarize_only_with_something_copied() {
    let c = ctx();
    assert_eq!(answer("ask why is the sky blue", &c), Some(Answer::Ai { how: How::Ask, text: "why is the sky blue".into() }));
    assert_eq!(answer("explain", &c), Some(Answer::Clip));
    assert_eq!(answer("explain", &with_clip("TypeError: x is undefined")), Some(Answer::Ai { how: How::Explain, text: String::new() }));
    assert_eq!(answer("summarize", &with_clip("a long text")), Some(Answer::Ai { how: How::Summarize, text: String::new() }));
    assert_eq!(answer("what is this", &with_clip("secret")), None); // nothing goes to the provider by itself
}

#[test]
fn timers_ten_m_tea_seconds_and_hours_minutes_by_default_timers_lists_them() {
    let c = ctx();
    assert_eq!(answer("timer 10m tea", &c), timer(600, "tea"));
    assert_eq!(answer("timer 90 s", &c), timer(90, ""));
    assert_eq!(answer("timer 1.5h deploy check", &c), timer(5400, "deploy check"));
    assert_eq!(answer("timer 25", &c), timer(1500, ""));
    assert_eq!(answer("timers", &c), Some(Answer::Timers));
    assert_eq!(answer("timer 0", &c), None);
    assert_eq!(answer("timer 9999d", &c), None); // over 7 days
}

#[test]
fn plain_words_in_english_and_arabic_become_the_same_answers() {
    let c = ctx();
    let r = rated(&[("EUR", 1.0), ("USD", 1.1), ("GBP", 0.85), ("ILS", 4.0)]);
    assert_eq!(text("what's 15% of 80?", &c).as_deref(), Some("12"));
    assert_eq!(text("calculate 12 times 8", &c).as_deref(), Some("96"));
    assert_eq!(text("what is 20 percent of 50", &c).as_deref(), Some("10"));
    assert_eq!(text("how many miles is 5 km", &c).as_deref(), Some("3.106856 mi"));
    assert_eq!(text("convert 100 f to c", &c).as_deref(), Some("37.777778 °C"));
    assert_eq!(text("how much is 110 dollars in euros", &r).as_deref(), Some("100 EUR"));
    assert_eq!(text("$11 to shekels", &r).as_deref(), Some("40 ILS"));
    assert_eq!(text("100 euros in pounds", &r).as_deref(), Some("85 GBP")); // pounds next to money: sterling
    assert_eq!(text("2 kg in pounds", &c).as_deref(), Some("4.409245 lb")); // pounds next to a weight: a weight
    assert_eq!(text("what time is it in Tokyo?", &c).as_deref(), Some("07:00 PM"));
    assert_eq!(answer("translate good morning to French", &c), translate("good morning", "fr"));
    assert_eq!(answer("how do you say thank you in Spanish", &c), translate("thank you", "es"));
    assert_eq!(answer("ترجم صباح الخير إلى الفرنسية", &c), translate("صباح الخير", "fr"));
    assert_eq!(answer("please set a timer for 10 minutes for tea", &c), timer(600, "tea"));
    assert_eq!(answer("a 25 minute timer", &c), timer(1500, ""));
    assert_eq!(answer("remind me in 5 min to stretch", &c), timer(300, "stretch"));
    assert_eq!(answer("مؤقت 10 دقائق", &c), timer(600, ""));
    assert_eq!(answer("مؤقت 10 دقائق للشاي", &c), timer(600, "الشاي"));
    assert_eq!(answer("ذكرني بعد 5 دقائق عن الاجتماع", &c), timer(300, "الاجتماع"));
    assert_eq!(answer("مؤقت ساعة لعبة", &c), timer(3600, "لعبة")); // a name that starts with ل keeps it
    assert_eq!(answer("explain this", &with_clip("TypeError")), Some(Answer::Ai { how: How::Explain, text: String::new() }));
    assert_eq!(text("format the json", &with_clip(r#"{"a":1}"#)).as_deref(), Some("{\n  \"a\": 1\n}"));
    // anything else is for Pip: no instant answer
    assert_eq!(answer("what is the capital of Japan", &c), None);
    assert_eq!(answer("hey pip, how are you today?", &c), None);
}

#[test]
fn settings_translations_into_a_chosen_language_tools_and_explain_can_be_switched_off() {
    assert_eq!(answer("tr good morning", &Ctx { translate_to: Some("fr".into()), ..ctx() }), translate("good morning", "fr"));
    assert_eq!(answer("json", &Ctx { clip: Some("{}".into()), tools: false, ..ctx() }), None);
    assert_eq!(answer("explain", &Ctx { clip: Some("x".into()), copy_to_ai: false, ..ctx() }), None);
}

#[test]
fn rates_come_from_frankfurters_answer_with_eur_added() {
    let r = parse_rates(r#"{"amount":1.0,"base":"EUR","date":"2026-11-17","rates":{"USD":1.1,"ILS":4}}"#).unwrap();
    assert_eq!((r["EUR"], r["USD"], r["ILS"]), (1.0, 1.1, 4.0));
    assert_eq!(parse_rates(r#"{"message":"not found"}"#), None);
}

#[test]
fn a_time_the_timer_cannot_count_is_left_to_pip_not_read_as_minutes() {
    let c = ctx();
    for s in ["remind me in 2 months to renew", "set a timer for 1 month", "set a timer for 5 milliseconds", "remind me in 2 meters"] {
        assert!(!matches!(answer(s, &c), Some(Answer::Timer { .. })), "{s}");
    }
    assert_eq!(answer("remind me in 5 mins to stretch", &c), timer(300, "stretch"));
    assert_eq!(answer("set a timer for 2 hrs", &c), timer(7200, ""));
}

#[test]
fn small_conversions_keep_their_digits() {
    let c = ctx();
    assert!(text("1 mm in miles", &c).unwrap().contains("0.000000621371"));
    assert!(text("5 km in miles", &c).unwrap().contains("3.106856"));
}
