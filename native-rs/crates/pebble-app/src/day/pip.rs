// What Pip can do when you ask him (pebble-ai's actions.rs), done to your day here on the UI thread. What Windows has to
// do (the player, the volume) runs on the day's worker, and only its result is told as done.
use super::{Job, Today, local};
use crate::App;
use pebble_ai::actions::{Act, Done, Label, Round, Song, Undo, local_time};
use pebble_core::time::now_ms;
use pebble_core::warn;
use pebble_extras::{focus, notes, timers, todos};
use pebble_win::{audio, media};
use serde_json::{Value, json};
use std::sync::mpsc::Sender;

/// The blocking part of an action: an error is in words for the AI.
type Then = Box<dyn FnOnce() -> Result<(), String> + Send>;

fn done(said: String, label: Label, undo: Option<Undo>) -> Result<(Done, Option<Then>), String> { Ok((Done { said, label: Some(label), undo }, None)) }

impl Today {
    /// Tasks, timers, the focus round, the song and the volume, for the AI.
    fn status(&self, now: i64) -> Value {
        json!({
            "tasks": self.todos.list.iter().map(|t| json!({ "id": t.id, "text": t.text, "done": t.done, "due": t.due.map(local_time), "daily": t.daily })).collect::<Vec<_>>(),
            "timers": self.timers.running().iter().map(|t| json!({ "id": t.id, "name": t.name, "secondsLeft": ((t.ends_at - now) / 1000).max(0) })).collect::<Vec<_>>(),
            "focus": self.focus.timer.map(|t| json!({ "secondsLeft": self.focus.left(now), "paused": t.left.is_some(), "break": t.is_break })),
            "song": self.song().map(|n| json!({ "title": n.title, "artist": n.artist, "playing": n.status == media::Status::Playing })),
            "volume": self.sound.volume.map(|(v, muted)| json!({ "level": (v * 100.0).round(), "muted": muted })),
        })
    }

    fn song(&self) -> Option<&media::NowPlaying> { self.np.as_ref().filter(|n| !n.title.is_empty()) }

