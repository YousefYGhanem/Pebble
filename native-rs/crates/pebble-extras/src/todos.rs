//! Tasks (shared/extras.ts, extras/index.ts): text up to 300 characters, an optional time of day, daily repeat; the
//! next one, "done/total" for today, due reminders (fired once, snooze), todos.json in Electron Pebble's shape.
use crate::{DAY_MS, Local, new_id, read_list, write_json};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Most tasks kept.
pub const MAX: usize = 100;
/// Longest task text, in characters.
pub const MAX_TEXT: usize = 300;
/// The reminder's "In 10 min" button.
pub const SNOOZE_MINUTES: i64 = 10;

/// A task: an optional time (a reminder on the island), done, and every day again if it repeats.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub at: i64,
    #[serde(default)]
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at: Option<i64>,
    /// when to remind (ms since 1970)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily: Option<bool>,
}

/// Ticked or unticked; a daily task ticked moves on to its next day (and is open again).
pub fn toggle_todo(t: &Todo, now: i64) -> Todo {
    let mut t = t.clone();
    if t.done { t.done = false; t.done_at = None; return t }
    if let (Some(true), Some(mut due)) = (t.daily, t.due) {
        // shortcut: whole 24 hours, so across a daylight-saving change the clock time moves by an hour; fix with a zone-aware step
        while due <= now { due += DAY_MS }
        t.done_at = Some(now);
        t.due = Some(due);
        return t;
    }
    t.done = true;
    t.done_at = Some(now);
    t
}

/// The next reminder to give: the earliest open task with a time.
pub fn next_due(list: &[Todo]) -> Option<&Todo> {
    list.iter().filter(|t| !t.done && t.due.is_some()).min_by_key(|t| t.due)
}

/// Today's tasks (due today, ticked today, or open with no time) and how many are done: "4/5 done today".
pub fn today_progress(list: &[Todo], now: i64, local: Local) -> (u32, u32) {
    let today = |t: Option<i64>| t.is_some_and(|t| local.same_day(t, now));
    let mine = list.iter().filter(|t| today(t.due) || today(t.done_at) || (t.due.is_none() && !t.done));
    mine.fold((0, 0), |(done, total), t| (done + u32::from(today(t.done_at)), total + 1))
}

/// A time of day as the due time: today at hour:minute, or tomorrow's if that has passed (the add form's time field).
pub fn due_at(now: i64, local: Local, hour: u32, minute: u32) -> i64 {
    let t = local.day_start(now) + i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000;
    if t <= now { t + DAY_MS } else { t }
}

/// The task list and what delete can still undo.
#[derive(Debug)]
pub struct Todos {
    file: PathBuf,
    /// newest first
    pub list: Vec<Todo>,
    deleted: Option<(usize, Todo)>,
    seq: u32,
}

impl Todos {
    /// Reads todos.json from the data folder (none yet: empty).
    pub fn load(dir: &Path) -> Todos {
        let file = dir.join("todos.json");
        let mut list: Vec<Todo> = read_list(&file);
        list.truncate(MAX);
        Todos { file, list, deleted: None, seq: 0 }
    }

    /// Saves the list; the app calls it after every change that returned true or an id.
    pub fn save(&self) -> std::io::Result<()> { write_json(&self.file, &self.list) }

    /// A new task at the top: trimmed, cut at 300 characters; None if it is empty. Returns its id.
    /// A full list gives up its oldest finished task; one of open tasks only takes no more (None).
    pub fn add(&mut self, text: &str, due: Option<i64>, daily: bool, now: i64) -> Option<String> {
        let text: String = text.trim().chars().take(MAX_TEXT).collect();
        if text.is_empty() { return None }
        if self.list.len() >= MAX { let i = self.list.iter().rposition(|t| t.done)?; self.list.remove(i); }
        let id = new_id(now, &mut self.seq);
        self.list.insert(0, Todo { id: id.clone(), text, at: now, done: false, done_at: None, due: due.filter(|&d| d > 0), daily: daily.then_some(true) });
        Some(id)
    }

