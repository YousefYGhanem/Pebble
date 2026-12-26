// The batteries of wireless accessories (native/Accessories.cs), from four places, without administrator rights:
//  - Bluetooth devices that tell Windows their battery (mice, keyboards, headphones of any brand; Windows' Settings
//    shows the same number), read from the device tree (cfgmgr32)
//  - game controllers Windows knows (Xbox and others, through Windows.Gaming.Input)
//  - Razer wireless mice and keyboards through their receiver: the request Razer Synapse makes (a HID feature
//    report, documented by the OpenRazer project)
//  - Logitech devices through HID++ 2.0 (as Logitech's own software; documented by the Solaar project)
// batteries() blocks (up to a few seconds with a Logitech receiver: each empty slot waits 0.5 s): call it from a
// worker, every 30 s or so. It is not reentrant-safe to call from two threads at once (Razer's cache is locked).
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Gaming::Input::RawGameController;
use windows::System::Power::BatteryStatus;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
    CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    GUID_DEVINTERFACE_HID, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetFeature, HidD_GetPreparsedData, HidD_GetProductString,
    HidD_SetFeature, HidP_GetCaps, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED};
use windows::core::{GUID, HSTRING, PCWSTR};

/// What an accessory is (the icon on the island).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { Mouse, Keyboard, Headset, Controller, Device }

impl Kind {
    /// "mouse", "keyboard", "headset", "controller" or "device", as the Electron app's Accessory.kind.
    pub fn as_str(self) -> &'static str {
        match self { Kind::Mouse => "mouse", Kind::Keyboard => "keyboard", Kind::Headset => "headset", Kind::Controller => "controller", Kind::Device => "device" }
    }
}

/// One accessory's battery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battery {
    /// Stable while the device stays connected the same way ("bt:<address>", "pad:<id>", "razer:<path>", "logi:<path>#<slot>").
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// 1–100
    pub percent: u8,
    /// Bluetooth does not tell: false there.
    pub charging: bool,
}

/// Every accessory that reports a battery now, each once (by name; first source wins: Razer, Logitech,
/// controllers, Bluetooth). Blocking: see the top of this file.
pub fn batteries() -> Vec<Battery> {
    crate::audio::com();
    let mut list = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |id: String, name: &str, kind: Option<Kind>, level: i32, charging: bool| {
        let name = name.trim();
        // 0: asleep or not really there
        if !(1..=100).contains(&level) || name.is_empty() || !seen.insert(name.to_lowercase()) { return }
        list.push(Battery { id, name: name.to_string(), kind: kind.unwrap_or_else(|| kind_of(name)), percent: level as u8, charging });
    };
    let hid = hid_paths();
    for (id, name, level, charging) in razer(&hid) { add(id, &name, None, level, charging) }
    for (id, name, kind, level, charging) in logitech(&hid) { add(id, &name, kind, level, charging) }
    for (id, name, level, charging) in controllers() { add(id, &name, Some(Kind::Controller), level, charging) }
    for (id, name, kind, level) in bluetooth() { add(id, &name, kind, level, false) }
    list
}

/// The kind of accessory, from its name.
pub fn kind_of(name: &str) -> Kind {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["mouse", "viper", "deathadder", "basilisk", "naga", "orochi", "cobra", "pro click", "mx master", "mx anywhere", "g pro", "g502", "g305", "g703", "g903", "superlight", "rival", "aerox", "prime", "harpoon", "dark core", "m65", "pulsefire", "xm1", "trackball", "magic mouse"]) {
        return Kind::Mouse;
    }
    if has(&["keyboard", "blackwidow", "huntsman", "deathstalker", "ornata", "pro type", "mx keys", "craft", "apex", "k70", "k95", "k100", "alloy", "magic keyboard", "keychron"]) {
        return Kind::Keyboard;
    }
    if has(&["headset", "headphone", "earbud", "buds", "airpods", "kraken", "barracuda", "blackshark", "nari", "arctis", "virtuoso", "void", "hyperx cloud", "wh-", "wf-", "bose", "jabra", "beats"]) {
        return Kind::Headset;
    }
    if has(&["controller", "gamepad", "dualsense", "dualshock", "xbox", "joy-con", "8bitdo"]) { return Kind::Controller }
    Kind::Device
}

