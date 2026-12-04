// Processes (native/Windows.cs): parents from a Toolhelp snapshot, names, and the window that runs a process tree.
use std::collections::HashMap;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Console::GetConsoleWindow;
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
use windows::core::PWSTR;

struct Proc { parent: u32, exe: String }

/// Every running process: pid → its parent and exe file name.
fn snapshot() -> HashMap<u32, Proc> {
    let mut map = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return map };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                map.insert(e.th32ProcessID, Proc { parent: e.th32ParentProcessID, exe: String::from_utf16_lossy(&e.szExeFile[..n]) });
                if Process32NextW(snap, &mut e).is_err() { break }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

fn parents() -> HashMap<u32, u32> { snapshot().into_iter().map(|(pid, p)| (pid, p.parent)).collect() }

/// pid and its parents up the table; stops at 0, a loop (pids get reused) or 32 deep.
fn chain(parents: &HashMap<u32, u32>, pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut p = pid;
    while p != 0 && !out.contains(&p) && out.len() < 32 {
        out.push(p);
        p = parents.get(&p).copied().unwrap_or(0);
    }
    out
}

pub fn parent_of(pid: u32) -> Option<u32> { parents().get(&pid).copied().filter(|p| *p != 0) }
/// pid and its parents, pid first.
pub fn ancestors(pid: u32) -> Vec<u32> { chain(&parents(), pid) }

fn stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The program's name without .exe ("WindowsTerminal", "Code").
pub fn name_of(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let full = unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().and_then(|h| {
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
        })
    };
    // elevated or protected processes refuse OpenProcess, but the snapshot still names them
    full.or_else(|| snapshot().remove(&pid).map(|p| p.exe)).map(|p| stem(&p)).filter(|s| !s.is_empty())
}

/// The visible top-level window among pid and its parents (the terminal or editor running it): (its pid, hwnd).
/// try_console: also the console window a console process is attached to.
pub fn window_of_tree(pid: u32, try_console: bool) -> Option<(u32, isize)> {
    let mut owners = HashMap::new();
    for h in crate::window::top_windows() {
        if crate::window::is_app_window(h) { owners.entry(crate::window::pid_of(h)).or_insert(h.0 as isize); }
    }
    if let Some(p) = chain(&parents(), pid).into_iter().find(|p| owners.contains_key(p)) { return Some((p, owners[&p])) }
    if try_console {
        let c = unsafe { GetConsoleWindow() };
        if !c.is_invalid() && unsafe { IsWindowVisible(c) }.as_bool() { return Some((crate::window::pid_of(c), c.0 as isize)) }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_walks_up_and_stops() {
        let t: HashMap<u32, u32> = [(10, 5), (5, 1), (1, 0), (7, 8), (8, 7)].into();
        assert_eq!(chain(&t, 10), vec![10, 5, 1]);
        assert_eq!(chain(&t, 7), vec![7, 8], "a parent loop ends");
        assert_eq!(chain(&t, 99), vec![99], "an unknown pid is still first");
        assert!(chain(&t, 0).is_empty());
    }

    #[test]
    fn stem_drops_folder_and_exe() {
        assert_eq!(stem(r"C:\Program Files\WindowsApps\WindowsTerminal.exe"), "WindowsTerminal");
        assert_eq!(stem("Code.EXE"), "Code");
        assert_eq!(stem("bash"), "bash");
    }

    #[test]
    fn own_process_live() {
        let me = std::process::id();
        let a = ancestors(me);
        assert_eq!(a[0], me);
        assert!(a.len() >= 2, "the test runner has a parent: {a:?}");
        assert_eq!(parent_of(me), Some(a[1]));
        let exe = std::env::current_exe().unwrap();
        assert_eq!(name_of(me).as_deref(), exe.file_stem().and_then(|s| s.to_str()));
        if let Some((p, h)) = window_of_tree(me, false) { assert!(h != 0 && a.contains(&p), "the window runs this tree") }
    }
}
