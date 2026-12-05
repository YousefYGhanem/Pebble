// Renders every section to PNG: cargo run -p pebble-settings --example shots -- <dir>
use pebble_settings::{Kind, Tab, View, shot, shot_tour};
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut v = View { version: "0.5.0".into(), ..View::default() };
    v.themes = pebble_core::theme::BUILT_IN.iter().map(|(id, _)| (id.to_string(), pebble_core::theme::built_in(id).unwrap().name)).collect();
    v.agents = vec![pebble_settings::Agent { id: "claude".into(), name: "Claude Code".into(), connected: true, available: true }];
    v.terminals = vec![("powershell".into(), true), ("pwsh".into(), false)];
    v.pip.done = 12;
    v.pip.wearable = vec!["glasses".into(), "santa".into()];
    for tab in Tab::ALL { shot(v.clone(), tab, 960.0, 1400.0, 1.0, "", &["fold:sizes", "fold:colors"], &dir.join(format!("{}.png", tab.key()))).unwrap(); }
    shot(v.clone(), Tab::General, 960.0, 720.0, 1.0, "lyrics", &[], &dir.join("search.png")).unwrap();
    for step in 0..pebble_settings::tour::STEPS { shot_tour(v.clone(), Kind::Welcome, step, 580.0, 620.0, 1.0, &dir.join(format!("welcome-{step}.png"))).unwrap(); }
    shot_tour(v.clone(), Kind::Gallery, 0, 900.0, 1400.0, 1.0, &dir.join("gallery.png")).unwrap();
}
