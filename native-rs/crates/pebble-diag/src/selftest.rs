// The self-test: tries each Windows service Native uses, read-only (no volume, radio or window changes).
// Ported from native/Selftest.cs. Call from a worker thread: it waits on WinRT calls.
use crate::diag::Line;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};

type R = Result<String, String>;

fn e(x: windows::core::Error) -> String { x.message() }

fn check(out: &mut Vec<Line>, name: &str, f: impl FnOnce() -> R) {
    match f() { Ok(d) => out.push(Line::new(name, true, d)), Err(d) => out.push(Line::new(name, false, d)) }
}

pub fn run(aumid: &str) -> Vec<Line> {
    // SAFETY: balanced with CoUninitialize below; an already-initialised thread just reports a different mode.
    let inited = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let mut v = Vec::new();
    check(&mut v, "Native: process tree", process_tree);
    check(&mut v, "Native: windows", windows_count);
    check(&mut v, "Native: foreground", foreground);
    check(&mut v, "Native: screen capture", screen);
    check(&mut v, "Native: volume (audio endpoint)", audio);
    check(&mut v, "Native: keyboard", keyboard);
    check(&mut v, "Native: media session manager", media);
    check(&mut v, "Native: radios", radios);
    check(&mut v, "Native: voices", voices);
    check(&mut v, "Native: text recognition (OCR)", ocr);
    check(&mut v, "Native: UI Automation", uia);
    check(&mut v, "Native: toasts", || toasts(aumid));
    if inited { unsafe { CoUninitialize() } }
    v
}

fn process_tree() -> R {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    // SAFETY: plain snapshot walk with a sized PROCESSENTRY32W.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(e)?;
        let me = std::process::id();
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut found, mut n) = (false, 0);
        let mut more = Process32FirstW(snap, &mut p).is_ok();
        while more { n += 1; found |= p.th32ProcessID == me; more = Process32NextW(snap, &mut p).is_ok(); }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
        if found { Ok(format!("{n} processes")) } else { Err("own process missing".into()) }
    }
}

fn windows_count() -> R {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsWindowVisible};
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: l is the &mut u32 passed below.
        if unsafe { IsWindowVisible(h) }.as_bool() { unsafe { *(l.0 as *mut u32) += 1 } }
        true.into()
    }
    let mut n = 0u32;
    // SAFETY: n outlives the synchronous call.
    unsafe { EnumWindows(Some(each), LPARAM(&mut n as *mut u32 as isize)) }.map_err(e)?;
    Ok(format!("{n} visible windows"))
}

fn foreground() -> R {
    // SAFETY: no arguments.
    let h = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    Ok(if h.is_invalid() { "desktop".into() } else { "a window has focus".into() })
}

fn screen() -> R {
    use windows::Win32::Graphics::Gdi::*;
    // SAFETY: a 16x16 copy from the screen into a scratch bitmap, all released after.
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() { return Err("no screen DC".into()) }
        let mem = CreateCompatibleDC(Some(dc));
        let bmp = CreateCompatibleBitmap(dc, 16, 16);
        let old = SelectObject(mem, bmp.into());
        let ok = BitBlt(mem, 0, 0, 16, 16, Some(dc), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, dc);
        ok.map(|_| "capture ok".into()).map_err(e)
    }
}

fn audio() -> R {
    use windows::Win32::Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    // SAFETY: read-only COM calls on the default speakers.
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).map_err(e)?;
        let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).map_err(e)?;
        Ok(format!("{}%", (vol.GetMasterVolumeLevelScalar().map_err(e)? * 100.0).round()))
    }
}

fn keyboard() -> R {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    // SAFETY: 0 is the calling thread.
    let l = unsafe { GetKeyboardLayout(0) };
    if l.0.is_null() { Err("no layout".into()) } else { Ok(format!("layout {:04X}", (l.0 as usize) & 0xFFFF)) }
}

fn media() -> R {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as M;
    let m = M::RequestAsync().map_err(e)?.join().map_err(e)?;
    Ok(format!("{} sessions", m.GetSessions().map_err(e)?.Size().map_err(e)?))
}

fn radios() -> R {
    use windows::Devices::Radios::Radio;
    let r = Radio::GetRadiosAsync().map_err(e)?.join().map_err(e)?;
    Ok(format!("{} radios", r.Size().map_err(e)?))
}

fn voices() -> R {
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;
    Ok(format!("{} voices", SpeechSynthesizer::AllVoices().map_err(e)?.Size().map_err(e)?))
}

fn ocr() -> R {
    use windows::Media::Ocr::OcrEngine;
    let n = OcrEngine::AvailableRecognizerLanguages().map_err(e)?.Size().map_err(e)?;
    if n > 0 { Ok(format!("{n} languages")) } else { Err("no OCR language installed (Settings → Time & language)".into()) }
}

fn uia() -> R {
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    // SAFETY: read-only; fetches the desktop element only.
    unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).map_err(e)?;
        a.GetRootElement().map_err(e)?;
    }
    Ok("ok".into())
}

fn toasts(aumid: &str) -> R {
    use windows::UI::Notifications::{NotificationSetting, ToastNotificationManager};
    if aumid.is_empty() { return Err("no app id registered".into()) }
    let n = ToastNotificationManager::CreateToastNotifierWithId(&aumid.into()).map_err(e)?;
    match n.Setting().map_err(e)? {
        NotificationSetting::Enabled => Ok(format!("enabled for {aumid}")),
        s => Err(format!("notifications are blocked for {aumid} (setting {})", s.0)),
    }
}
