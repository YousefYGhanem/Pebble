// A text field's editing, without drawing: the text, the caret and selection (on grapheme boundaries, so an emoji or
// an accented letter moves as one), word moves, undo and redo, and the IME's composition shown in place until it is
// committed. Drawing and the window's messages live in field.rs.
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Left, Right, Home, End, Backspace, Delete, Enter, Escape, A, C, X, V, Z, Y }

/// What a key asks the window to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect { None, Changed, Copy(String), Paste, Submit, Cancel }

#[derive(Default, Clone, Debug)]
pub struct Edit {
    pub text: String,
    /// byte offsets; the selection runs between them
    pub caret: usize,
    pub anchor: usize,
    /// the IME's text being composed at the caret, not yet part of `text`
    pub composing: String,
    pub max_len: Option<usize>,
    /// keeps line breaks; Enter starts a new line, Home and End work per line
    pub multiline: bool,
    /// multiline, yet Enter sends and Shift+Enter starts a new line (a chat box)
    pub enter_sends: bool,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
}

impl Edit {
    pub fn new(text: &str) -> Edit { Edit { text: text.into(), caret: text.len(), anchor: text.len(), ..Default::default() } }

    pub fn selection(&self) -> (usize, usize) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    pub fn selected(&self) -> &str { let (a, b) = self.selection(); &self.text[a..b] }

    /// The text as shown: the composition sits at the caret.
    pub fn shown(&self) -> String {
        if self.composing.is_empty() { return self.text.clone() }
        let (a, b) = self.selection();
        format!("{}{}{}", &self.text[..a], self.composing, &self.text[b..])
    }

    fn snapshot(&mut self) {
        self.undo.push((self.text.clone(), self.caret));
        if self.undo.len() > 200 { self.undo.remove(0); }
        self.redo.clear();
    }

    /// Replaces the selection with s (typing, pasting, an IME's result). Line breaks become spaces unless multiline.
    pub fn insert(&mut self, s: &str) -> Effect {
        let s = if self.multiline { s.replace("\r\n", "\n") } else { s.to_string() };
        let s: String = s.chars().map(|c| match c { '\n' if self.multiline => '\n', '\r' | '\n' | '\t' => ' ', c => c })
            .filter(|c| *c == '\n' || !c.is_control()).collect();
        let (a, b) = self.selection();
        let room = self.max_len.map_or(usize::MAX, |m| m.saturating_sub(self.text.chars().count() - self.text[a..b].chars().count()));
        let s: String = s.chars().take(room).collect();
        if s.is_empty() && a == b { return Effect::None }
        self.snapshot();
        self.text.replace_range(a..b, &s);
        self.caret = a + s.len();
        self.anchor = self.caret;
        Effect::Changed
    }

    /// Double-click: the word (or run of spaces or punctuation) under the caret.
    pub fn select_word(&mut self) {
        if let Some((j, w)) = self.text.split_word_bound_indices().find(|(j, w)| self.caret >= *j && self.caret < j + w.len()) {
            self.anchor = j;
            self.caret = j + w.len();
        }
    }

    fn prev(&self, i: usize, word: bool) -> usize {
        if word {
            let mut last = 0;
            for (j, w) in self.text.split_word_bound_indices() {
                if j >= i { break }
                if !w.trim().is_empty() { last = j; }
            }
            return last;
        }
        self.text[..i].grapheme_indices(true).next_back().map_or(0, |(j, _)| j)
    }

    fn next(&self, i: usize, word: bool) -> usize {
        if word {
            return self.text.split_word_bound_indices().map(|(j, w)| j + w.len()).find(|&end| end > i && !self.text[..end].ends_with(' ')).unwrap_or(self.text.len());
        }
        self.text[i..].graphemes(true).next().map_or(i, |g| i + g.len())
    }

    fn go(&mut self, to: usize, extend: bool) -> Effect {
        self.caret = to;
        if !extend { self.anchor = to; }
        Effect::Changed
    }

    fn remove(&mut self, a: usize, b: usize) -> Effect {
        if a == b { return Effect::None }
        self.snapshot();
        self.text.replace_range(a..b, "");
        self.caret = a;
        self.anchor = a;
        Effect::Changed
    }

