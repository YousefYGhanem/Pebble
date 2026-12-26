// The clipboard history (Electron: trimClips, looksSecret, maskSecret in shared/extras.ts and the clip.* actions).
// Memory only: never written to disk.

/// Items kept besides the pinned ones.
pub const MAX: usize = 25;
/// Pictures are big: only the newest few unpinned ones stay.
pub const MAX_PICTURES: usize = 8;
/// A longer copy is not listed: part of it, pasted back, would look like all of it.
pub const MAX_TEXT: usize = 1_000_000;

/// A copied picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// the picture as PNG
    pub png: Vec<u8>,
    /// size, px
    pub width: u32,
    /// size, px
    pub height: u32,
    /// a small PNG preview for the list (at most 96 px each way)
    pub thumb: Vec<u8>,
}

/// What was copied.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// copied text
    Text(String),
    /// a copied picture (when there was no text)
    Picture(Picture),
}

/// One entry of the history.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// stable while it is in the list
    pub id: u64,
    /// what was copied
    pub content: Content,
    /// when it was (last) copied, ms since 1970
    pub at: i64,
    /// kept at the top, never pushed out
    pub pinned: bool,
}

/// The Clipboard page's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// everything
    All,
    /// text only
    Text,
    /// pictures only
    Pictures,
}

/// The history: pinned items first, then newest first.
#[derive(Default, Debug)]
pub struct History {
    items: Vec<Item>,
    next_id: u64,
}

impl History {
    /// Every item, in display order.
    pub fn items(&self) -> &[Item] { &self.items }

    /// The items a tab shows.
    pub fn filtered(&self, f: Filter) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| match f {
            Filter::All => true,
            Filter::Text => matches!(i.content, Content::Text(_)),
            Filter::Pictures => matches!(i.content, Content::Picture(_)),
        })
    }

    /// The item with this id.
    pub fn get(&self, id: u64) -> Option<&Item> { self.items.iter().find(|i| i.id == id) }

    /// Adds a copy (blank and huge texts are skipped); the same content again moves to the top. Returns its id.
    pub fn push(&mut self, content: Content, now: i64) -> Option<u64> {
        let content = match content {
            Content::Text(t) if t.trim().is_empty() || t.chars().count() > MAX_TEXT => return None,
            c => c,
        };
        let id = match self.items.iter_mut().find(|i| i.content == content) {
            Some(old) => { old.at = now; old.id }
            None => {
                self.next_id += 1;
                self.items.push(Item { id: self.next_id, content, at: now, pinned: false });
                self.next_id
            }
        };
        self.tidy();
        Some(id)
    }

    /// Pins or unpins an item.
    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) { i.pinned = !i.pinned }
        self.tidy();
    }

    /// Removes one item; keep it to undo with restore.
    pub fn remove(&mut self, id: u64) -> Option<Item> {
        let at = self.items.iter().position(|i| i.id == id)?;
        Some(self.items.remove(at))
    }

    /// Removes every unpinned item (pinned ones stay); keep them to undo with restore.
    pub fn clear(&mut self) -> Vec<Item> {
        let (pinned, gone) = std::mem::take(&mut self.items).into_iter().partition(|i| i.pinned);
        self.items = pinned;
        gone
    }

    /// Puts removed items back in their places (undo); one copied again meanwhile is not doubled.
    pub fn restore(&mut self, items: Vec<Item>) {
        for i in items {
            if !self.items.iter().any(|o| o.content == i.content) { self.items.push(i) }
        }
        self.tidy();
    }

    fn tidy(&mut self) {
        self.items.sort_by_key(|i| (!i.pinned, std::cmp::Reverse((i.at, i.id))));
        let mut kept = 0;
        let mut pictures = 0;
        self.items.retain(|i| {
            if i.pinned { return true }
            kept += 1;
            if matches!(i.content, Content::Picture(_)) { pictures += 1 }
            kept <= MAX && (pictures <= MAX_PICTURES || !matches!(i.content, Content::Picture(_)))
        });
    }
}

/// Copied text that looks like a key, token or password: one word, long, of mixed letters and digits, or a known prefix.
pub fn looks_secret(text: &str) -> bool {
    let s = text.trim();
    if s.chars().count() < 16 || s.chars().any(char::is_whitespace) { return false }
    const PREFIXES: [&str; 13] = ["sk-", "sk_", "pk_", "rk_", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "AKIA", "AIza", "eyJ", "xox"];
    if PREFIXES.iter().any(|p| s.starts_with(p)) && (!s.starts_with("xox") || matches!(s.as_bytes().get(3..5), Some([b'a' | b'b' | b'p' | b'r', b'-']))) {
        return true
    }
    // not a path, an address or a file name
    s.chars().count() >= 24 && s.chars().any(|c| c.is_ascii_lowercase()) && s.chars().any(|c| c.is_ascii_uppercase())
        && s.chars().any(|c| c.is_ascii_digit()) && !s.contains(['\\', ':', '.'])
}

