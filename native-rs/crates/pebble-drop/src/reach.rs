// Can a phone on the same network reach this PC? Windows blocks incoming connections when the network is "Public",
// or when no firewall rule lets this program in (reach.ts). All checks are read-only; only allow_in_firewall changes
// anything, and only after Windows' own administrator prompt.
use std::net::Ipv4Addr;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NO_WINDOW: u32 = 0x0800_0000;

/// Is the network this PC is on set to "Public"? None when Windows does not say.
pub fn network_is_public() -> Option<bool> {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY_PUBLIC, NetworkListManager};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    // SAFETY: COM calls on this thread; a different apartment already set up by the caller is fine (the error is ignored)
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let nlm: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        let nets = nlm.GetNetworks(NLM_ENUM_NETWORK_CONNECTED).ok()?;
        let (mut any, mut public) = (false, false);
        loop {
            let mut one = [None];
            let mut got = 0;
            if nets.Next(&mut one, Some(&mut got)).is_err() || got == 0 { break }
            any = true;
            if one[0].as_ref()?.GetCategory().ok()? == NLM_NETWORK_CATEGORY_PUBLIC { public = true }
        }
        any.then_some(public)
    }
}

/// "Make it Private": Windows needs an administrator for it, so this opens Settings → Network (as Electron does),
/// where it is one switch.
pub fn make_private() -> Result<(), String> {
    Command::new("explorer.exe").arg("ms-settings:network-status").creation_flags(NO_WINDOW).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Read-only: does an enabled inbound "allow" rule cover this program on the active network? false when unsure.
/// Takes a second or two (PowerShell): call it from a thread.
pub fn firewall_allows(exe: &str) -> bool {
    powershell(&check_script(exe), Duration::from_secs(15)).is_some_and(|out| out.trim() == "True")
}

/// Adds the rule that lets this program take connections on private networks. Windows asks you first (administrator
/// prompt); nothing changes if you say no. Returns once the prompt is up: look again with firewall_allows.
pub fn allow_in_firewall(exe: &str) -> Result<(), String> {
    Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encode(&elevate_script(exe))])
        .creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// This PC's address on the local network (Wi-Fi or cable): a private address, a real adapter before a virtual one.
pub fn lan_address() -> Option<Ipv4Addr> { pick_lan(&adapters()) }

/// (adapter name, address) of every adapter that is up, except loopback.
fn adapters() -> Vec<(String, Ipv4Addr)> {
    use windows::Win32::NetworkManagement::IpHelper::{GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH};
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut len = 16 * 1024u32;
    let mut buf: Vec<u64> = Vec::new(); // u64: the structs need 8-byte alignment
    for _ in 0..3 {
        buf.resize(len as usize / 8 + 1, 0);
        // SAFETY: buf holds at least len bytes; Windows writes a linked list into it
        let r = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(buf.as_mut_ptr().cast()), &mut len) };
        if r == 0 { break }
        if r != 111 { return Vec::new() } // 111: buffer too small, len now says how big
    }
    let mut out = Vec::new();
    // SAFETY: the list lives in buf, which outlives this loop; each pointer is checked for null before use
    unsafe {
        let mut a = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while let Some(ad) = a.as_ref() {
            if ad.OperStatus.0 == 1 && ad.IfType != IF_TYPE_SOFTWARE_LOOPBACK {
                let name = ad.FriendlyName.to_string().unwrap_or_default();
                let mut u = ad.FirstUnicastAddress;
                while let Some(ua) = u.as_ref() {
                    if let Some(sa) = (ua.Address.lpSockaddr as *const SOCKADDR_IN).as_ref() && sa.sin_family == AF_INET {
                        out.push((name.clone(), Ipv4Addr::from(u32::from_be(sa.sin_addr.S_un.S_addr))));
                    }
                    u = ua.Next;
                }
            }
            a = ad.Next;
        }
    }
    out
}

fn is_private(ip: Ipv4Addr) -> bool { ip.is_private() }

fn is_virtual(name: &str) -> bool {
    let n = name.to_lowercase();
    ["vethernet", "virtualbox", "vmware", "wsl", "hyper-v", "docker", "loopback", "bluetooth"].iter().any(|w| n.contains(w))
}

/// Electron's choice: the first private address on a real adapter, else the first private address.
fn pick_lan(all: &[(String, Ipv4Addr)]) -> Option<Ipv4Addr> {
    let private: Vec<_> = all.iter().filter(|(_, ip)| is_private(*ip)).collect();
    private.iter().find(|(n, _)| !is_virtual(n)).or(private.first()).map(|(_, ip)| *ip)
        // no private address at all: any non-loopback one, as Electron
        .or_else(|| all.first().map(|(_, ip)| *ip))
}

