// News feeds (plugins/rss): RSS and Atom without a parser library: the <item>/<entry> blocks and their title, link
// and id, every 15 minutes.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

pub(crate) const DEF: Def = Def {
    id: "rss", name: "News feeds (RSS)", icon: "notes",
    description: "The newest items of RSS or Atom feeds you choose, with a notification for each new one.",
    secrets: &[],
    fields: || vec![
        field("feeds", "Feed addresses", FieldKind::List, true, Value::Null),
        field("notifyNew", "Tell me about new items", FieldKind::Bool, false, json!(true)),
    ],
    make: || Box::new(Rss),
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry { pub title: String, pub link: String, pub id: String }

static CDATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!\[CDATA\[(.*?)\]\]>").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static BLOCKS: LazyLock<[Regex; 2]> = LazyLock::new(|| ["item", "entry"].map(|t| Regex::new(&format!(r"(?s)<{t}[\s>].*?</{t}>")).unwrap()));
static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<title[^>]*>(.*?)</title>").unwrap());
static HREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<link[^>]*href="([^"]+)""#).unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<link[^>]*>(.*?)</link>").unwrap());
static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)&#(x[0-9a-f]+|[0-9]+);").unwrap());
static ID: LazyLock<[Regex; 2]> = LazyLock::new(|| ["guid", "id"].map(|t| Regex::new(&format!(r"(?s)<{t}[^>]*>(.*?)</{t}>")).unwrap()));

fn decode(s: &str) -> String {
    // tags go after the entities are decoded (an escaped <b> in a title is a tag too), &amp; last ("&amp;lt;" is "&lt;")
    let t = CDATA.replace_all(s, "$1");
    // numeric entities (&#8217; &#x2014;) before &amp; is decoded, so "&amp;#38;" stays the text "&#38;"
    let t = NUM.replace_all(&t, |c: &regex::Captures| {
        let n = c[1].strip_prefix(['x', 'X']).map_or_else(|| c[1].parse().ok(), |h| u32::from_str_radix(h, 16).ok());
        n.and_then(char::from_u32).filter(|ch| *ch != '\0').map_or_else(|| c[0].to_string(), String::from)
    });
    let mut t = t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    // until none is left: removing one tag can join the pieces of another ("<scr<b>ipt>")
    loop {
        let next = TAG.replace_all(&t, "").into_owned();
        if next == t { break }
        t = next;
    }
    t.replace("&amp;", "&").trim().to_string()
}

fn first(re: &Regex, b: &str) -> String { re.captures(b).map(|c| decode(&c[1])).unwrap_or_default() }

pub(crate) fn parse_feed(xml: &str) -> Vec<Entry> {
    let mut blocks: Vec<(usize, &str)> = BLOCKS.iter().flat_map(|re| re.find_iter(xml).map(|m| (m.start(), m.as_str()))).collect();
    blocks.sort_by_key(|(at, _)| *at);
    blocks.into_iter().map(|(_, b)| {
        let title = first(&TITLE, b);
        let link = HREF.captures(b).map(|c| c[1].to_string()).unwrap_or_else(|| first(&LINK, b));
        let id = ID.iter().filter_map(|re| re.captures(b).map(|c| (c.get(0).unwrap().start(), decode(&c[1])))).min_by_key(|(at, _)| *at).map(|(_, id)| id).unwrap_or_default();
        let id = if !id.is_empty() { id } else if !link.is_empty() { link.clone() } else { title.clone() };
        Entry { title, link, id }
    }).filter(|e| !e.title.is_empty()).collect()
}

pub(crate) struct Rss;

impl Connector for Rss {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(900)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let mut all = vec![];
        for url in cx.list("feeds") {
            match cx.text(&url, &[]) {
                Ok(xml) => all.extend(parse_feed(&xml).into_iter().take(10)),
                Err(e) => pebble_core::warn!("connectors", "News feeds: {url}: {e}"),
            }
        }
        if let Some(seen) = cx.stored("seen").and_then(Value::as_array).cloned() && cx.flag("notifyNew", true) {
            for i in all.iter().filter(|i| !seen.contains(&json!(i.id))).take(3) { cx.notify(&t("x.rss.new", &[]), &i.title, Some(i.link.clone())) }
        }
        // added to, not replaced: a feed that failed this time keeps its items as seen (no "new" flood when it's back)
        let mut seen: Vec<String> = all.iter().map(|i| i.id.clone()).collect();
        for old in cx.stored("seen").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !seen.iter().any(|s| s == old) { seen.push(old.to_string()); }
        }
        seen.truncate(300);
        cx.set_stored("seen", json!(seen));
        if let Some(top) = all.first() {
            let items = all.iter().skip(1).take(3).map(|i| crate::Item { text: i.title.clone(), link: Some(i.link.clone()) }).collect();
            cx.show("card", Widget { items, link: Some(top.link.clone()), ..widget(Kind::Card, &t("x.rss.title", &[]), top.title.clone(), "notes", Tone::Plain) });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn rss_and_atom() {
        assert_eq!(parse_feed("<rss><channel><item><title><![CDATA[A &amp; B]]></title><link>https://x.io/1</link><guid>g1</guid></item></channel></rss>"),
            [Entry { title: "A & B".into(), link: "https://x.io/1".into(), id: "g1".into() }]);
        assert_eq!(parse_feed(r#"<feed><entry><title>Atom one</title><link href="https://y.io/a"/><id>urn:1</id></entry></feed>"#),
            [Entry { title: "Atom one".into(), link: "https://y.io/a".into(), id: "urn:1".into() }]);
    }

    #[test]
    fn entities_tags_and_missing_ids() {
        assert_eq!(decode("&lt;b&gt;Bold&lt;/b&gt; &amp;lt;"), "Bold &lt;");
        assert_eq!(decode("It&#8217;s &#038; &#x2014; &amp;#38; &#0;"), "It’s & — &#38; &#0;");
        let e = parse_feed("<item><title>No id</title><link>https://z.io/9</link></item><item><description>no title</description></item>");
        assert_eq!(e, [Entry { title: "No id".into(), link: "https://z.io/9".into(), id: "https://z.io/9".into() }]);
    }

    #[test]
    fn newest_on_a_card_and_new_ones_told_up_to_three() {
        let feed = |n: usize| format!("<rss>{}</rss>", (0..n).rev().map(|i| format!("<item><title>T{i}</title><link>https://x.io/{i}</link></item>")).collect::<String>());
        let mut c = cx("rss", json!({ "feeds": ["https://x.io/feed"] }), fake(vec![("https://x.io/feed", 200, &feed(2))]).0);
        Rss.run(&mut c).unwrap();
        assert!(notices(&c).is_empty(), "the first look is no news");
        assert_eq!(shown(&c, "card").unwrap().text, "T1");
        c.net.fetch = fake(vec![("https://x.io/feed", 200, &feed(7))]).0;
        Rss.run(&mut c).unwrap();
        assert_eq!(notices(&c).len(), 3);
        assert_eq!(shown(&c, "card").unwrap().text, "T6");
    }
}
