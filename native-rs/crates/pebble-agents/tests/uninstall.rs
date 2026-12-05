// remove_all against a temporary home only (USERPROFILE and CODEX_HOME point into it; this file is its own process).
use pebble_agents::{Install, claude, codex, remove_all};
use std::path::PathBuf;

#[test]
fn uninstall_takes_native_out_of_every_agent_and_leaves_the_rest() {
    let d = tempfile::tempdir().unwrap();
    // SAFETY: the only test in this process
    unsafe { std::env::set_var("USERPROFILE", d.path()); std::env::set_var("CODEX_HOME", d.path().join(".codex")); }
    assert!(remove_all().is_empty());
    assert!(std::fs::read_dir(d.path()).unwrap().next().is_none(), "nothing installed: nothing created");

    let o = Install { port: 47911, token: "a".repeat(48), exe: PathBuf::from(r"C:\Pebble Native\PebbleNative.exe") };
    let (cf, xf) = (claude::settings_file(), codex::hooks_file());
    std::fs::create_dir_all(cf.parent().unwrap()).unwrap();
    std::fs::write(&cf, r#"{"model":"opus"}"#).unwrap();
    claude::install(&o, &cf).unwrap();
    codex::install(o.port, &o.token, &xf).unwrap();
    assert!(claude::installed(&o, &cf) && codex::installed(o.port, &o.token, &xf));

    assert!(remove_all().is_empty());
    assert!(!claude::installed(&o, &cf) && !codex::installed(o.port, &o.token, &xf));
    assert!(std::fs::read_to_string(&cf).unwrap().contains("opus"), "your own settings stay");
}