// ---------- Bluetooth ----------

const BT_BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
const FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
const DESCRIPTION: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };

/// A NUL-separated list of strings, as cfgmgr32 returns them.
fn split(buf: &[u16]) -> Vec<String> {
    buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn present_ids() -> Vec<String> {
    let mut len = 0u32;
    // SAFETY: the buffer is as large as asked
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS || len == 0 { return vec![] }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(PCWSTR::null(), &mut buf, CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS { return vec![] }
        split(&buf)
    }
}

fn node(id: &str) -> Option<u32> {
    let mut n = 0;
    // SAFETY: valid out pointer and string
    (unsafe { CM_Locate_DevNodeW(&mut n, &HSTRING::from(id), CM_LOCATE_DEVNODE_NORMAL) } == CR_SUCCESS).then_some(n)
}

fn property(node: u32, key: &DEVPROPKEY, buf: &mut [u8]) -> Option<usize> {
    let (mut kind, mut size) = (DEVPROPTYPE::default(), buf.len() as u32);
    // SAFETY: the buffer is as large as passed
    (unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buf.as_mut_ptr()), &mut size, 0) } == CR_SUCCESS).then_some(size as usize)
}

fn text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut buf = [0u8; 512];
    let n = property(node, key, &mut buf)?;
    if n < 2 { return None }
    let wide: Vec<u16> = buf[..n].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&wide)).filter(|s| !s.is_empty())
}

/// The device address in a Bluetooth service's id: `BTHENUM\{0000111e-…}_LOCALMFG&0002\7&1a2b&0&A1B2C3D4E5F6_C00000000`.
pub fn service_address(id: &str) -> Option<&str> {
    let b = id.as_bytes();
    (0..b.len().saturating_sub(13)).find_map(|i| {
        (b[i] == b'&' && b[i + 13] == b'_' && b[i + 1..i + 13].iter().all(u8::is_ascii_hexdigit)).then(|| &id[i + 1..i + 13])
    })
}

/// Bluetooth devices present now that tell Windows their battery. Headphones tell it on their hands-free service
/// ("Nothing Ear (a) Hands-Free AG"): the device it belongs to gives the name, and that service means headphones.
fn bluetooth() -> Vec<(String, String, Option<Kind>, i32)> {
    let ids = present_ids();
    // each Bluetooth device's own node (BTHENUM\DEV_<address>) names it; its services carry the same address
    let mut devices = HashMap::new();
    for id in &ids {
        if id.len() > 24 && id.get(..12).is_some_and(|p| p.eq_ignore_ascii_case(r"BTHENUM\DEV_"))
            && let Some(n) = node(id) && let Some(name) = text(n, &FRIENDLY_NAME).or_else(|| text(n, &DESCRIPTION))
        {
            devices.insert(id[12..24].to_uppercase(), name);
        }
    }
    let mut found = vec![];
    for id in &ids {
        if !id.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("BTH")) { continue }
        let Some(n) = node(id) else { continue };
        let mut level = [0u8; 1];
        if property(n, &BT_BATTERY, &mut level).is_none() { continue }
        let upper = id.to_uppercase();
        let service = upper.starts_with(r"BTHENUM\{"); // a service of the device, not the device
        let address = if service { service_address(&upper) } else { None };
        let Some(name) = address.and_then(|a| devices.get(a).cloned()).or_else(|| text(n, &FRIENDLY_NAME)).or_else(|| text(n, &DESCRIPTION)) else { continue };
        // hands-free, headset or audio sink services: headphones
        let headset = service && ["{0000111E", "{00001108", "{0000110B"].iter().any(|s| upper.contains(s));
        let key = address.map_or_else(|| upper.clone(), str::to_string);
        found.push((format!("bt:{key}"), name, headset.then_some(Kind::Headset), i32::from(level[0])));
    }
    found
}

// ---------- game controllers ----------

