// Theme files (themes/*.json, the same files Electron Pebble uses): colours, the corner radius, the font and its size.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub tokens: Tokens,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub background: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    #[serde(default = "white")]
    pub on_accent: String,
    #[serde(default = "pip_body")]
    pub pip_body: String,
    #[serde(default = "pip_visor")]
    pub pip_visor: String,
    pub ready: String,
    pub running: String,
    pub done: String,
    pub error: String,
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface3: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_text: Option<String>,
    pub radius: f32,
    pub font: String,
    pub font_size: f32,
    /// how strong Pip's light is in the island, 0 to 1
    #[serde(default = "full")]
    pub light: f32,
}

fn full() -> f32 { 1.0 }

fn white() -> String { "#ffffff".into() }
fn pip_body() -> String { "#ece9f6".into() }
fn pip_visor() -> String { "#15151c".into() }

/// The built-in themes, by id, from the repo's themes folder.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("default", include_str!("../../../../themes/default.json")),
    ("black", include_str!("../../../../themes/black.json")),
    ("graphite", include_str!("../../../../themes/graphite.json")),
    ("midnight", include_str!("../../../../themes/midnight.json")),
    ("mist", include_str!("../../../../themes/mist.json")),
    ("high-contrast", include_str!("../../../../themes/high-contrast.json")),
];

pub fn built_in(id: &str) -> Option<Theme> {
    BUILT_IN.iter().find(|(i, _)| *i == id).map(|(_, json)| serde_json::from_str(json).expect("built-in themes are valid"))
}

/// An RGBA colour, 0–1 per channel (straight alpha).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self { Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 } }
    pub fn alpha(self, a: f32) -> Self { Color { a: self.a * a, ..self } }
    /// `t` of the way from self to other
    pub fn mix(self, other: Color, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Color { r: l(self.r, other.r), g: l(self.g, other.g), b: l(self.b, other.b), a: l(self.a, other.a) }
    }

    /// "#rgb", "#rrggbb" or "#rrggbbaa"; anything else (a CSS name, rgb()) is None.
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().strip_prefix('#')?;
        let n = |i: usize, len: usize| u8::from_str_radix(h.get(i..i + len)?, 16).ok().map(|v| if len == 1 { v * 17 } else { v });
        let (r, g, b, a) = match h.len() {
            3 => (n(0, 1)?, n(1, 1)?, n(2, 1)?, 255),
            6 => (n(0, 2)?, n(2, 2)?, n(4, 2)?, 255),
            8 => (n(0, 2)?, n(2, 2)?, n(4, 2)?, n(6, 2)?),
            _ => return None,
        };
        Some(Color::rgb(r, g, b).alpha(a as f32 / 255.0))
    }
}

impl Tokens {
    /// A token's colour, or magenta when the theme has something unreadable (easy to spot, never a crash).
    pub fn color(&self, value: &str) -> Color { Color::parse(value).unwrap_or(Color::rgb(255, 0, 255)) }

    /// The first family of the CSS font list ("'Segoe UI Variable', 'Segoe UI', sans-serif" → "Segoe UI Variable").
    pub fn font_family(&self) -> String {
        self.font.split(',').next().unwrap_or("Segoe UI").trim().trim_matches(['\'', '"']).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_reads() {
        for (id, _) in BUILT_IN {
            let t = built_in(id).unwrap();
            assert!(Color::parse(&t.tokens.background).is_some(), "{id}");
            assert!(Color::parse(&t.tokens.pip_body).is_some(), "{id}");
        }
        assert_eq!(["default", "mist", "high-contrast"].map(|id| built_in(id).unwrap().tokens.light), [1.0, 0.55, 0.0]);
        assert_eq!(built_in("graphite").unwrap().tokens.pip_body, "#d9d6e4");
        assert_eq!(built_in("default").unwrap().tokens.font_family(), "Segoe UI Variable");
    }

    #[test]
    fn colours() {
        assert_eq!(Color::parse("#fff"), Some(Color::rgb(255, 255, 255)));
        assert_eq!(Color::parse("#7c5cff"), Some(Color::rgb(0x7c, 0x5c, 0xff)));
        assert!((Color::parse("#00000080").unwrap().a - 0.502).abs() < 0.01);
        assert_eq!(Color::parse("red"), None);
    }
}
