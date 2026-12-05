// What the island's peeks watch (shared/extras noticesFor and the native watchers): Caps Lock, the keyboard
// language, the speakers' mute and device, the microphones, the network and the charger.
//
// Polling, not events: keep one Watch on the UI thread and call poll() every 250–500 ms. Each call reads Caps Lock,
// the keyboard language, the speakers (audio.rs caches them) and the charger, all cheap; the microphones and the
// network cost a COM round trip each, so they are read at most every 2 s. The first poll is the baseline and tells
// nothing. COM: initialised on the calling thread by audio::com (an STA UI thread keeps its apartment).
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::PCWSTR;

/// Something on the PC just changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Caps(bool),
    /// The keyboard language, in the user's language ("Arabic (Saudi Arabia)").
    Keyboard(String),
    /// The speakers were muted (true) or unmuted.
    Mute(bool),
    /// The microphones are on (true) or all muted.
    Mic(bool),
    /// Sound plays here now: the new default output's friendly name.
    Output(String),
    /// Online (true) or offline.
    Network(bool),
    /// The charger was plugged in (true) or out; the battery's percent when the PC has one.
    Charger { plugged: bool, percent: Option<u8> },
}

/// One reading; None where the PC does not tell (no speakers, no microphone, no battery…).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub caps: bool,
    pub keyboard: String,
    pub muted: Option<bool>,
    pub output: String,
    pub mic: Option<bool>,
    pub online: Option<bool>,
    pub plugged: Option<bool>,
    pub percent: Option<u8>,
}

/// The events between two readings. A value that was unknown before or is unknown now tells nothing.
pub fn diff(prev: &Reading, now: &Reading) -> Vec<Event> {
    let mut out = vec![];
    if now.caps != prev.caps { out.push(Event::Caps(now.caps)) }
    if !now.keyboard.is_empty() && !prev.keyboard.is_empty() && now.keyboard != prev.keyboard { out.push(Event::Keyboard(now.keyboard.clone())) }
    if let (Some(a), Some(b)) = (prev.muted, now.muted) && a != b { out.push(Event::Mute(b)) }
    if !now.output.is_empty() && !prev.output.is_empty() && now.output != prev.output { out.push(Event::Output(now.output.clone())) }
    if let (Some(a), Some(b)) = (prev.mic, now.mic) && a != b { out.push(Event::Mic(b)) }
    if let (Some(a), Some(b)) = (prev.online, now.online) && a != b { out.push(Event::Network(b)) }
    if let (Some(a), Some(b)) = (prev.plugged, now.plugged) && a != b { out.push(Event::Charger { plugged: b, percent: now.percent }) }
    out
}

const SLOW: Duration = Duration::from_secs(2);

/// Watches the PC for peeks: poll() returns what changed since the last call.
#[derive(Default)]
pub struct Watch { last: Option<Reading>, slow_at: Option<Instant> }

impl Watch {
    pub fn new() -> Watch { Watch::default() }

    /// What changed since the last call (nothing on the first). Cheap: call it every 250–500 ms.
    pub fn poll(&mut self) -> Vec<Event> {
        let slow = self.slow_at.is_none_or(|t| t.elapsed() >= SLOW);
        let speakers = crate::audio::speakers().ok();
        let (plugged, percent) = power();
        let mut now = Reading {
            caps: caps_lock(),
            keyboard: keyboard_language(),
            muted: speakers.as_ref().map(|s| s.muted),
            output: speakers.map(|s| s.device).unwrap_or_default(),
            plugged,
            percent,
            ..Reading::default()
        };
        match (&self.last, slow) {
            (Some(last), false) => { now.mic = last.mic; now.online = last.online }
            _ => {
                now.mic = crate::audio::mic_muted().ok().flatten().map(|m| !m);
                now.online = online();
                self.slow_at = Some(Instant::now());
            }
        }
        let out = self.last.as_ref().map(|l| diff(l, &now)).unwrap_or_default();
        self.last = Some(now);
        out
    }

    /// The latest reading (None before the first poll).
    pub fn reading(&self) -> Option<&Reading> { self.last.as_ref() }
}