fn controllers() -> Vec<(String, String, i32, bool)> {
    let Ok(all) = RawGameController::RawGameControllers() else { return vec![] }; // no game controller support
    // by index up to the size read once: the list's own iterator runs until GetAt fails, and while a game set up
    // its controllers it never did, filling memory at ~1 GB per 15 s (11 Dec 2026)
    let n = all.Size().unwrap_or(0).min(16);
    (0..n).filter_map(|i| all.GetAt(i).ok()).filter_map(|c| {
        let b = c.TryGetBatteryReport().ok()?;
        let full = b.FullChargeCapacityInMilliwattHours().ok()?.Value().ok()?;
        let left = b.RemainingCapacityInMilliwattHours().ok()?.Value().ok()?;
        if full <= 0 { return None }
        let id = c.NonRoamableId().map(|s| s.to_string_lossy()).unwrap_or_default();
        let name = c.DisplayName().ok()?.to_string_lossy();
        Some((format!("pad:{id}"), name, (f64::from(left) * 100.0 / f64::from(full)).round() as i32, b.Status().is_ok_and(|s| s == BatteryStatus::Charging)))
    }).collect()
}

// ---------- HID ----------

fn hid_paths() -> Vec<String> {
    let mut len = 0u32;
    // SAFETY: the buffer is as large as asked
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVINTERFACE_HID, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len == 0 {
            return vec![];
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_HID, PCWSTR::null(), &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS { return vec![] }
        split(&buf)
    }
}

/// An open HID device, closed when dropped.
struct Hid(HANDLE);

impl Hid {
    fn open(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Option<Hid> {
        // SAFETY: plain open, shared with the vendor's own software
        unsafe { CreateFileW(&HSTRING::from(path), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, flags, None) }.ok().map(Hid)
    }

    fn product(&self) -> Option<String> {
        let mut buf = [0u16; 128];
        // SAFETY: the buffer is as large as passed (bytes)
        if unsafe { HidD_GetProductString(self.0, buf.as_mut_ptr() as *mut c_void, 256) } == 0 { return None }
        Some(String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())]))
    }

    fn caps(&self) -> Option<HIDP_CAPS> {
        let mut data = PHIDP_PREPARSED_DATA::default();
        // SAFETY: the preparsed data is freed below
        unsafe {
            if HidD_GetPreparsedData(self.0, &mut data) == 0 { return None }
            let mut caps = HIDP_CAPS::default();
            let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
            HidD_FreePreparsedData(data);
            ok.then_some(caps)
        }
    }
}

impl Drop for Hid {
    fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } }
}

// ---------- Razer ----------

/// A Razer receiver's last reading, and the transaction id it answers to.
#[derive(Clone, Debug, PartialEq)]
struct Razer { tid: u8, name: String, level: i32, charging: bool }

/// By the receiver's path.
static RAZER: Mutex<Option<HashMap<String, Razer>>> = Mutex::new(None);

/// One Razer request (class 0x07: power; 0x80 battery, 0x84 charging): report id 0, then Razer's 90-byte report.
pub fn razer_request(tid: u8, id: u8) -> [u8; 91] {
    let mut b = [0u8; 91];
    b[2] = tid;
    b[6] = 0x02;
    b[7] = 0x07;
    b[8] = id;
    b[89] = b[3..89].iter().fold(0, |crc, x| crc ^ x);
    b
}

/// The answer's value (its second argument), or None when it is not a finished answer to that request.
pub fn razer_answer(r: &[u8; 91], id: u8) -> Option<u8> {
    (r[1] == 0x02 && r[7] == 0x07 && r[8] == id).then_some(r[10]) // status 2: done
}

fn razer_ask(h: &Hid, tid: u8, id: u8) -> Option<u8> {
    let b = razer_request(tid, id);
    // SAFETY: both buffers are as large as passed
    unsafe {
        if HidD_SetFeature(h.0, b.as_ptr() as *const c_void, 91) == 0 { return None }
        std::thread::sleep(Duration::from_millis(60)); // the receiver needs a moment to ask the device
        let mut r = [0u8; 91];
        if HidD_GetFeature(h.0, r.as_mut_ptr() as *mut c_void, 91) == 0 { return None }
        razer_answer(&r, id)
    }
}

