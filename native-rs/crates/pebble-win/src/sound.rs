// Pebble's own sounds, made here as PCM (no sound files, nothing to license; app/renderer/island/sound.ts and noise.ts):
// a soft chime and the focus sounds. One audio thread plays them through waveOut, so callers never wait.
use std::f32::consts::TAU;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveOutClose, waveOutOpen, waveOutPrepareHeader,
    waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};
use windows::core::PSTR;

const RATE: u32 = 44_100;
// a whole number of wave swells (one every 10 s), so the loop has no seam
const LOOP_SECS: usize = 10;

/// A focus sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noise {
    /// Pink noise.
    Rain,
    /// Brown noise.
    Deep,
    /// Brown noise that swells and ebbs every 10 s.
    Waves,
}

enum Cmd { Chime(f32), Chirp(&'static str, f32), Noise(Option<(Noise, f32)>) }

fn send(cmd: Cmd) {
    static TX: OnceLock<Sender<Cmd>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new().name("sound".into()).spawn(move || run(rx));
        tx
    });
    let _ = tx.send(cmd);
}

/// Plays the soft chime (focus end, timers, prayer). volume 0–1: 1 is as loud as the Electron app's chime.
pub fn play_chime(volume: f32) { send(Cmd::Chime(volume)) }

/// Pip's voice, no words: "hello", "bye", "done", "question", "love", "poke", "grumpy", "dizzy", "achievement".
pub fn play_chirp(kind: &'static str, volume: f32) { send(Cmd::Chirp(kind, volume)) }

/// Plays a focus sound in a loop until stop_noise (fades in; the same kind and volume again does nothing).
/// volume 0–1: 1 is as loud as the Electron app's.
pub fn start_noise(kind: Noise, volume: f32) { send(Cmd::Noise(Some((kind, volume)))) }

/// Stops the focus sound.
pub fn stop_noise() { send(Cmd::Noise(None)) }

/// An open waveOut device with its queued buffers (boxed: the driver keeps their addresses).
struct Out { wave: HWAVEOUT, bufs: Vec<(Box<WAVEHDR>, Vec<i16>)> }

impl Out {
    fn open(bufs: Vec<Vec<f32>>) -> Option<Out> {
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0,
        };
        let mut wave = HWAVEOUT::default();
        // SAFETY: fmt and wave outlive the call
        if unsafe { waveOutOpen(Some(&mut wave), WAVE_MAPPER, &fmt, None, None, CALLBACK_NULL) } != 0 { return None }
        let mut out = Out { wave, bufs: Vec::new() };
        for b in bufs {
            let mut pcm: Vec<i16> = b.iter().map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
            let mut h = Box::new(WAVEHDR { lpData: PSTR(pcm.as_mut_ptr().cast()), dwBufferLength: (pcm.len() * 2) as u32, ..Default::default() });
            // SAFETY: the header and its samples live in out until after waveOutReset in drop
            unsafe {
                if waveOutPrepareHeader(wave, &mut *h, size_of::<WAVEHDR>() as u32) != 0 { return None }
                waveOutWrite(wave, &mut *h, size_of::<WAVEHDR>() as u32);
            }
            out.bufs.push((h, pcm));
        }
        Some(out)
    }

    fn done(&self, i: usize) -> bool {
        // SAFETY: the header is alive; the driver sets the flag from its own thread (WAVEHDR is packed: read unaligned)
        unsafe { std::ptr::addr_of!(self.bufs[i].0.dwFlags).read_unaligned() & WHDR_DONE != 0 }
    }

    /// Queues buffer i again (it finished).
    fn again(&mut self, i: usize) {
        // SAFETY: the buffer is prepared and no longer queued
        unsafe { waveOutWrite(self.wave, &mut *self.bufs[i].0, size_of::<WAVEHDR>() as u32) };
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        // SAFETY: reset returns every buffer before they are unprepared and freed
        unsafe {
            waveOutReset(self.wave);
            for (h, _) in &mut self.bufs { waveOutUnprepareHeader(self.wave, &mut **h, size_of::<WAVEHDR>() as u32); }
            waveOutClose(self.wave);
        }
    }
}