/// The text as the list shows it: a secret only by its ends ("sk-a••••••mnop"), anything else as it is.
pub fn mask(text: &str) -> String {
    if !looks_secret(text) { return text.to_string() }
    let c: Vec<char> = text.trim().chars().collect();
    format!("{}••••••{}", c[..4].iter().collect::<String>(), c[c.len() - 4..].iter().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Content { Content::Text(s.into()) }
    fn pic(n: u8) -> Content { Content::Picture(Picture { png: vec![n], width: 1, height: 1, thumb: vec![n] }) }
    fn ids(h: &History) -> Vec<u64> { h.items().iter().map(|i| i.id).collect() }

    #[test]
    fn secrets_show_only_their_ends() {
        for s in ["sk-ant-api03-abcdefghijklmnop", "ghp_1234567890abcdefghijklmnop", "eyJhbGciOiJIUzI1NiJ9.e30.abc", "Zq8Lm3Pw9Xr2Tk7Vb4Nc6Hd1Fs5Gj0Yy", "xoxb-1234567890123"] {
            assert!(looks_secret(s), "{s}");
        }
        for s in ["hello world, this is a sentence", r"C:\Users\Yousef\Projects\Pebble2", "https://github.com/YousefYGhanem/Pebble", "short", "ComponentName.svelte2X", "xoxo-1234567890123"] {
            assert!(!looks_secret(s), "{s}");
        }
        assert_eq!(mask("sk-ant-api03-abcdefghijklmnop"), "sk-a••••••mnop");
        assert_eq!(mask("hello there"), "hello there");
    }

    #[test]
    fn newest_first_and_duplicates_move_up() {
        let mut h = History::default();
        let a = h.push(text("a"), 1).unwrap();
        h.push(text("b"), 2);
        assert_eq!(h.push(text("a"), 3), Some(a));
        assert_eq!(h.items().iter().map(|i| i.at).collect::<Vec<_>>(), [3, 2]);
        assert_eq!(h.push(text("  \n"), 4), None);
        h.push(text(&"x".repeat(6000)), 5);
        assert!(matches!(&h.items()[0].content, Content::Text(t) if t.len() == 6000), "a long copy is kept whole");
        assert_eq!(h.push(text(&"x".repeat(MAX_TEXT + 1)), 6), None);
    }

    #[test]
    fn pinned_stay_first_and_are_never_pushed_out() {
        let mut h = History::default();
        let first = h.push(text("first"), 0).unwrap();
        h.toggle_pin(first);
        for n in 1..=30 { h.push(text(&n.to_string()), n); }
        assert_eq!(h.items().len(), MAX + 1);
        assert_eq!(h.items()[0].id, first);
        assert!(matches!(&h.items()[1].content, Content::Text(t) if t == "30"));
        h.toggle_pin(first);
        assert_eq!(h.items().len(), MAX); // unpinned: the oldest now
        assert!(h.get(first).is_none());
    }

    #[test]
    fn only_the_newest_pictures_stay() {
        let mut h = History::default();
        h.push(text("t"), 0);
        for n in 0..10 { h.push(pic(n), 1 + n as i64); }
        assert_eq!(h.filtered(Filter::Pictures).count(), MAX_PICTURES);
        assert_eq!(h.filtered(Filter::Text).count(), 1);
        assert_eq!(h.filtered(Filter::All).count(), MAX_PICTURES + 1);
        assert_eq!(h.items()[0].content, pic(9));
    }

    #[test]
    fn remove_and_clear_undo() {
        let mut h = History::default();
        for n in 1..=3 { h.push(text(&n.to_string()), n); }
        h.toggle_pin(1);
        let before = ids(&h);
        let one = h.remove(2).unwrap();
        assert_eq!(ids(&h), [1, 3]);
        h.restore(vec![one]);
        assert_eq!(ids(&h), before);
        let gone = h.clear();
        assert_eq!(ids(&h), [1]); // pinned ones stay
        h.push(text("2"), 9); // copied again meanwhile
        h.restore(gone);
        assert_eq!(h.items().len(), 3);
    }
}