    pub fn key(&mut self, k: Key, ctrl: bool, shift: bool) -> Effect {
        let (a, b) = self.selection();
        match k {
            Key::Left if a != b && !shift => self.go(a, false),
            Key::Right if a != b && !shift => self.go(b, false),
            Key::Left => self.go(self.prev(self.caret, ctrl), shift),
            Key::Right => self.go(self.next(self.caret, ctrl), shift),
            Key::Home if self.multiline && !ctrl => self.go(self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1), shift),
            Key::End if self.multiline && !ctrl => self.go(self.text[self.caret..].find('\n').map_or(self.text.len(), |i| self.caret + i), shift),
            Key::Home => self.go(0, shift),
            Key::End => self.go(self.text.len(), shift),
            Key::Backspace if a != b => self.remove(a, b),
            Key::Backspace => self.remove(self.prev(a, ctrl), a),
            Key::Delete if a != b => self.remove(a, b),
            Key::Delete => self.remove(a, self.next(a, ctrl)),
            Key::Enter if self.multiline && (shift || !self.enter_sends) => self.insert("\n"),
            Key::Enter => Effect::Submit,
            Key::Escape => Effect::Cancel,
            Key::A if ctrl => { self.anchor = 0; self.caret = self.text.len(); Effect::Changed }
            Key::C if ctrl && a != b => Effect::Copy(self.selected().into()),
            Key::X if ctrl && a != b => { let s = self.selected().to_string(); self.remove(a, b); Effect::Copy(s) }
            Key::V if ctrl => Effect::Paste,
            Key::Z if ctrl && !shift => self.undo(),
            Key::Y if ctrl => self.redo(),
            Key::Z if ctrl => self.redo(),
            _ => Effect::None,
        }
    }

    pub fn undo(&mut self) -> Effect {
        let Some((t, c)) = self.undo.pop() else { return Effect::None };
        self.redo.push((std::mem::replace(&mut self.text, t), self.caret));
        (self.caret, self.anchor) = (c, c);
        Effect::Changed
    }

    pub fn redo(&mut self) -> Effect {
        let Some((t, c)) = self.redo.pop() else { return Effect::None };
        self.undo.push((std::mem::replace(&mut self.text, t), self.caret));
        (self.caret, self.anchor) = (c, c);
        Effect::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_moving_and_deleting_by_graphemes_and_words() {
        let mut e = Edit::new("");
        e.insert("café 👩‍💻 ok");
        e.key(Key::Left, false, false);
        e.key(Key::Left, false, false);
        e.key(Key::Left, false, false); // over "ok" and the space
        e.key(Key::Backspace, false, false); // the whole emoji goes at once
        assert_eq!(e.text, "café  ok");
        e.key(Key::Home, false, false);
        e.key(Key::Right, true, false);
        assert_eq!(&e.text[..e.caret], "café");
        e.key(Key::End, false, false);
        e.key(Key::Backspace, true, false);
        assert_eq!(e.text, "café  ");
    }

    #[test]
    fn double_click_selects_the_word_under_the_caret() {
        let mut e = Edit::new("hello brave world");
        e.caret = 8;
        e.select_word();
        assert_eq!(e.selected(), "brave");
        e.caret = e.text.len(); // past the end: nothing under it, nothing changes
        e.anchor = e.caret;
        e.select_word();
        assert_eq!(e.selected(), "");
    }

    #[test]
    fn selection_copy_cut_paste_undo_redo() {
        let mut e = Edit::new("hello world");
        e.key(Key::Left, true, true); // select "world"
        assert_eq!(e.selected(), "world");
        assert_eq!(e.key(Key::C, true, false), Effect::Copy("world".into()));
        assert_eq!(e.key(Key::X, true, false), Effect::Copy("world".into()));
        assert_eq!(e.text, "hello ");
        assert_eq!(e.key(Key::V, true, false), Effect::Paste);
        e.insert("there\r\nfriend");
        assert_eq!(e.text, "hello there  friend");
        e.key(Key::Z, true, false);
        assert_eq!(e.text, "hello ");
        e.key(Key::Z, true, false);
        assert_eq!(e.text, "hello world");
        e.key(Key::Y, true, false);
        assert_eq!(e.text, "hello ");
        e.key(Key::A, true, false);
        assert_eq!(e.selected(), "hello ");
    }

    #[test]
    fn composition_shows_in_place_and_limits_hold() {
        let mut e = Edit::new("ab");
        e.key(Key::Left, false, false);
        e.composing = "日本".into();
        assert_eq!(e.shown(), "a日本b");
        assert_eq!(e.text, "ab");
        e.composing.clear();
        e.insert("日本語");
        assert_eq!(e.text, "a日本語b");
        let mut short = Edit { max_len: Some(5), ..Edit::new("abc") };
        short.insert("defgh");
        assert_eq!(short.text, "abcde");
        assert_eq!(short.key(Key::Enter, false, false), Effect::Submit);
    }

    #[test]
    fn a_chat_box_sends_on_enter_and_breaks_lines_on_shift_enter() {
        let mut e = Edit { multiline: true, enter_sends: true, ..Edit::default() };
        e.insert("hi");
        assert_eq!(e.key(Key::Enter, false, true), Effect::Changed);
        assert_eq!(e.text, "hi\n");
        assert_eq!(e.key(Key::Enter, false, false), Effect::Submit);
    }

    #[test]
    fn multiline_keeps_lines_and_moves_per_line() {
        let mut e = Edit { multiline: true, ..Edit::default() };
        e.insert("one\r\ntwo");
        assert_eq!(e.text, "one\ntwo");
        assert_eq!(e.key(Key::Home, false, false), Effect::Changed);
        assert_eq!(e.caret, 4, "the start of the second line");
        e.key(Key::Left, false, false);
        e.key(Key::Home, false, false);
        assert_eq!(e.caret, 0);
        e.key(Key::End, false, false);
        assert_eq!(e.caret, 3, "the end of the first line");
        e.key(Key::Enter, false, false);
        assert_eq!(e.text, "one\n\ntwo");
        let mut one = Edit::default();
        one.insert("a\nb");
        assert_eq!(one.text, "a b", "a one-line field still flattens");
    }
}
