// Ending a dev server from its card (app/main/connectors/ports.ts): which program listens on a port, then end it.
use std::collections::BTreeSet;
use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER};
use windows::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

/// The listeners' table of one address family: a count, then its rows.
fn table<R: Copy>(family: u16) -> Vec<R> {
    let mut size = 0u32;
    // SAFETY: with no buffer it only says how much room it needs
    unsafe { GetExtendedTcpTable(None, &mut size, false, family.into(), TCP_TABLE_OWNER_PID_LISTENER, 0) };
    size += 4096; // a listener that starts in between fits too
    let mut buf = vec![0u32; size as usize / 4 + 1]; // u32: the rows' own alignment
    // SAFETY: buf holds at least `size` bytes
    if unsafe { GetExtendedTcpTable(Some(buf.as_mut_ptr().cast()), &mut size, false, family.into(), TCP_TABLE_OWNER_PID_LISTENER, 0) } != 0 { return vec![] }
    let room = (buf.len() - 1) * 4 / size_of::<R>();
    // SAFETY: Windows filled buf[0] rows of R from buf[1] on; both row types hold only u32s and bytes
    unsafe { std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<R>(), (buf[0] as usize).min(room)) }.to_vec()
}

/// The processes that listen on this port (IPv4 and IPv6: Vite listens on ::1 only).
fn listeners(port: u16) -> BTreeSet<u32> {
    let is = |p: u32| u16::from_be(p as u16) == port; // network order, in the low half
    table::<MIB_TCPROW_OWNER_PID>(AF_INET.0).iter().filter(|r| is(r.dwLocalPort)).map(|r| r.dwOwningPid)
        .chain(table::<MIB_TCP6ROW_OWNER_PID>(AF_INET6.0).iter().filter(|r| is(r.dwLocalPort)).map(|r| r.dwOwningPid)).collect()
}

/// Programs that listen for others (containers, Linux, Windows itself): ending one would end much more than the server.
fn is_shared(pid: u32, name: &str) -> bool {
    let n = name.to_lowercase();
    pid <= 4 || n.is_empty() || pid == std::process::id()
        || ["system", "svchost", "services", "lsass", "wininit", "vmms", "vmcompute", "vmwp", "wslrelay", "wslhost", "wslservice", "gvproxy", "electron"].contains(&n.as_str())
        || ["com.docker.", "docker", "podman", "pebble"].iter().any(|p| n.starts_with(p))
}

/// Ends what listens on this port. All of them are looked at before any is ended.
pub fn stop_port(port: u16) -> Result<(), String> {
    let pids: Vec<(u32, String)> = listeners(port).into_iter().map(|p| (p, crate::process::name_of(p).unwrap_or_default())).collect();
    if pids.is_empty() { return Err(pebble_core::t("x.localhost.nobody", &[("n", &port.to_string())])) }
    if let Some((_, name)) = pids.iter().find(|(p, n)| is_shared(*p, n)) {
        return Err(if name.is_empty() { pebble_core::t("x.localhost.other", &[]) } else { pebble_core::t("x.localhost.owner", &[("name", name)]) })
    }
    for (pid, name) in pids {
        let no = || pebble_core::t("x.localhost.cannot", &[("name", &name)]);
        // SAFETY: the handle is ours and closed once
        unsafe {
            let h = match OpenProcess(PROCESS_TERMINATE, false, pid) {
                Ok(h) => h,
                Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => continue, // it ended by itself
                Err(_) => return Err(no()),
            };
            let ended = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
            ended.map_err(|_| no())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_programs_are_never_ended() {
        for n in ["svchost", "System", "com.docker.backend", "wslrelay", "Pebble", "PebbleNative", ""] { assert!(is_shared(999_999, n), "{n}"); }
        for n in ["node", "python", "php", "java", "ruby"] { assert!(!is_shared(999_999, n), "{n}"); }
        assert!(is_shared(4, "node"));
    }

    #[test]
    fn finds_its_own_listeners_and_never_ends_itself() {
        for addr in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(l) = std::net::TcpListener::bind(addr) else { continue }; // a PC without IPv6
            let port = l.local_addr().unwrap().port();
            assert!(listeners(port).contains(&std::process::id()), "{addr}");
            assert!(stop_port(port).unwrap_err().contains("stop it there"));
            drop(l);
            assert_eq!(stop_port(port).unwrap_err(), format!("Nothing listens on {port} any more"));
        }
    }

    #[test]
    fn ends_a_server_that_listens() {
        use std::io::{BufRead, BufReader};
        let script = "$l=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0);$l.Start();$l.LocalEndpoint.Port;Start-Sleep 60";
        let mut child = std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", script]).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let r = stop_port(line.trim().parse().unwrap());
        let ended = child.wait().unwrap(); // at most the script's own minute
        assert_eq!(r, Ok(()));
        assert_eq!(ended.code(), Some(1));
    }
}