/// A new reading (`ask`: transaction id, request), or the last one when the device did not answer: a sleeping mouse
/// or a busy receiver misses one now and then.
fn razer_read(last: Option<Razer>, name: impl FnOnce() -> String, mut ask: impl FnMut(u8, u8) -> Option<u8>) -> Option<Razer> {
    let tids = last.as_ref().map_or(vec![0x1F, 0x3F, 0xFF], |l| vec![l.tid]);
    match tids.into_iter().find_map(|t| ask(t, 0x80).map(|b| (t, b))) {
        Some((tid, b)) if b > 0 => Some(Razer { tid, name: name(), level: razer_percent(b), charging: ask(tid, 0x84) == Some(1) }),
        _ => last, // 0: the device is asleep or off
    }
}

/// Razer receivers (vendor 1532), each asked for its battery and charging.
fn razer(paths: &[String]) -> Vec<(String, String, i32, bool)> {
    let mut found = vec![];
    let mut guard = RAZER.lock().unwrap_or_else(|e| e.into_inner());
    let known = guard.get_or_insert_with(HashMap::new);
    for path in paths {
        let p = path.to_lowercase();
        // the control interface: the first (mi_00), or the only one when a device has a single interface
        if !p.contains("vid_1532") || (p.contains("&mi_") && !p.contains("&mi_00")) { continue }
        // no read/write access: feature reports only, shared with Synapse
        let Some(h) = Hid::open(path, 0, FILE_FLAGS_AND_ATTRIBUTES(0)) else { continue };
        let name = || h.product().unwrap_or_else(|| "Razer".into());
        let Some(r) = razer_read(known.get(&p).cloned(), name, |t, id| razer_ask(&h, t, id)) else { continue };
        found.push((format!("razer:{p}"), r.name.clone(), r.level, r.charging));
        known.insert(p, r);
    }
    found
}

/// Razer's battery byte (0–255) as a percent.
pub fn razer_percent(b: u8) -> i32 { (f64::from(b) * 100.0 / 255.0).round() as i32 }

// ---------- Logitech (HID++ 2.0) ----------

/// One HID++ 2.0 request: a long message (0x11), software id 0xA.
pub fn hidpp_request(dev: u8, feature: u8, function: u8, args: &[u8]) -> [u8; 20] {
    let mut m = [0u8; 20];
    m[0] = 0x11;
    m[1] = dev;
    m[2] = feature;
    m[3] = (function << 4) | 0x0A;
    m[4..4 + args.len().min(16)].copy_from_slice(&args[..args.len().min(16)]);
    m
}

/// What a message read back means for a request.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply { Ours, Error, Other }

pub fn hidpp_reply(req: &[u8; 20], r: &[u8]) -> Reply {
    if r.len() < 7 || r[1] != req[1] { return Reply::Other }
    if r[2] == 0xFF && r[3] == req[2] && r[4] == req[3] { return Reply::Error } // the device's error for this request
    if r[2] == req[2] && r[3] == req[3] { Reply::Ours } else { Reply::Other } // anything else: the receiver's own news, other software
}

/// (level, charging) from Unified Battery (0x1004) function 1, or Battery Status (0x1000) function 0.
pub fn logitech_battery(r: &[u8; 20], unified: bool) -> (i32, bool) {
    (i32::from(r[4]), if unified { matches!(r[6], 1 | 2) } else { matches!(r[6], 1 | 2 | 4) })
}

/// Logitech's name as shown: "Logitech …" unless it already says so (or is a G or MX model).
pub fn logitech_name(name: &str) -> String {
    let n = name.trim();
    if n.is_empty() { return "Logitech".into() }
    if n.to_lowercase().starts_with("logitech") || n.starts_with("G ") || n.starts_with("MX ") { n.into() } else { format!("Logitech {n}") }
}

struct Hidpp(Hid);

impl Hidpp {
    /// One request: the answer, or None (an error, or nothing within 0.5 s).
    fn ask(&self, dev: u8, feature: u8, function: u8, args: &[u8]) -> Option<[u8; 20]> {
        let m = hidpp_request(dev, feature, function, args);
        let deadline = Instant::now() + Duration::from_millis(500);
        self.io(false, &mut m.clone(), deadline)?;
        loop {
            let mut r = [0u8; 20];
            let n = self.io(true, &mut r, deadline)?;
            match hidpp_reply(&m, &r[..n]) { Reply::Ours => return Some(r), Reply::Error => return None, Reply::Other => {} }
        }
    }