    /// Does it (go), or only says whether it can be done now. What is left to do on the worker comes back with it.
    fn act(&mut self, a: &Act, go: bool, now: i64) -> Result<(Done, Option<Then>), String> {
        match a {
            Act::Status => Ok((Done { said: self.status(now).to_string(), ..Default::default() }, None)),
            Act::StartTimer { seconds, name } => {
                let id = self.timers.start(*seconds, name, now).ok_or(format!("{} timers are running already, the most Pebble keeps", timers::MAX))?;
                let named = if name.is_empty() { String::new() } else { format!("\"{name}\" ") };
                done(format!("Started timer {named}for {seconds} seconds (id {id})"),
                    Label { seconds: *seconds, ..Label::named(if name.is_empty() { "timer" } else { "timerNamed" }, name) }, Some(Undo::Timer(id)))
            }
            Act::AddTask { text, due, daily } => {
                if self.todos.list.len() >= todos::MAX { return Err(format!("the list is full ({} tasks): the user has to remove some first", todos::MAX)) }
                let id = self.todos.add(text, *due, *daily, now).ok_or("the task was not added")?;
                self.keep_todos();
                let when = due.map(|t| format!(", {} {}", if *daily { "every day from" } else { "reminder at" }, local_time(t))).unwrap_or_default();
                done(format!("Added task \"{text}\"{when} (id {id})"),
                    Label { at: *due, ..Label::named(if *daily { "taskDaily" } else if due.is_some() { "taskAt" } else { "task" }, text) }, Some(Undo::Task(id)))
            }
            Act::AddNote(text) => {
                let id = self.notes.create(now).ok_or(format!("the notes are full ({}): the user has to remove some first", notes::MAX))?;
                self.notes.edit(&id, text, now);
                self.keep_notes();
                let title: String = notes::title(text).chars().take(60).collect();
                done("Wrote the note".into(), Label::named("note", &title), Some(Undo::Note { id, text: text.clone() }))
            }
            Act::Music(what) => {
                let playing = self.song().ok_or("nothing plays on this PC")?.status == media::Status::Playing;
                if *what == if playing { Song::Play } else { Song::Pause } { return Ok((Done { said: format!("It is {} already", if playing { "playing" } else { "paused" }), ..Default::default() }, None)) }
                let (key, cmd) = match what {
                    Song::Pause => ("pause", media::Command::Pause), Song::Play => ("play", media::Command::PlayPause),
                    Song::Next => ("next", media::Command::Next), Song::Previous => ("previous", media::Command::Previous),
                };
                let then: Then = Box::new(move || if media::control(cmd)? { Ok(()) } else { Err("the player did not take it".into()) });
                Ok((Done { said: format!("Done: {key}"), label: Some(Label::of(key)), undo: None }, Some(then)))
            }
            Act::Volume { level, muted } => {
                let (v, m) = self.sound.volume.ok_or("the volume cannot be read on this PC now")?;
                let label = match (level, muted) { (Some(l), _) => Label { n: l.round() as i64, ..Label::of("volume") }, (None, Some(true)) => Label::of("mute"), _ => Label::of("unmute") };
                let said = format!("Volume {}, {}", level.unwrap_or(v * 100.0).round(), if muted.unwrap_or(m) { "muted" } else { "not muted" });
                Ok((Done { said, label: Some(label), undo: Some(Undo::Volume(v, m)) }, Some(set_volume(level.map(|l| l / 100.0), *muted))))
            }
            Act::Focus { what, minutes } => {
                let on = self.focus.timer;
                match (what, on.map(|t| t.left.is_some())) {
                    (Round::Start, Some(_)) => return Err("a round is on already: stop it first".into()),
                    (Round::Pause | Round::Resume | Round::Stop, None) => return Err("no focus round is on".into()),
                    (Round::Pause, Some(true)) => return Err("it is paused already".into()),
                    (Round::Resume, Some(false)) => return Err("it is running already".into()),
                    _ => {}
                }
                let seconds = (minutes * 60).min(i64::from(focus::MAX_SECONDS));
                let (said, label) = match what {
                    Round::Start => (format!("Focus: start, {} minutes", seconds / 60), Label { seconds, ..Label::of("focusStart") }),
                    Round::Pause => ("Focus: pause".into(), Label::of("focusPause")),
                    Round::Resume => ("Focus: resume".into(), Label::of("focusResume")),
                    Round::Stop => ("Focus: stop".into(), Label::of("focusStop")),
                };
                if go { match what {
                    Round::Start => { self.focus.start(seconds as u32, false, now); }
                    Round::Pause => self.focus.pause(now),
                    Round::Resume => self.focus.resume(now),
                    Round::Stop => self.focus.stop(),
                } }
                done(said, label, None)
            }
            Act::FinishTask(id) => {
                let text = self.todos.list.iter().find(|t| t.id == *id && !t.done).map(|t| t.text.clone()).ok_or("there is no open task with that id: get_status lists them")?;
                if go { self.todos.toggle(id, now); self.keep_todos(); }
                done(format!("Ticked \"{text}\""), Label::named("finish", &text), None)
            }
            Act::StopTimer(id) => {
                let name = self.timers.running().iter().find(|t| t.id == *id).map(|t| t.name.clone()).ok_or("there is no timer with that id: get_status lists them")?;
                if go { self.timers.stop(id); }
                done(format!("Stopped timer \"{name}\""), Label::named("timerStop", &name), None)
            }
        }
    }