    /// Ticks an open task (the reminder's Done); false when it is ticked already, or gone.
    pub fn finish(&mut self, id: &str, now: i64) -> bool { self.list.iter().any(|t| t.id == id && !t.done) && self.toggle(id, now) }

    /// Ticks or unticks a task ([`toggle_todo`]).
    pub fn toggle(&mut self, id: &str, now: i64) -> bool {
        let Some(t) = self.list.iter_mut().find(|t| t.id == id) else { return false };
        *t = toggle_todo(t, now);
        true
    }

    /// Removes a task, keeping it for [`Todos::undo_delete`].
    pub fn delete(&mut self, id: &str) -> bool {
        let Some(i) = self.list.iter().position(|t| t.id == id) else { return false };
        self.deleted = Some((i, self.list.remove(i)));
        true
    }

    /// Puts the last deleted task back where it was.
    pub fn undo_delete(&mut self) -> bool {
        let Some((i, t)) = self.deleted.take() else { return false };
        self.list.insert(i.min(self.list.len()), t);
        true
    }

    /// Snooze: remind again in `minutes` (1 to 1440; the button says 10, [`SNOOZE_MINUTES`]).
    pub fn snooze(&mut self, id: &str, minutes: i64, now: i64) -> bool {
        if !(1..=24 * 60).contains(&minutes) { return false }
        let Some(t) = self.list.iter_mut().find(|t| t.id == id) else { return false };
        t.due = Some(now + minutes * 60_000);
        true
    }

    /// The tasks whose time has come, each fired once: a task's time is cleared (back only if snoozed) or, for a daily
    /// task, moved to its next day. Save when this returns anything. The app shows the notice for each id.
    pub fn due(&mut self, now: i64) -> Vec<String> {
        let mut fired = vec![];
        for t in self.list.iter_mut().filter(|t| !t.done) {
            let Some(due) = t.due.filter(|&d| d <= now + 1000) else { continue };
            fired.push((due, t.id.clone()));
            t.due = if t.daily == Some(true) { toggle_todo(&Todo { done: false, ..t.clone() }, now).due } else { None };
        }
        fired.sort();
        fired.into_iter().map(|(_, id)| id).collect()
    }

    /// When to look again: the earliest open task's time (the app sleeps until then, at most a day).
    pub fn next_due_at(&self) -> Option<i64> { next_due(&self.list).and_then(|t| t.due) }

    /// A new day: daily tasks without a time that were ticked on an earlier day are open again (ones with a time
    /// already move on when ticked). True if anything changed (save).
    pub fn reopen_daily(&mut self, now: i64, local: Local) -> bool {
        let mut changed = false;
        for t in self.list.iter_mut().filter(|t| t.done && t.daily == Some(true) && t.done_at.is_some_and(|d| !local.same_day(d, now))) {
            t.done = false;
            t.done_at = None;
            changed = true;
        }
        changed
    }

    /// "done/total" for today.
    pub fn progress(&self, now: i64, local: Local) -> (u32, u32) { today_progress(&self.list, now, local) }

    /// The next task with a time (its text and time for "Next: …").
    pub fn next(&self) -> Option<&Todo> { next_due(&self.list) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    const L: Local = Local { tz_min: 0 };
    fn todo(id: &str) -> Todo { Todo { id: id.into(), text: id.into(), at: 0, done: false, done_at: None, due: None, daily: None } }

    #[test]
    fn a_full_list_drops_an_old_finished_task_never_an_open_one() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Todos::load(d.path());
        for i in 0..MAX { t.add(&format!("t{i}"), None, false, 1); }
        assert_eq!(t.add("one more", None, false, 1), None);
        assert_eq!((t.list.len(), t.list[MAX - 1].text.as_str()), (MAX, "t0"));
        let id = t.list[50].id.clone();
        assert!(t.finish(&id, 2) && !t.finish(&id, 3) && t.list[50].done, "Done twice never reopens it");
        assert!(t.add("one more", None, false, 1).is_some());
        assert!(t.list.len() == MAX && t.list.iter().all(|x| x.id != id));
    }

