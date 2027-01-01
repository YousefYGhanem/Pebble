// Voice typing sends by itself (Electron: app/renderer/island/voice.ts). Windows does not tell when you stop talking,
// so it is the words that stop coming. One message per press of the mic: Pip read aloud must not become your next one.
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(2000);

#[derive(Default)]
pub struct Voice { heard: bool, last: Option<(String, Instant)> }

impl Voice {
    /// Voice typing opened; what is in the box already was not said.
    pub fn start(&mut self, text: String, now: Instant) { *self = Voice { heard: false, last: Some((text, now)) } }
    pub fn stop(&mut self) { *self = Voice::default() }
    pub fn on(&self) -> bool { self.last.is_some() }

    /// You are done talking: words came, and none for a while. composing: Windows may still change them.
    pub fn quiet(&mut self, text: &str, composing: bool, now: Instant) -> bool {
        let Some((last, since)) = &mut self.last else { return false };
        if composing || text != last {
            *since = now;
            if text != last { self.heard = true; *last = text.to_string(); }
            return false;
        }
        self.heard && now.duration_since(*since) >= QUIET
    }
}

/// A key you pressed that types or edits: you send it yourself. Not text put in by Windows (229, 231, or no scan code),
/// and not a shortcut (Win+H itself).
pub fn by_hand(vk: u16, scan: u8, shortcut: bool) -> bool {
    if vk == 229 || vk == 231 || scan == 0 || shortcut { return false }
    matches!(vk, 0x08 | 0x0D | 0x20..=0x28 | 0x2E | 0x30..=0x5A | 0x60..=0x6F | 0xBA..=0xE2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_once_the_words_stop() {
        let (t0, ms) = (Instant::now(), Duration::from_millis);
        let mut v = Voice::default();
        assert!(!v.quiet("typed", false, t0 + ms(9000)), "no voice typing");
        v.start("draft ".into(), t0);
        assert!(!v.quiet("draft ", false, t0 + ms(9000)), "nothing said yet");
        assert!(!v.quiet("draft one", false, t0 + ms(10_000)));
        assert!(!v.quiet("draft one two", false, t0 + ms(11_900)), "still talking");
        assert!(!v.quiet("draft one two", true, t0 + ms(14_000)), "Windows may still change it");
        assert!(!v.quiet("draft one two", false, t0 + ms(15_900)));
        assert!(v.quiet("draft one two", false, t0 + ms(16_000)));
        assert!(v.quiet("draft one two", false, t0 + ms(17_000)), "Pip was busy: still to send");
        v.stop();
        assert!(!v.quiet("what Pip says", false, t0 + ms(30_000)));
    }

    #[test]
    fn your_own_keys_take_over() {
        assert!(by_hand(0x08, 14, false) && by_hand(b'A' as u16, 30, false) && by_hand(0x25, 75, false));
        assert!(!by_hand(231, 0, false) && !by_hand(229, 30, false) && !by_hand(b'A' as u16, 0, false));
        assert!(!by_hand(b'H' as u16, 35, true) && !by_hand(0x5B, 91, false) && !by_hand(0x10, 42, false));
    }
}