    /// Takes one back; false: it is gone already, or you wrote more in the note.
    /// Not through delete(): the page's own Undo bar keeps what you removed yourself.
    fn take_back(&mut self, u: &Undo) -> bool {
        match u {
            Undo::Timer(id) => self.timers.stop(id),
            Undo::Task(id) => {
                let n = self.todos.list.len();
                self.todos.list.retain(|t| t.id != *id);
                let gone = self.todos.list.len() != n;
                if gone { self.keep_todos(); }
                gone
            }
            Undo::Note { id, text } => {
                let n = self.notes.list.len();
                self.notes.list.retain(|x| x.id != *id || x.text != *text);
                let gone = self.notes.list.len() != n;
                if gone { self.keep_notes(); }
                gone
            }
            Undo::Volume(v, m) => { let f = set_volume(Some(*v), Some(*m)); self.job(move || if let Err(e) = f() { warn!("chat", "volume not put back: {e}"); }); true }
        }
    }

    fn keep_todos(&self) { if let Err(e) = self.todos.save() { warn!("to-do", "not saved: {e}"); } }
    fn keep_notes(&self) { if let Err(e) = self.notes.save() { warn!("notes", "not saved: {e}"); } }
}

fn set_volume(level: Option<f32>, muted: Option<bool>) -> Then {
    Box::new(move || {
        if let Some(l) = level { audio::set_volume(l)?; }
        if let Some(m) = muted { audio::set_muted(m)?; }
        Ok(())
    })
}

impl App {
    /// The AI's thread waits for `reply`.
    pub(crate) fn pip_act(&mut self, a: &Act, go: bool, reply: Sender<Result<Done, String>>) {
        let r = self.today.act(a, go, now_ms());
        if go && r.is_ok() {
            if matches!(a, Act::Focus { .. }) { self.focus_sound(); }
            if *a != Act::Status { self.push_day(); }
        }
        let _ = match r {
            Ok((mut d, None)) => { if *a == Act::Status { d.said = self.pip_status(); } reply.send(Ok(d)) }
            Ok((d, Some(then))) => { let job: Job = Box::new(move || { let _ = reply.send(then().map(|()| d)); }); let _ = self.today.jobs.send(job); return }
            Err(e) => reply.send(Err(e)),
        };
    }

    /// The day's part, with the calendar's next events and the agents.
    fn pip_status(&self) -> String {
        let mut s = self.today.status(now_ms());
        s["calendar"] = self.connectors.widgets().iter().filter(|w| w.connector == "calendar").map(|w| json!({ "title": w.title, "text": w.text, "lines": w.items.iter().map(|i| &i.text).collect::<Vec<_>>() })).collect();
        s["agents"] = self.agents.hub.iter().flat_map(|h| h.sessions()).map(|x| json!({ "agent": x.agent, "project": x.project, "state": x.status })).collect();
        s.to_string()
    }

    pub(crate) fn pip_undo(&mut self, id: u64) {
        let (ai, today) = (self.talk.ai.clone(), &mut self.today);
        ai.undo(id, |u| today.take_back(u));
        self.push_day();
    }
}

