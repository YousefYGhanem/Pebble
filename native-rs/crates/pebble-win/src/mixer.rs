// The volume mixer (native/Mixer.cs): each app that plays on the default speakers, with its own volume and mute.
use crate::audio::{err, speakers_device};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, ISimpleAudioVolume};
use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};
use windows::core::Interface;

/// One app with sound (all its sessions and processes together).
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    /// The program's name without .exe ("chrome"): the key for set_volume / set_muted.
    pub process: String,
    /// What to show: the session's own name, else the program's name capitalised ("Chrome").
    pub name: String,
    pub pid: u32,
    /// 0–1
    pub volume: f32,
    pub muted: bool,
    /// The loudest of its sessions right now, 0–1.
    pub peak: f32,
}

/// The live sessions (pid, control), skipping the system's own sounds and expired ones (an app that closed).
fn sessions() -> Result<Vec<(u32, IAudioSessionControl2)>, String> {
    unsafe {
        let manager: IAudioSessionManager2 = speakers_device().and_then(|d| d.Activate(CLSCTX_ALL, None)).map_err(err)?;
        let all = manager.GetSessionEnumerator().map_err(err)?;
        let mut out = Vec::new();
        for i in 0..all.GetCount().map_err(err)? {
            let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            // S_OK means it is the system sounds session (S_FALSE: an app)
            if s.IsSystemSoundsSession() == S_OK || s.GetState().is_ok_and(|st| st == AudioSessionStateExpired) { continue }
            if let Ok(pid) = s.GetProcessId() && pid != 0 { out.push((pid, s)) }
        }
        Ok(out)
    }
}

fn display_name(s: &IAudioSessionControl2) -> String {
    unsafe {
        s.GetDisplayName().map(|p| { let n = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); n }).unwrap_or_default()
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The apps with sound now, one entry per program.
pub fn list() -> Result<Vec<App>, String> {
    let mut apps: Vec<App> = Vec::new();
    for (pid, s) in sessions()? {
        let process = crate::process::name_of(pid).unwrap_or_else(|| format!("#{pid}"));
        let peak = s.cast::<IAudioMeterInformation>().and_then(|m| unsafe { m.GetPeakValue() }).unwrap_or(0.0);
        if let Some(a) = apps.iter_mut().find(|a| a.process == process) { a.peak = a.peak.max(peak); continue }
        let Ok(v) = s.cast::<ISimpleAudioVolume>() else { continue };
        let (Ok(volume), Ok(muted)) = (unsafe { v.GetMasterVolume() }, unsafe { v.GetMute() }) else { continue };
        // some apps name their session ("@%SystemRoot%\…" is a resource reference, not a name)
        let own = display_name(&s);
        let name = if own.is_empty() || own.starts_with('@') { capitalised(&process) } else { own };
        apps.push(App { process, name, pid, volume, muted: muted.as_bool(), peak });
    }
    Ok(apps)
}

fn each(process: &str, f: impl Fn(&ISimpleAudioVolume) -> windows::core::Result<()>) -> Result<(), String> {
    for (pid, s) in sessions()? {
        if crate::process::name_of(pid).is_some_and(|n| n.eq_ignore_ascii_case(process)) {
            s.cast::<ISimpleAudioVolume>().and_then(|v| f(&v)).map_err(err)?;
        }
    }
    Ok(())
}

/// Sets an app's volume (0–1, clamped) on every session of every process of that program.
pub fn set_volume(process: &str, volume: f32) -> Result<(), String> {
    each(process, |v| unsafe { v.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null()) })
}

/// Mutes or unmutes an app (every session of every process of that program).
pub fn set_muted(process: &str, muted: bool) -> Result<(), String> {
    each(process, |v| unsafe { v.SetMute(muted, std::ptr::null()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitalises() {
        assert_eq!(capitalised("spotify"), "Spotify");
        assert_eq!(capitalised(""), "");
    }

    #[test]
    fn lists_sessions() {
        let Ok(apps) = list() else { return }; // no speakers
        for a in apps {
            assert!(!a.process.is_empty() && a.pid != 0, "{a:?}");
            assert!((0.0..=1.0).contains(&a.volume) && (0.0..=1.0).contains(&a.peak), "{a:?}");
        }
    }
}
