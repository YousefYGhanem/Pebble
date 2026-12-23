// The connectors (pebble-connectors) on the island: their widgets on Home, the Widgets page, the chips and the live
// activity; their notifications as toasts; paused while Pebble rests; your prayer city for a blank weather city.
use crate::agents::{post, Msg};
use crate::App;
use pebble_connectors::{Context, Host, Kind, Status, Tone};
use pebble_island::day::Day;
use pebble_island::widgets as wd;
use std::path::Path;
use std::sync::Arc;

pub fn start(dir: &Path) -> Arc<Host> { Arc::new(Host::new(dir.to_path_buf(), Arc::new(|| post(Msg::Connectors)))) }

fn tone(t: Tone) -> wd::Tone { match t { Tone::Ok => wd::Tone::Ok, Tone::Warn => wd::Tone::Warn, Tone::Error => wd::Tone::Error, Tone::Info | Tone::Plain => wd::Tone::Info } }

fn widget(w: &pebble_connectors::Widget) -> wd::Widget {
    wd::Widget {
        connector: w.connector.clone(), id: w.id.clone(),
        kind: match w.kind { Kind::Card => wd::Kind::Card, Kind::Chip => wd::Kind::Chip, Kind::Activity => wd::Kind::Activity },
        title: (!w.title.is_empty()).then(|| w.title.clone()),
        text: w.text.clone(),
        icon: (!w.icon.is_empty()).then(|| w.icon.clone()),
        tone: tone(w.tone),
        rows: w.rows.iter().map(|r| wd::Row {
            id: r.id.clone(), text: r.text.clone(), sub: r.sub.clone(), tone: tone(r.tone), link: r.link.is_some(), busy: r.busy.clone(), note: r.note.clone(),
            buttons: r.buttons.iter().map(|b| wd::Button { id: b.id.clone(), label: b.label.clone(), sure: b.sure }).collect(),
        }).collect(),
        lines: w.items.iter().map(|i| i.text.clone()).collect(),
        progress: w.progress,
        since: w.started_ms,
        link: w.link.clone(),
        events: w.events.clone(),
    }
}

impl App {
    pub(crate) fn connectors_day(&self, day: &mut Day) {
        day.widgets = self.connectors.widgets().iter().map(widget).collect();
        day.trouble = self.connectors.views().into_iter().filter(|v| v.enabled && v.status == Status::NeedsAttention)
            .map(|v| wd::Trouble { name: v.name, problem: v.error.unwrap_or_default() }).collect();
    }

    pub(crate) fn connectors_pause(&self, paused: bool) { self.connectors.set_paused(paused); }

    /// Your prayer city (and place) stands in for a blank weather city.
    pub(crate) fn connectors_context(&self) {
        let p = &self.store.settings.prayer;
        self.connectors.set_context(Context {
            city: (!p.city.trim().is_empty()).then(|| p.city.clone()),
            lat_lon: p.lat.zip(p.lng),
            locale: Some(self.store.settings.general.language.clone()),
        });
    }

    /// A connector ran, its settings changed or a webhook came: new widgets, and its notifications as toasts.
    pub(crate) fn connectors_msg(&mut self) {
        let notify = self.store.settings.features.notify.connectors;
        for n in self.connectors.take_notices() {
            if notify { self.toast(&n.title, &n.text, None, Some("connectors")); }
        }
        self.push_day();
        self.settings_push();
        self.changed();
    }

    /// A widget's link (or one of its rows') opens in the browser (http and https only).
    pub(crate) fn widget_open(&self, connector: &str, id: &str, row: Option<&str>) {
        let link = self.connectors.widgets().into_iter().find(|w| w.connector == connector && w.id == id)
            .and_then(|w| match row { Some(row) => w.rows.into_iter().find(|r| r.id == row).and_then(|r| r.link), None => w.link });
        let Some(link) = link.filter(|l| l.starts_with("https://") || l.starts_with("http://")) else { return };
        let wide: Vec<u16> = link.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::w!("open"), windows::core::PCWSTR(wide.as_ptr()), None, None,
                windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
        }
    }
}