    /// One overlapped read or write, given up at the deadline: bytes moved.
    fn io(&self, read: bool, buf: &mut [u8; 20], deadline: Instant) -> Option<usize> {
        let h = (self.0).0;
        let mut ov = OVERLAPPED::default();
        let mut n = 0u32;
        // SAFETY: buf and ov outlive the I/O: it either completes here or is cancelled and waited for
        unsafe {
            let started = if read { ReadFile(h, Some(buf), None, Some(&mut ov)) } else { WriteFile(h, Some(buf), None, Some(&mut ov)) };
            if let Err(e) = started && e.code() != windows::Win32::Foundation::ERROR_IO_PENDING.to_hresult() { return None }
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
            if GetOverlappedResultEx(h, &ov, &mut n, left, false).is_err() {
                let _ = CancelIoEx(h, Some(&ov));
                let _ = GetOverlappedResult(h, &ov, &mut n, true);
                return None;
            }
        }
        Some(n as usize)
    }

    /// The device's index for a HID++ feature: Some(0) when it does not have it, None when it did not answer.
    fn feature(&self, dev: u8, feature: u16) -> Option<u8> {
        self.ask(dev, 0x00, 0, &feature.to_be_bytes()).map(|r| r[4])
    }

    fn name_and_kind(&self, dev: u8) -> (String, Option<Kind>) {
        let Some(named) = self.feature(dev, 0x0005).filter(|i| *i > 0) else { return (String::new(), None) };
        let mut name = Vec::new();
        if let Some(count) = self.ask(dev, named, 0, &[]) {
            let want = usize::from(count[4]).min(60);
            while name.len() < want {
                let Some(part) = self.ask(dev, named, 1, &[name.len() as u8]) else { break };
                let chunk: Vec<u8> = part[4..20].iter().copied().take_while(|b| *b != 0).collect();
                if chunk.is_empty() { break }
                name.extend(chunk);
            }
            name.truncate(want);
        }
        let kind = self.ask(dev, named, 2, &[]).and_then(|t| match t[4] { 0 => Some(Kind::Keyboard), 3..=5 => Some(Kind::Mouse), 8 => Some(Kind::Headset), _ => None });
        (String::from_utf8_lossy(&name).into_owned(), kind)
    }
}

