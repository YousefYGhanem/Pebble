// Windows notifications (toasts). An unpackaged app needs a Start-menu shortcut that carries its AppUserModelID.
// M1 has no COM activator: a click reaches on_click only while the app runs (Activated on the toast). A click after
// the app quit, from the Action Center, would need one.
use std::path::Path;
use std::sync::Mutex;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PSCoerceToCanonicalValue};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

fn err(e: windows::core::Error) -> String { e.message() }

/// Makes sure the Start-menu shortcut (name.lnk → exe) carries app_id, so Windows shows toasts as this app.
pub fn register(app_id: &str, name: &str, exe: &Path) -> Result<(), String> {
    let appdata = std::env::var_os("APPDATA").ok_or("no APPDATA")?;
    let lnk = Path::new(&appdata).join(r"Microsoft\Windows\Start Menu\Programs").join(format!("{name}.lnk"));
    let lnk = HSTRING::from(lnk.as_os_str());
    unsafe {
        // S_FALSE (already initialised) also needs its CoUninitialize; another apartment mode is fine as it is
        let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let out = (|| {
            if let Ok((path, id)) = read_link(&lnk) && path.eq_ignore_ascii_case(&exe.to_string_lossy()) && id == app_id { return Ok(()) }
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            let store: IPropertyStore = link.cast()?;
            let mut v = PROPVARIANT::from(app_id);
            // the shortcut wants the id as VT_LPWSTR, not the BSTR PROPVARIANT::from makes
            PSCoerceToCanonicalValue(&PKEY_AppUserModel_ID, &mut v)?;
            store.SetValue(&PKEY_AppUserModel_ID, &v)?;
            store.Commit()?;
            link.cast::<IPersistFile>()?.Save(&lnk, true)
        })();
        if inited { CoUninitialize() }
        out.map_err(err)
    }
}

/// The shortcut's target and AppUserModelID.
unsafe fn read_link(lnk: &HSTRING) -> windows::core::Result<(String, String)> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(lnk, STGM_READ)?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
        let path = String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())]);
        let id = link.cast::<IPropertyStore>()?.GetValue(&PKEY_AppUserModel_ID)?.to_string();
        Ok((path, id))
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn xml(title: &str, body: &str, tag: &str) -> String {
    format!(
        r#"<toast launch="{}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        escape(tag), escape(title), escape(body)
    )
}

// a toast dropped on our side can lose its Activated handler, so the recent ones stay referenced
static LIVE: Mutex<Vec<ToastNotification>> = Mutex::new(Vec::new());

/// Shows a toast; a click calls on_click(tag) on a Windows thread pool thread while the app runs.
pub fn show(app_id: &str, title: &str, body: &str, tag: &str, on_click: impl Fn(String) + Send + Sync + 'static) -> Result<(), String> {
    let doc = XmlDocument::new().map_err(err)?;
    doc.LoadXml(&HSTRING::from(xml(title, body, tag))).map_err(err)?;
    let toast = ToastNotification::CreateToastNotification(&doc).map_err(err)?;
    let tag = tag.to_string();
    toast.Activated(&TypedEventHandler::new(move |_, _| { on_click(tag.clone()); Ok(()) })).map_err(err)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id)).map_err(err)?.Show(&toast).map_err(err)?;
    let mut live = LIVE.lock().unwrap_or_else(|p| p.into_inner());
    if live.len() >= 32 { live.remove(0); }
    live.push(toast);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml() {
        assert_eq!(escape(r#"a<b>&"c"'d'"#), "a&lt;b&gt;&amp;&quot;c&quot;&apos;d&apos;");
    }

    #[test]
    fn toast_xml_parses_and_carries_tag() {
        let x = xml("Claude <done>", "it's & ready", "s1\"x");
        assert!(x.contains(r#"launch="s1&quot;x""#));
        assert!(x.contains("<text>Claude &lt;done&gt;</text><text>it&apos;s &amp; ready</text>"));
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from(x)).unwrap();
    }

    #[test]
    #[ignore = "writes a Start-menu shortcut and shows a toast: run by hand, then click it within 10 s"]
    fn toast_manual() {
        let id = "dev.pebble.native.test";
        register(id, "Pebble Native Test", &std::env::current_exe().unwrap()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        show(id, "Pebble Native", "Click me <3 & see the tag", "tag-1", move |t| { let _ = tx.lock().unwrap().send(t); }).unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)).as_deref(), Ok("tag-1"));
    }
}
