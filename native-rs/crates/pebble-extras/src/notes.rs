//! Notes (app/renderer/island/NotesPage.svelte + extras `notes.save`): newest first, saved as you type, notes.json
//! in the same shape as Electron Pebble's (`[{ id, text, at }]`) so Import from Pebble can copy it.
use crate::{new_id, read_list, write_json};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Most notes kept.
pub const MAX: usize = 50;
/// Longest note, in characters.
pub const MAX_TEXT: usize = 20_000;

/// A note: its words (the first line is its title) and when it was last typed in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note { pub id: String, pub text: String, pub at: i64 }

/// The notes list and what delete can still undo.
#[derive(Debug)]
pub struct Notes {
    file: PathBuf,
    /// newest first
    pub list: Vec<Note>,
    deleted: Option<(usize, Note)>,
    seq: u32,
}

/// The list title of a note: its first line (empty: the page says "Empty note").
pub fn title(text: &str) -> &str { text.split('\n').next().unwrap_or("").trim() }

impl Notes {
    /// Reads notes.json from the data folder (none yet: an empty list).
    pub fn load(dir: &Path) -> Notes {
        let file = dir.join("notes.json");
        let mut list: Vec<Note> = read_list(&file);
        list.truncate(MAX);
        Notes { file, list, deleted: None, seq: 0 }
    }

    /// Saves the list; the app calls this half a second after the last keystroke.
    pub fn save(&self) -> std::io::Result<()> { write_json(&self.file, &self.list) }

    /// A new empty note at the top (None when the list is full); returns its id.
    pub fn create(&mut self, now: i64) -> Option<String> {
        if self.list.len() >= MAX { return None }
        let id = new_id(now, &mut self.seq);
        self.list.insert(0, Note { id: id.clone(), text: String::new(), at: now });
        Some(id)
    }

    /// The note's new text (cut at 20 000 characters), time-stamped now; false if there is no such note.
    pub fn edit(&mut self, id: &str, text: &str, now: i64) -> bool {
        let Some(n) = self.list.iter_mut().find(|n| n.id == id) else { return false };
        n.text = text.chars().take(MAX_TEXT).collect();
        n.at = now;
        true
    }

    /// Removes a note, keeping it for [`Notes::undo_delete`] (one level, like the island's Undo).
    pub fn delete(&mut self, id: &str) -> bool {
        let Some(i) = self.list.iter().position(|n| n.id == id) else { return false };
        self.deleted = Some((i, self.list.remove(i)));
        true
    }

    /// Puts the last deleted note back where it was; false if there is nothing to undo.
    pub fn undo_delete(&mut self) -> bool {
        let Some((i, n)) = self.deleted.take() else { return false };
        self.list.insert(i.min(self.list.len()), n);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_notes_file_is_kept_aside_before_anything_saves_over_it() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("notes.json"), "[{\"id\":\"1\",\"text\":\"keep me\",").unwrap();
        let n = Notes::load(d.path());
        assert!(n.list.is_empty());
        let aside = std::fs::read_dir(d.path()).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("notes.broken-")).unwrap();
        assert!(std::fs::read_to_string(aside.path()).unwrap().contains("keep me"));
    }

    #[test]
    fn create_edit_delete_undo_and_the_file_shape() {
        let d = tempfile::tempdir().unwrap();
        let mut n = Notes::load(d.path());
        let a = n.create(1000).unwrap();
        let b = n.create(1000).unwrap();
        assert_ne!(a, b);
        assert_eq!(n.list[0].id, b); // newest first
        assert!(n.edit(&a, "Shopping\nmilk", 2000) && !n.edit("nope", "x", 1));
        assert_eq!((title(&n.list[1].text), n.list[1].at), ("Shopping", 2000));
        assert_eq!(title(&n.list[0].text), ""); // the page shows "Empty note"
        n.save().unwrap();
        let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.path().join("notes.json")).unwrap()).unwrap();
        assert_eq!(raw[1], serde_json::json!({ "id": a, "text": "Shopping\nmilk", "at": 2000 }));
        assert!(n.delete(&a) && n.list.len() == 1 && !n.delete(&a));
        assert!(n.undo_delete() && n.list[1].id == a && !n.undo_delete());
        assert_eq!(Notes::load(d.path()).list, n.list);
    }

    #[test]
    fn limits_and_a_broken_entry() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("notes.json"), r#"[{"id":"a","text":"ok","at":1},{"id":5},{"id":"b","text":"x","at":2}]"#).unwrap();
        let mut n = Notes::load(d.path());
        assert_eq!(n.list.len(), 2);
        n.edit("a", &"é".repeat(MAX_TEXT + 5), 3);
        assert_eq!(n.list[0].text.chars().count(), MAX_TEXT);
        for i in 0..MAX { n.create(i as i64); }
        assert_eq!((n.list.len(), n.create(1)), (MAX, None));
    }
}