/// "18:00", with the day when it is another one.
pub(crate) fn when(at: i64, now: i64) -> String {
    if local().same_day(at, now) { pebble_core::time::clock_time(at) } else { pebble_core::time::day_time(at) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{self, Receiver};

    fn day() -> (Today, Receiver<Job>, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut t = Today::with(d.path(), tx);
        t.sound.volume = Some((0.4, false));
        t.np = Some(media::NowPlaying {
            app: String::new(), title: "Song".into(), artist: String::new(), album: String::new(), status: media::Status::Playing,
            can_previous: true, can_play_pause: true, can_next: true, can_seek: false, position_ms: 0, duration_ms: 0, updated_at_ms: 0,
        });
        (t, rx, d)
    }

    fn undo(t: &mut Today, a: Act) -> Undo { t.act(&a, true, 1_000).unwrap().0.undo.unwrap() }

    #[test]
    fn each_addition_can_be_undone_and_an_undo_never_takes_your_later_changes_with_it() {
        let (mut t, jobs, _d) = day();
        let timer = undo(&mut t, Act::StartTimer { seconds: 600, name: "pasta".into() });
        let task = undo(&mut t, Act::AddTask { text: "Call Sam".into(), due: Some(9_000), daily: false });
        let note = undo(&mut t, Act::AddNote("hello".into()));
        assert_eq!((t.todos.list[0].text.as_str(), t.todos.list[0].due), ("Call Sam", Some(9_000)));
        // what you removed yourself stays with the page's own Undo
        let mine = t.todos.add("mine", None, false, 1).unwrap();
        t.todos.delete(&mine);
        assert!(t.take_back(&timer) && !t.take_back(&timer) && t.take_back(&task));
        assert!(t.todos.undo_delete() && t.todos.list[0].text == "mine");
        let id = t.notes.list[0].id.clone();
        t.notes.edit(&id, "hello, and more of mine", 2);
        assert!(!t.take_back(&note));
        assert_eq!((t.timers.running().len(), t.todos.list.len(), t.notes.list.len()), (0, 1, 1));
        assert_eq!(undo(&mut t, Act::Volume { level: Some(10.0), muted: None }), Undo::Volume(0.4, false));
        assert_eq!(jobs.try_iter().count(), 0);
    }

    #[test]
    fn what_cannot_be_done_is_said_never_claimed() {
        let (mut t, _jobs, _d) = day();
        let err = |t: &mut Today, a: Act| t.act(&a, true, 1_000).err().unwrap();
        for _ in 0..timers::MAX { t.timers.start(60, "", 1_000); }
        assert!(err(&mut t, Act::StartTimer { seconds: 60, name: String::new() }).contains("10 timers"));
        for i in 0..todos::MAX { t.todos.add(&format!("t{i}"), None, false, 1); }
        for _ in 0..notes::MAX { t.notes.create(1); }
        assert!(err(&mut t, Act::AddTask { text: "one more".into(), due: None, daily: false }).contains("full"));
        assert!(err(&mut t, Act::AddNote("one more".into())).contains("full"));
        assert!(t.todos.list.iter().any(|x| x.text == "t0"), "nothing fell off the end");
        assert!(err(&mut t, Act::StopTimer("nope".into())).contains("no timer"));
        assert!(err(&mut t, Act::FinishTask("nope".into())).contains("no open task"));
        assert!(err(&mut t, Act::Focus { what: Round::Pause, minutes: 25 }).contains("no focus round"));
        t.np = None;
        assert!(err(&mut t, Act::Music(Song::Pause)).contains("nothing plays"));
    }

    #[test]
    fn play_and_pause_say_so_when_it_is_that_way_already() {
        let (mut t, _jobs, _d) = day();
        let (d, then) = t.act(&Act::Music(Song::Play), true, 1).unwrap();
        assert!(d.label.is_none() && then.is_none() && d.said.contains("already"));
        t.np.as_mut().unwrap().status = media::Status::Paused;
        assert!(t.act(&Act::Music(Song::Play), true, 1).unwrap().1.is_some());
    }

    #[test]
    fn looking_whether_it_can_be_done_changes_nothing() {
        let (mut t, _jobs, _d) = day();
        let id = t.timers.start(60, "tea", 1_000).unwrap();
        let task = t.todos.add("a", None, false, 1).unwrap();
        t.focus.start(1500, false, 1_000);
        for (a, key) in [(Act::StopTimer(id), "timerStop"), (Act::FinishTask(task), "finish"), (Act::Focus { what: Round::Stop, minutes: 25 }, "focusStop")] {
            assert_eq!(t.act(&a, false, 1_000).unwrap().0.label.unwrap().key, key);
            assert!(t.timers.running().len() == 1 || key != "timerStop");
        }
        assert!(t.timers.running().len() == 1 && !t.todos.list[0].done && t.focus.timer.is_some());
    }
}