/// Each device paired to a Unifying, Bolt or Lightspeed receiver (slots 1–6), or connected by itself (Bluetooth,
/// cable). Battery from Unified Battery (0x1004), else Battery Status (0x1000); name and type from 0x0005.
fn logitech(paths: &[String]) -> Vec<(String, String, Option<Kind>, i32, bool)> {
    let mut found = vec![];
    for path in paths {
        let p = path.to_lowercase();
        if !p.contains("vid_046d") && !p.contains("vid&02046d") { continue }
        // read and write, shared (with G Hub), overlapped
        let Some(h) = Hid::open(path, (GENERIC_READ | GENERIC_WRITE).0, FILE_FLAG_OVERLAPPED) else { continue };
        // HID++ long messages: vendor page 0xFF00, 20 bytes
        if !h.caps().is_some_and(|c| c.UsagePage == 0xFF00 && c.OutputReportByteLength == 20) { continue }
        let h = Hidpp(h);
        let slots: &[u8] = if p.contains("vid&02046d") { &[0xFF] } else { &[1, 2, 3, 4, 5, 6, 0xFF] };
        for &dev in slots {
            let Some(unified) = h.feature(dev, 0x1004) else { continue }; // nothing there, or switched off
            let battery = if unified > 0 { h.ask(dev, unified, 1, &[]).map(|r| logitech_battery(&r, true)) } else { None }
                .or_else(|| h.feature(dev, 0x1000).filter(|i| *i > 0).and_then(|i| h.ask(dev, i, 0, &[])).map(|r| logitech_battery(&r, false)));
            let Some((level, charging)) = battery.filter(|(l, _)| (1..=100).contains(l)) else { continue };
            let (name, kind) = h.name_and_kind(dev);
            found.push((format!("logi:{p}#{dev}"), logitech_name(&name), kind, level, charging));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_from_names() {
        assert_eq!(kind_of("Razer Viper Ultimate"), Kind::Mouse);
        assert_eq!(kind_of("MX Keys"), Kind::Keyboard);
        assert_eq!(kind_of("Nothing Ear (a)"), Kind::Device);
        assert_eq!(kind_of("AirPods Pro"), Kind::Headset);
        assert_eq!(kind_of("Xbox Wireless Controller"), Kind::Controller);
        assert_eq!(Kind::Headset.as_str(), "headset");
    }

    #[test]
    fn razer_report() {
        let b = razer_request(0x1F, 0x80);
        assert_eq!((b[0], b[2], b[6], b[7], b[8]), (0, 0x1F, 0x02, 0x07, 0x80));
        assert_eq!(b[89], 0x02 ^ 0x07 ^ 0x80, "crc: xor of bytes 3–88");
        let mut r = [0u8; 91];
        r[1] = 0x02; r[7] = 0x07; r[8] = 0x80; r[10] = 255;
        assert_eq!(razer_answer(&r, 0x80), Some(255));
        assert_eq!(razer_answer(&r, 0x84), None, "an answer to another request");
        r[1] = 0x01;
        assert_eq!(razer_answer(&r, 0x80), None, "busy, not done");
        assert_eq!((razer_percent(255), razer_percent(128), razer_percent(0)), (100, 50, 0));
    }

    #[test]
    fn a_missed_razer_answer_keeps_the_last_reading() {
        let read = |last, battery: Option<u8>| razer_read(last, || "Viper".into(), |t, id| if t != 0x3F { None } else if id == 0x80 { battery } else { Some(0) });
        assert_eq!(read(None, None), None, "never answered: not shown");
        let first = read(None, Some(255)); // after a miss it is still asked
        assert_eq!(first, Some(Razer { tid: 0x3F, name: "Viper".into(), level: 100, charging: false }));
        assert_eq!(read(first.clone(), None), first);
        assert_eq!(read(first.clone(), Some(0)), first, "asleep");
        assert_eq!(read(first, Some(128)).map(|r| r.level), Some(50));
    }

    #[test]
    fn hidpp_messages() {
        let m = hidpp_request(2, 0x00, 0, &0x1004u16.to_be_bytes());
        assert_eq!(&m[..6], &[0x11, 2, 0x00, 0x0A, 0x10, 0x04]);
        let mut ours = [0u8; 20];
        ours[..5].copy_from_slice(&[0x11, 2, 0x00, 0x0A, 7]);
        assert_eq!(hidpp_reply(&m, &ours), Reply::Ours);
        assert_eq!(hidpp_reply(&m, &[0x11, 2, 0xFF, 0x00, 0x0A, 5, 0]), Reply::Error);
        assert_eq!(hidpp_reply(&m, &[0x11, 3, 0x00, 0x0A, 7, 0, 0]), Reply::Other, "another slot");
        assert_eq!(hidpp_reply(&m, &[0x11, 2, 0x00, 0x1A, 7]), Reply::Other, "too short");
        let mut b = [0u8; 20];
        b[4] = 85; b[6] = 2;
        assert_eq!(logitech_battery(&b, true), (85, true));
        b[6] = 4;
        assert_eq!((logitech_battery(&b, true), logitech_battery(&b, false)), ((85, false), (85, true)));
        assert_eq!((logitech_name("MX Master 3S"), logitech_name("POP Mouse"), logitech_name("")), ("MX Master 3S".into(), "Logitech POP Mouse".into(), "Logitech".into()));
    }

    #[test]
    fn bluetooth_service_address() {
        assert_eq!(service_address(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_LOCALMFG&0002\7&1A2B3C&0&A1B2C3D4E5F6_C00000000"), Some("A1B2C3D4E5F6"));
        assert_eq!(service_address(r"BTHENUM\DEV_A1B2C3D4E5F6\7&1A2B3C&0&BLUETOOTHDEVICE_A1B2C3D4E5F6"), None);
    }

    #[test]
    #[ignore = "prints this PC's accessory batteries"]
    fn live() {
        let t = Instant::now();
        let list = batteries();
        println!("batteries ({:?}): {list:#?}", t.elapsed());
        assert!(list.iter().all(|b| (1..=100).contains(&b.percent)));
    }
}