/// Caps Lock is on. A thread sees the toggle only through input it reads itself, so this one briefly shares the
/// input state of the window in front (attached only for the one call), as the Electron helper.
pub fn caps_lock() -> bool {
    // SAFETY: plain reads; the attachment is undone before returning
    unsafe {
        let h = GetForegroundWindow();
        let (fg, me) = (if h.is_invalid() { 0 } else { GetWindowThreadProcessId(h, None) }, GetCurrentThreadId());
        let attached = fg != 0 && fg != me && AttachThreadInput(me, fg, true).as_bool();
        let on = GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0;
        if attached { let _ = AttachThreadInput(me, fg, false); }
        on
    }
}

thread_local!(static LANGUAGES: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new()));

/// The keyboard language of the window in front, named in the user's language ("English (United States)");
/// "" when unknown.
pub fn keyboard_language() -> String {
    // SAFETY: plain reads; the buffers are sized as passed
    let lcid = unsafe {
        let h = GetForegroundWindow();
        let thread = if h.is_invalid() { 0 } else { GetWindowThreadProcessId(h, None) };
        GetKeyboardLayout(thread).0 as usize as u32 & 0xFFFF
    };
    LANGUAGES.with_borrow_mut(|cache| cache.entry(lcid).or_insert_with(|| language_name(lcid)).clone())
}

fn language_name(lcid: u32) -> String {
    let mut name = [0u16; 85];
    // SAFETY: the buffers are sized as passed
    unsafe {
        let n = LCIDToLocaleName(lcid, Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES);
        if n <= 1 { return String::new() }
        let mut shown = [0u16; 128];
        let m = GetLocaleInfoEx(PCWSTR(name.as_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut shown));
        if m > 1 { String::from_utf16_lossy(&shown[..m as usize - 1]) } else { String::from_utf16_lossy(&name[..n as usize - 1]) }
    }
}

thread_local!(static NETWORK: RefCell<Option<INetworkListManager>> = const { RefCell::new(None) });

/// Connected to the internet, as Windows' network icon tells; None when Windows does not say.
pub fn online() -> Option<bool> {
    NETWORK.with_borrow_mut(|nlm| {
        if nlm.is_none() {
            crate::audio::com();
            *nlm = unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL) }.ok();
        }
        let on = unsafe { nlm.as_ref()?.IsConnectedToInternet() };
        if on.is_err() { *nlm = None }
        on.ok().map(|v| v.as_bool())
    })
}

/// (charger plugged in, battery percent): each None when Windows does not know (a desktop has no battery).
pub fn power() -> (Option<bool>, Option<u8>) {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid out pointer
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() { return (None, None) }
    let plugged = match s.ACLineStatus { 0 => Some(false), 1 => Some(true), _ => None };
    // 128: no battery; 255: unknown
    let percent = (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent);
    (plugged, percent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Reading {
        Reading { caps: false, keyboard: "English (United States)".into(), muted: Some(false), output: "Speakers".into(), mic: Some(true), online: Some(true), plugged: Some(false), percent: Some(60) }
    }

    #[test]
    fn nothing_changed_nothing_told() {
        assert!(diff(&base(), &base()).is_empty());
    }

    #[test]
    fn each_change_is_told() {
        let now = Reading { caps: true, keyboard: "Arabic (Saudi Arabia)".into(), muted: Some(true), output: "Headphones".into(), mic: Some(false), online: Some(false), plugged: Some(true), percent: Some(61) };
        assert_eq!(diff(&base(), &now), vec![
            Event::Caps(true),
            Event::Keyboard("Arabic (Saudi Arabia)".into()),
            Event::Mute(true),
            Event::Output("Headphones".into()),
            Event::Mic(false),
            Event::Network(false),
            Event::Charger { plugged: true, percent: Some(61) },
        ]);
    }

    #[test]
    fn unknown_values_tell_nothing() {
        let now = Reading { keyboard: String::new(), muted: None, output: String::new(), mic: None, online: None, plugged: None, percent: None, ..base() };
        assert!(diff(&base(), &now).is_empty());
        assert!(diff(&now, &base()).is_empty(), "a microphone plugged in is not 'mic on'");
    }

    #[test]
    fn battery_level_alone_is_not_a_charger_event() {
        assert!(diff(&base(), &Reading { percent: Some(59), ..base() }).is_empty());
    }

    #[test]
    #[ignore = "prints this PC's peek readings"]
    fn live() {
        let mut w = Watch::new();
        assert!(w.poll().is_empty(), "the first poll is the baseline");
        let t = Instant::now();
        let events = w.poll();
        println!("peeks: {:?} (poll took {:?}), events {events:?}", w.reading().unwrap(), t.elapsed());
    }
}
