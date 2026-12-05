// The default speakers: volume, mute, their name and the live peak level (the island's sound wave); every
// microphone's mute (native/Audio.cs). CoreAudio over COM; call from the app's own worker threads.
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ};
use windows::core::GUID;

pub(crate) fn err(e: windows::core::Error) -> String { e.message() }

/// COM on this thread, once (MTA). A thread that already chose another apartment keeps it: COM works there too.
pub(crate) fn com() {
    thread_local!(static ON: () = {
        // never uninitialised: the thread keeps COM objects cached until it ends
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    });
    ON.with(|_| ());
}

pub(crate) fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    com();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// The default speakers, as now.
pub(crate) fn speakers_device() -> windows::core::Result<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia) }
}

fn id_of(d: &IMMDevice) -> String {
    unsafe { d.GetId().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).unwrap_or_default() }
}

// PKEY_Device_FriendlyName: "Headphones (AirPods Pro)"
const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

fn name_of(d: &IMMDevice) -> String {
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&FRIENDLY_NAME)).map(|v| v.to_string()).unwrap_or_default() }
}

struct Endpoint { id: String, name: String, volume: IAudioEndpointVolume, meter: IAudioMeterInformation, checked: Instant }

thread_local!(static CACHE: RefCell<Option<Endpoint>> = const { RefCell::new(None) });

/// The speakers' controls, cached per thread: the peak is read 30 times a second, and which device is the default
/// (you may switch to headphones) is checked every few seconds.
fn with<T>(f: impl Fn(&Endpoint) -> windows::core::Result<T>) -> Result<T, String> {
    CACHE.with_borrow_mut(|cache| {
        if cache.as_ref().is_none_or(|e| e.checked.elapsed() > Duration::from_secs(3)) {
            let d = speakers_device().map_err(err)?;
            let id = id_of(&d);
            match cache.as_mut() {
                Some(e) if e.id == id => e.checked = Instant::now(),
                _ => unsafe {
                    *cache = Some(Endpoint {
                        name: name_of(&d),
                        volume: d.Activate(CLSCTX_ALL, None).map_err(err)?,
                        meter: d.Activate(CLSCTX_ALL, None).map_err(err)?,
                        id,
                        checked: Instant::now(),
                    });
                },
            }
        }
        let out = f(cache.as_ref().expect("filled above"));
        // the device went away: made afresh on the next call
        if out.is_err() { *cache = None }
        out.map_err(err)
    })
}

/// The default speakers now.
#[derive(Clone, Debug, PartialEq)]
pub struct Speakers {
    /// 0–1
    pub volume: f32,
    pub muted: bool,
    /// Their friendly name ("Speakers (Realtek Audio)"), "" when unknown.
    pub device: String,
}

/// The default speakers' volume, mute and name.
pub fn speakers() -> Result<Speakers, String> {
    with(|e| unsafe { Ok(Speakers { volume: e.volume.GetMasterVolumeLevelScalar()?, muted: e.volume.GetMute()?.as_bool(), device: e.name.clone() }) })
}

/// Sets the speakers' volume (0–1, clamped).
pub fn set_volume(volume: f32) -> Result<(), String> {
    with(|e| unsafe { e.volume.SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), std::ptr::null()) })
}

/// Mutes or unmutes the speakers.
pub fn set_muted(muted: bool) -> Result<(), String> {
    with(|e| unsafe { e.volume.SetMute(muted, std::ptr::null()) })
}

/// The loudest sample playing right now, 0–1 (0 when nothing plays). Cheap: fine to poll at 30 Hz.
pub fn peak() -> Result<f32, String> {
    with(|e| unsafe { e.meter.GetPeakValue() })
}

fn mics() -> windows::core::Result<Vec<IAudioEndpointVolume>> {
    unsafe {
        let all = enumerator()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        (0..all.GetCount()?).map(|i| all.Item(i)?.Activate(CLSCTX_ALL, None)).collect()
    }
}

/// Every microphone muted? None: there is none.
pub fn mic_muted() -> Result<Option<bool>, String> {
    let mics = mics().map_err(err)?;
    if mics.is_empty() { return Ok(None) }
    let mut all = true;
    for m in &mics { all &= unsafe { m.GetMute() }.map_err(err)?.as_bool(); }
    Ok(Some(all))
}

/// Mutes or unmutes every microphone (for every app at once); false when there is none.
pub fn set_mic_muted(muted: bool) -> Result<bool, String> {
    let mics = mics().map_err(err)?;
    for m in &mics { unsafe { m.SetMute(muted, std::ptr::null()) }.map_err(err)?; }
    Ok(!mics.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_speakers_peak_and_mics() {
        // a PC without speakers (a CI runner) has nothing to read
        let Ok(s) = speakers() else { return };
        assert!((0.0..=1.0).contains(&s.volume), "{s:?}");
        for _ in 0..30 { assert!((0.0..=1.0).contains(&peak().unwrap())); }
        let _ = mic_muted().unwrap();
    }
}