fn run(rx: Receiver<Cmd>) {
    let mut chimes: Vec<Out> = Vec::new();
    let mut noise: Option<(Noise, f32, Out)> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Cmd::Chime(v)) => chimes.extend(Out::open(vec![chime(v)])),
            Ok(Cmd::Chirp(k, v)) => {
                // pokes never sound exactly the same
                let jitter = if k == "poke" { 0.85 + (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos()) % 1000) as f32 * 0.0003 } else { 1.0 };
                chimes.extend(Out::open(vec![notes(chirp_notes(k), v, jitter)]));
            }
            Ok(Cmd::Noise(want)) => {
                if want.is_some_and(|(k, v)| noise.as_ref().is_some_and(|n| n.0 == k && n.1 == v)) { continue }
                noise = None;
                if let Some((k, v)) = want {
                    let looped = noise_loop(k, v);
                    // the first pass fades in, then two copies of the loop take turns, so one is always queued
                    let mut first = looped.clone();
                    let fade = (RATE as f32 * 1.5) as usize;
                    for (i, x) in first.iter_mut().take(fade).enumerate() { *x *= i as f32 / fade as f32 }
                    noise = Out::open(vec![first, looped.clone(), looped]).map(|o| (k, v, o));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        chimes.retain(|c| !c.done(0));
        if let Some((_, _, o)) = &mut noise { for i in 1..3 { if o.done(i) { o.again(i) } } }
    }
}

/// The chime: Pip's "done" chirp, three rising notes; each a sine gliding in pitch with a quiet octave on top, a quick
/// attack and a soft fade.
fn chime(volume: f32) -> Vec<f32> { notes(chirp_notes("done"), volume, 1.0) }

/// (from Hz, to Hz, start s, length s) per note: the island's chirps (sound.ts).
fn chirp_notes(kind: &str) -> &'static [(f32, f32, f32, f32)] {
    match kind {
        "hello" => &[(520.0, 780.0, 0.0, 0.12), (780.0, 1040.0, 0.13, 0.14)],
        "bye" => &[(880.0, 660.0, 0.0, 0.12), (660.0, 440.0, 0.13, 0.18)],
        "question" => &[(700.0, 900.0, 0.0, 0.1), (900.0, 1150.0, 0.14, 0.14)],
        "love" => &[(600.0, 900.0, 0.0, 0.16), (900.0, 1200.0, 0.15, 0.2)],
        "poke" => &[(900.0, 1300.0, 0.0, 0.06)],
        "grumpy" => &[(420.0, 320.0, 0.0, 0.16)],
        "dizzy" => &[(1000.0, 500.0, 0.0, 0.12), (900.0, 450.0, 0.12, 0.12), (800.0, 400.0, 0.24, 0.16)],
        "achievement" => &[(523.0, 523.0, 0.0, 0.1), (659.0, 659.0, 0.1, 0.1), (784.0, 784.0, 0.2, 0.1), (1047.0, 1100.0, 0.3, 0.26)],
        _ => &[(660.0, 660.0, 0.0, 0.1), (880.0, 880.0, 0.11, 0.1), (1180.0, 1320.0, 0.22, 0.16)],
    }
}

fn notes(notes: &[(f32, f32, f32, f32)], volume: f32, jitter: f32) -> Vec<f32> {
    let rate = RATE as f32;
    let end = notes.iter().map(|n| n.2 + n.3).fold(0.0, f32::max) + 0.04;
    let mut out = vec![0.0; (end * rate) as usize];
    for &(from, to, start, len) in notes {
        let (from, to) = (from * jitter, to * jitter);
        for (mult, gain) in [(1.0, 0.07 * volume), (2.0, 0.07 * 0.25 * volume)] {
            let mut phase = 0.0f32;
            for i in 0..((len + 0.02) * rate) as usize {
                let t = i as f32 / rate;
                let k = (t / len).min(1.0);
                phase += TAU * from * mult * (to / from).powf(k) / rate;
                let env = if t < 0.015 { gain * t / 0.015 } else { gain * (0.0001 / gain.max(1e-6)).powf(((t - 0.015) / (len - 0.015)).min(1.0)) };
                if let Some(s) = out.get_mut((start * rate) as usize + i) { *s += phase.sin() * env }
            }
        }
    }
    out
}

