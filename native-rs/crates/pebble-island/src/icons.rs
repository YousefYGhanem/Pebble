// Line icons on a 24×24 grid (app/renderer/island/Icon.svelte), stroked round in one colour.
use pebble_ui::gfx::{Affine, Canvas};
use pebble_ui::Color;
use windows::core::Result;

/// (name, SVG path data)
pub const PATHS: &[(&str, &str)] = &[
    ("read", "M6 3h9l4 4v14H6z M14 3v5h5 M9 13h7 M9 17h5"),
    ("edit", "M4 20h4L19 9l-4-4L4 16z M13 7l4 4"),
    ("run", "M4 6l6 6-6 6 M12 18h8"),
    ("search", "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.5 15.5L20 20"),
    ("web", "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M3 12h18 M12 3c3 3 3 15 0 18 M12 3c-3 3-3 15 0 18"),
    ("task", "M6 4v16 M6 8h8a4 4 0 0 1 4 4v1 M18 13l-3 3 M18 13l3 3"),
    ("other", "M12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4z"),
    ("jump", "M14 4h6v6 M20 4l-9 9 M18 14v6H4V6h6"),
    ("history", "M3 12a9 9 0 1 0 3-6.7 M3 4v4h4 M12 7v5l3 2"),
    ("check", "M5 12l5 5 9-10"),
    ("close", "M6 6l12 12 M18 6L6 18"),
    ("merge", "M7 8a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z M7 21a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z M17 14.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z M7 8v8 M7 8c0 3 3 4 7.5 4"),
    ("cup", "M5 9h11v6a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4z M16 10h1.5a2.5 2.5 0 0 1 0 5H16 M8.5 3v2.5 M12.5 3v2.5"),
    ("home", "M4 11l8-7 8 7 M6 9.5V20h12V9.5"),
    ("agents", "M12 3l1.8 4.6L18.5 9l-4.7 1.4L12 15l-1.8-4.6L5.5 9l4.7-1.4z M18 15l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z"),
    ("music", "M9 18V5l11-2v13 M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0z M20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"),
    ("files", "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
    ("clipboard", "M9 4h6v3H9z M9 5H6v16h12V5h-3 M9 12h6 M9 16h4"),
    ("notes", "M4 4h16v11l-5 5H4z M15 20v-5h5 M8 9h8 M8 13h4"),
    ("focus", "M12 8v5l3 2 M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M10 1h4"),
    ("play", "M7 4l13 8-13 8z"),
    ("pause", "M7 4h3v16H7z M14 4h3v16h-3z"),
    ("stop", "M6 6h12v12H6z"),
    ("pin", "M9 3h6l-1 6 3 3H7l3-3z M12 12v9"),
    ("micoff", "M9 4a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M5 11a7 7 0 0 0 14 0 M12 18v3 M3 3l18 18"),
    ("keyboard", "M3 6h18v12H3z M7 10h.01 M11 10h.01 M15 10h.01 M7 14h10"),
    ("battery", "M3 8h15v8H3z M20 11v2 M6 11h6"),
    ("mouse", "M12 3a6 6 0 0 0-6 6v6a6 6 0 0 0 12 0V9a6 6 0 0 0-6-6z M12 7v4"),
    ("headset", "M4 15v-3a8 8 0 0 1 16 0v3 M4 15h3v5H4z M17 15h3v5h-3z"),
    ("gamepad", "M7 7.5h10a4 4 0 0 1 3.9 4.8l-.8 4a2.2 2.2 0 0 1-3.8 1L14.5 15h-5l-1.8 2.3a2.2 2.2 0 0 1-3.8-1l-.8-4A4 4 0 0 1 7 7.5z M8 10.5v3 M6.5 12h3 M15.5 11h.01 M17.5 13h.01"),
    ("mute", "M4 9h4l5-4v14l-5-4H4z M16 9l6 6 M22 9l-6 6"),
    ("water", "M12 3s6 7 6 11a6 6 0 0 1-12 0c0-4 6-11 6-11z"),
    ("moon", "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"),
    ("stand", "M12 5a2 2 0 1 0 0-4 2 2 0 0 0 0 4z M12 7v7 M8 10l4-3 4 3 M10 21l2-7 2 7"),
    ("download", "M12 4v11 M7 10l5 5 5-5 M5 20h14"),
    ("next", "M5 4l11 8-11 8z M19 4v16"),
    ("previous", "M19 4L8 12l11 8z M5 4v16"),
    ("wifi", "M2 9a15 15 0 0 1 20 0 M5 12.5a10 10 0 0 1 14 0 M8.5 16a5 5 0 0 1 7 0 M12 19.5h.01"),
    ("bluetooth", "M7 7l10 10-5 4V3l5 4L7 17"),
    ("phone", "M7 2h10v20H7z M11 18h2"),
    ("trash", "M4 7h16 M9 7V4h6v3 M6 7l1 14h10l1-14"),
    ("settings", "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M10.3 3h3.4l.5 2.4 1.7.7 2-1.4 2.4 2.4-1.4 2 .7 1.7 2.4.5v3.4l-2.4.5-.7 1.7 1.4 2-2.4 2.4-2-1.4-1.7.7-.5 2.4h-3.4l-.5-2.4-1.7-.7-2 1.4-2.4-2.4 1.4-2-.7-1.7L3 13.7v-3.4l2.4-.5.7-1.7-1.4-2 2.4-2.4 2 1.4 1.7-.7z"),
    ("eye", "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z"),
    ("mic", "M9 4a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M5 11a7 7 0 0 0 14 0 M12 18v3"),
    ("speaker", "M4 9h4l5-4v14l-5-4H4z M16 9a4 4 0 0 1 0 6 M19 6a8 8 0 0 1 0 12"),
    ("chat", "M4 5h16v11H9l-5 4z"),
    ("send", "M4 12l16-8-6 16-2-7z"),
    ("copy", "M8 8h12v12H8z M16 8V4H4v12h4"),
    ("plus", "M12 5v14 M5 12h14"),
    ("volume", "M4 9h4l5-4v14l-5-4H4z M16 9a4 4 0 0 1 0 6 M19 6a8 8 0 0 1 0 12"),
    ("folder", "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M3 10h18"),
    ("snip", "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M8.1 7.9L20 20 M8.1 16.1L20 4"),
    ("island", "M3 4h18v13H3z M9 8h6 M9 21h6"),
    ("pip", "M8 7h8a5 5 0 0 1 5 5v1a5 5 0 0 1-5 5H8a5 5 0 0 1-5-5v-1a5 5 0 0 1 5-5z M9 12v1 M15 12v1 M12 7V4"),
    ("plug", "M9 3v5 M15 3v5 M6 8h12v3a6 6 0 0 1-12 0z M12 17v4"),
    ("grid", "M4 4h7v7H4z M13 4h7v7h-7z M4 13h7v7H4z M13 13h7v7h-7z"),
];

/// Draws icon `name` (a box of `size` app px, top-left at x, y); an unknown name draws nothing.
pub fn draw(c: &mut Canvas, name: &str, x: f32, y: f32, size: f32, color: Color) -> Result<()> {
    let Some((_, d)) = PATHS.iter().find(|(n, _)| *n == name) else { return Ok(()) };
    let path = pebble_ui::svg::path(c.gfx, d)?;
    let k = size / 24.0;
    c.upright(x, size, |c| c.with(Affine::translate(x, y).then(Affine::scale(k, k)), |c| c.stroke_round(&path, color, 2.0)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_page_and_step_has_an_icon() {
        for n in ["read", "edit", "run", "search", "web", "task", "other", "jump", "history", "agents", "home", "focus", "check", "close", "merge", "cup"] {
            assert!(super::PATHS.iter().any(|(k, _)| *k == n), "{n}");
        }
    }
}
