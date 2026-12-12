// The phone drop (pebble-drop) inside the app: the Files page's Phone button starts it, it runs only while the Files
// page is open (at most an hour), files from the phone land in Downloads and on the shelf.
use crate::agents::{Msg, post};
use crate::App;
use pebble_core::{t, warn};
use pebble_island::day::{Do, PageId, PhoneDrop};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// What the server threads see of the shelf (kept current by push_day).
static SHELF: Mutex<Vec<pebble_drop::ShelfFile>> = Mutex::new(vec![]);

#[derive(Default)]
pub struct Phone {
    pub drop: Option<pebble_drop::PhoneDrop>,
    pub blocked: Option<&'static str>,
    pub help: bool,
}

pub enum Ev { Received(PathBuf), Changed, Blocked(Option<&'static str>) }

fn downloads() -> PathBuf { pebble_shell::open::downloads() }

fn exe() -> String { std::env::current_exe().unwrap_or_default().display().to_string() }

/// On a worker thread: does Windows let the phone in? (the firewall check takes a second or two)
fn check_reach() {
    let _ = std::thread::Builder::new().name("drop-reach".into()).spawn(|| { reach(); });
}

fn reach() -> Option<&'static str> {
    let public = pebble_drop::reach::network_is_public() == Some(true);
    let blocked = if public { Some("public") } else if !pebble_drop::reach::firewall_allows(&exe()) { Some("firewall") } else { None };
    pebble_core::info!("drop", "network {}, firewall {}", if public { "Public" } else { "Private" }, if blocked == Some("firewall") { "has no rule" } else { "allows" });
    post(Msg::Phone(Ev::Blocked(blocked)));
    blocked
}

/// After Allow or Make private: Windows asks you first (UAC) and the change lands a little later, so look every
/// 3 s for a minute until nothing blocks the phone (as Electron does).
fn recheck_reach() {
    let _ = std::thread::Builder::new().name("drop-reach".into()).spawn(|| {
        for _ in 0..20 {
            if reach().is_none() { return }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

pub fn set_shelf(files: &[PathBuf]) {
    *SHELF.lock().unwrap() = files.iter().map(|p| pebble_drop::ShelfFile {
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: p.clone(), size: std::fs::metadata(p).map_or(0, |m| m.len()),
    }).collect();
}

impl App {
    /// What the Files page shows of it.
    pub(crate) fn phone_view(&self) -> Option<PhoneDrop> {
        let st = self.phone.drop.as_ref()?.state()?;
        Some(PhoneDrop { qr: st.qr, connected: st.connected, received: st.received, expires_at_ms: st.expires_at_ms as i64, blocked: self.phone.blocked, help: self.phone.help })
    }

    pub(crate) fn phone_do(&mut self, d: Do) {
        match d {
            Do::DropStart => {
                let mut o = pebble_drop::Options::new(downloads(), Arc::new(|| SHELF.lock().unwrap().clone()), Arc::new(|p| post(Msg::Phone(Ev::Received(p)))));
                o.on_change = Arc::new(|| post(Msg::Phone(Ev::Changed)));
                match pebble_drop::PhoneDrop::start(o) {
                    Ok(d) => { self.phone = Phone { drop: Some(d), ..Phone::default() }; check_reach(); }
                    Err(e) => {
                        warn!("drop", "could not start: {e:?}");
                        let body = match e {
                            pebble_drop::DropError::PortBusy => t("m.dropPortBusy", &[]).replace("47902", &pebble_drop::PORT.to_string()),
                            _ => t("m.dropFailed", &[]),
                        };
                        // a click opens Settings -> Advanced, where Diagnostics shows what holds the port
                        self.toast(&t("m.drop", &[]), &body, Some(crate::agents::OPEN_DIAGNOSTICS), Some("extras"));
                    }
                }
            }
            Do::DropStop => self.phone_stop(),
            Do::DropHelp => self.phone.help = !self.phone.help,
            Do::DropNetwork => { if let Err(e) = pebble_drop::reach::make_private() { warn!("drop", "{e}"); } recheck_reach(); }
            Do::DropAllow => {
                let _ = std::thread::Builder::new().name("drop-allow".into()).spawn(|| {
                    if let Err(e) = pebble_drop::reach::allow_in_firewall(&exe()) { warn!("drop", "firewall: {e}"); }
                    recheck_reach();
                });
            }
            _ => return,
        }
        self.push_day();
    }

    pub(crate) fn phone_stop(&mut self) {
        if let Some(d) = self.phone.drop.take() { d.stop(); }
        self.phone = Phone::default();
    }

    pub(crate) fn phone_msg(&mut self, e: Ev) {
        match e {
            Ev::Received(p) => {
                self.shelve(p.clone());
                self.toast(&t("m.fromPhone", &[]), &p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), None, Some("extras"));
            }
            Ev::Changed => if self.phone.drop.as_ref().is_some_and(|d| !d.running()) { self.phone = Phone::default(); },
            Ev::Blocked(b) => self.phone.blocked = b,
        }
        self.push_day();
    }

    /// It stops when you open another page; the island closing on its own (the pointer left while you pick up
    /// the phone) keeps it running, as in Pebble: Stop, the hour or quitting end it otherwise.
    pub(crate) fn phone_watch(&mut self) {
        if self.phone.drop.is_some() && self.island.open && self.island.page_id != PageId::Files { self.phone_stop(); self.push_day(); }
    }
}