/// LOOP_SECS of noise at Pebble's level (0.16), its end crossfaded into its start so it loops without a click.
fn noise_loop(kind: Noise, volume: f32) -> Vec<f32> {
    let n = RATE as usize * LOOP_SECS;
    let x = RATE as usize / 2;
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
    let mut white = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    };
    let (mut b0, mut b1, mut b2, mut last) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut d: Vec<f32> = (0..n + x)
        .map(|_| {
            let w = white();
            if kind == Noise::Rain {
                b0 = 0.99765 * b0 + w * 0.099;
                b1 = 0.963 * b1 + w * 0.2965;
                b2 = 0.57 * b2 + w * 1.0526;
                (b0 + b1 + b2 + w * 0.1848) * 0.11
            } else {
                last = (last + 0.02 * w) / 1.02;
                last * 3.5
            }
        })
        .collect();
    for i in 0..x {
        let a = i as f32 / x as f32;
        d[i] = d[i] * a + d[n + i] * (1.0 - a);
    }
    d.truncate(n);
    for (i, s) in d.iter_mut().enumerate() {
        let swell = if kind == Noise::Waves { 0.1 * (TAU * 0.1 * i as f32 / RATE as f32).sin() } else { 0.0 };
        *s = (*s * (0.16 + swell) * volume).clamp(-1.0, 1.0);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chime_is_short_and_in_range() {
        let c = chime(1.0);
        assert_eq!(c.len(), (0.42 * RATE as f32) as usize);
        for k in ["hello", "bye", "question", "love", "poke", "grumpy", "dizzy", "achievement"] {
            let s = notes(chirp_notes(k), 1.0, 0.9);
            assert!(s.iter().all(|x| x.is_finite() && x.abs() <= 1.0) && s.iter().any(|x| x.abs() > 0.03), "{k}");
        }
        assert!(c.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(c.iter().any(|s| s.abs() > 0.03), "audible");
        assert!(chime(0.0).iter().all(|s| *s == 0.0));
    }

    #[test]
    fn noises_loop_in_range() {
        for k in [Noise::Rain, Noise::Deep, Noise::Waves] {
            let d = noise_loop(k, 1.0);
            assert_eq!(d.len(), RATE as usize * LOOP_SECS);
            assert!(d.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{k:?}");
            let rms = (d.iter().map(|s| s * s).sum::<f32>() / d.len() as f32).sqrt();
            assert!(rms > 0.005 && rms < 0.5, "{k:?} rms {rms}");
            // the seam: the last sample runs on into the first
            assert!((d[d.len() - 1] - d[0]).abs() < 0.05, "{k:?} seam");
        }
    }

    #[test]
    fn silent_buffers_play_through() {
        // silence only; a PC without speakers cannot open waveOut
        let Some(mut o) = Out::open(vec![vec![0.0; 2205], vec![0.0; 2205]]) else { return };
        let t = std::time::Instant::now();
        while !o.done(1) { assert!(t.elapsed() < Duration::from_secs(3)); std::thread::sleep(Duration::from_millis(20)) }
        o.again(1);
        while !o.done(1) { assert!(t.elapsed() < Duration::from_secs(3)); std::thread::sleep(Duration::from_millis(20)) }
    }

    #[test]
    #[ignore = "plays sound: run by hand and listen (a chime, then rain fading in for 12 s, past one loop)"]
    fn sound_manual() {
        play_chime(1.0);
        std::thread::sleep(Duration::from_secs(1));
        start_noise(Noise::Rain, 1.0);
        std::thread::sleep(Duration::from_secs(12));
        stop_noise();
        std::thread::sleep(Duration::from_millis(300));
    }
}