    #[test]
    fn ticking_and_daily_tasks() {
        let once = toggle_todo(&todo("a"), at(10, 0));
        assert_eq!((once.done, once.done_at), (true, Some(at(10, 0))));
        assert!(!toggle_todo(&once, at(11, 0)).done);
        // a daily task ticked moves on to its next time and stays open
        let daily = Todo { due: Some(at(9, 0)), daily: Some(true), ..todo("d") };
        let t = toggle_todo(&daily, at(10, 0));
        assert_eq!((t.done, t.done_at, t.due), (false, Some(at(10, 0)), Some(at(9, 0) + DAY_MS)));
        // days later: the next time still in the future
        assert_eq!(toggle_todo(&daily, at(9, 0) + 3 * DAY_MS + 1).due, Some(at(9, 0) + 4 * DAY_MS));
    }

    #[test]
    fn next_and_progress() {
        let list = vec![
            Todo { due: Some(at(15, 0)), ..todo("late") },
            Todo { due: Some(at(12, 0)), ..todo("soon") },
            Todo { due: Some(at(8, 0)), done: true, done_at: Some(at(8, 5)), ..todo("done") },
            todo("open"),
            Todo { due: Some(at(9, 0) + DAY_MS), ..todo("tomorrow") },
            Todo { done: true, done_at: Some(at(1, 0) - DAY_MS), ..todo("yesterday") },
        ];
        assert_eq!(next_due(&list).unwrap().id, "soon");
        assert_eq!(today_progress(&list, at(10, 0), L), (1, 4)); // late, soon, done, open
        let ahead = due_at(at(10, 30), L, 10, 0);
        assert_eq!(ahead, at(10, 0) + DAY_MS); // already passed: tomorrow
        assert_eq!(due_at(at(10, 30), L, 18, 5), at(18, 5));
    }

    #[test]
    fn the_list_add_snooze_due_once_undo() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Todos::load(d.path());
        assert_eq!(t.add("   ", None, false, 1), None);
        let long = t.add(&"x".repeat(400), None, false, 1).unwrap();
        assert_eq!(t.list[0].text.chars().count(), MAX_TEXT);
        let a = t.add("call", Some(at(9, 0)), false, 1).unwrap();
        let b = t.add("stretch", Some(at(9, 30)), true, 1).unwrap();
        assert_eq!(t.next_due_at(), Some(at(9, 0)));
        assert!(t.due(at(8, 59)).is_empty());
        assert_eq!(t.due(at(9, 31)), [a.clone(), b.clone()]);
        assert!(t.due(at(9, 32)).is_empty()); // once
        let find = |t: &Todos, id: &str| t.list.iter().find(|x| x.id == id).unwrap().clone();
        assert_eq!(find(&t, &a).due, None);
        assert_eq!(find(&t, &b).due, Some(at(9, 30) + DAY_MS)); // daily: tomorrow
        assert!(t.snooze(&a, SNOOZE_MINUTES, at(9, 40)) && !t.snooze(&a, 0, 1) && !t.snooze("x", 5, 1));
        assert_eq!(find(&t, &a).due, Some(at(9, 50)));
        assert_eq!(t.due(at(9, 50)), std::slice::from_ref(&a));
        // done tasks do not fire
        t.snooze(&a, 1, at(10, 0));
        t.toggle(&a, at(10, 0));
        assert!(t.due(at(11, 0)).is_empty());
        t.save().unwrap();
        let raw = std::fs::read_to_string(d.path().join("todos.json")).unwrap();
        assert!(raw.contains("\"doneAt\"") && !raw.contains("\"daily\": null"));
        assert_eq!(Todos::load(d.path()).list, t.list);
        assert!(t.delete(&long) && t.undo_delete() && t.list.iter().any(|x| x.id == long) && !t.undo_delete());
    }

    #[test]
    fn a_daily_task_without_a_time_comes_back_the_next_day() {
        let mut t = Todos::load(tempfile::tempdir().unwrap().path());
        let id = t.add("vitamins", None, true, at(8, 0)).unwrap();
        t.toggle(&id, at(8, 5));
        assert!(!t.reopen_daily(at(20, 0), L) && t.list[0].done);
        assert!(t.reopen_daily(at(7, 0) + DAY_MS, L) && !t.list[0].done && t.list[0].done_at.is_none());
    }
}