fn ps_quote(s: &str) -> String { format!("'{}'", s.replace('\'', "''")) }

fn check_script(exe: &str) -> String {
    format!(
        "$p = (Get-NetConnectionProfile | Where-Object IPv4Connectivity -ne Disconnected | Select-Object -First 1).NetworkCategory\n\
         $exe = {}\n\
         $ok = @(Get-NetFirewallApplicationFilter | Where-Object {{ $_.Program -ieq $exe }} | Get-NetFirewallRule | \
         Where-Object {{ $_.Enabled -eq \"True\" -and $_.Direction -eq \"Inbound\" -and $_.Action -eq \"Allow\" -and ($_.Profile -eq \"Any\" -or \"$($_.Profile)\" -match \"$p\") }}).Count -gt 0\n\
         \"$ok\"", ps_quote(exe))
}

/// Outer script: starts an elevated PowerShell (Windows' prompt) that adds the rule. The rule itself travels encoded,
/// so the path cannot break out of its quotes.
fn elevate_script(exe: &str) -> String {
    // first the rules this name holds for this exe or for one that is gone, so Allow twice never piles up rules
    // (Electron Pebble's own rule, of the same name, stays)
    let q = ps_quote(exe);
    let rule = format!("Get-NetFirewallRule -DisplayName 'Pebble phone drop' -ErrorAction SilentlyContinue | Where-Object {{ $p = ($_ | Get-NetFirewallApplicationFilter).Program; $p -ieq {q} -or -not (Test-Path -LiteralPath $p) }} | Remove-NetFirewallRule\nNew-NetFirewallRule -DisplayName 'Pebble phone drop' -Direction Inbound -Action Allow -Profile Private -Program {q}");
    format!("Start-Process powershell -Verb RunAs -WindowStyle Hidden -ArgumentList '-NoProfile','-EncodedCommand','{}'", encode(&rule))
}

/// -EncodedCommand: UTF-16LE in base64 (quotes in a -Command argument do not survive Windows' command line).
fn encode(script: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char) } else { s.push('=') }
        }
    }
    s
}

fn powershell(script: &str, timeout: Duration) -> Option<String> {
    let mut child = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encode(script)])
        .creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    // the output is tiny, so the pipe never fills while we wait
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > timeout { let _ = child.kill(); return None }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout?, &mut out).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(n: &str, ip: [u8; 4]) -> (String, Ipv4Addr) { (n.into(), Ipv4Addr::from(ip)) }

    #[test]
    fn picks_a_real_private_adapter_first() {
        let all = [a("vEthernet (WSL)", [172, 20, 1, 1]), a("Wi-Fi", [192, 168, 1, 7]), a("Ethernet", [10, 0, 0, 5])];
        assert_eq!(pick_lan(&all), Some(Ipv4Addr::new(192, 168, 1, 7)));
        assert_eq!(pick_lan(&all[..1]), Some(Ipv4Addr::new(172, 20, 1, 1)), "only a virtual one: still better than none");
        assert_eq!(pick_lan(&[a("Wi-Fi", [8, 8, 4, 4])]), Some(Ipv4Addr::new(8, 8, 4, 4)));
        assert_eq!(pick_lan(&[]), None);
        assert!(!is_private(Ipv4Addr::new(172, 32, 0, 1)) && is_private(Ipv4Addr::new(172, 31, 0, 1)));
    }

    /// Read-only looks at this PC (nothing is changed); `--ignored` also runs the slow PowerShell one.
    #[test]
    fn windows_answers_without_crashing() {
        println!("lan {:?}, public {:?}", lan_address(), network_is_public());
    }

    #[test]
    #[ignore]
    fn firewall_check_runs() {
        println!("allows cmd.exe: {}", firewall_allows(r"C:\Windows\System32\cmd.exe"));
    }

    #[test]
    fn base64_utf16() {
        // "Hi" in UTF-16LE is 48 00 69 00
        assert_eq!(encode("Hi"), "SABpAA==");
        assert_eq!(encode("a"), "YQA=");
    }

    #[test]
    fn a_path_cannot_break_out_of_its_quotes() {
        let s = check_script("C:\\it's\\Pebble.exe");
        assert!(s.contains("'C:\\it''s\\Pebble.exe'"));
        // the elevated script carries the path only as base64
        assert!(!elevate_script("C:\\x'; calc; '").contains("calc"));
    }
}
