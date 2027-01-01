// `pebble notify` and `pebble ask` for the Microsoft Store version, in any terminal (an alias in installer/AppxManifest.xml).
// A console program, so the terminal waits for its answer; the GitHub version has pebble.cmd instead.
fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version") { println!("{}", env!("CARGO_PKG_VERSION")); return }
    if !matches!(args.first().map(String::as_str), Some("notify" | "ask" | "mcp")) { args = vec!["cli".into()]; } // how to use it
    std::process::exit(pebble_hub::cli::run(&args).unwrap_or(64));
}
