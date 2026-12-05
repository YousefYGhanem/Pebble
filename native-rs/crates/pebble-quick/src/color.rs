//! Colours: #hex, rgb(), hsl() shown in the other two forms.
use crate::{Answer, re};

/// JS Math.round
fn round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

fn to_hsl(r: u32, g: u32, b: u32) -> (i64, i64, i64) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2.0, max - min);
    if d == 0.0 { return (0, 0, round(l * 100.0)) }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r { ((g - b) / d) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (round((h * 60.0 + 360.0) % 360.0), round(s * 100.0), round(l * 100.0))
}

fn from_hsl(h: f64, s: f64, l: f64) -> [u32; 3] {
    let (s, l) = (s / 100.0, l / 100.0);
    let a = s * l.min(1.0 - l);
    let k = |n: f64| (n + h / 30.0) % 12.0;
    let f = |n: f64| round(255.0 * (l - a * (-1.0_f64).max((k(n) - 3.0).min(9.0 - k(n)).min(1.0)))) as u32;
    [f(0.0), f(8.0), f(4.0)]
}

pub(crate) fn color(s: &str) -> Option<Answer> {
    let t = s.trim().to_lowercase();
    let n = |x: &str| x.parse::<f64>().unwrap_or(0.0);
    let (rgb, from_hex): ([u32; 3], bool) = if let Some(m) = re!(r"^#?([0-9a-f]{3}|[0-9a-f]{6})$").captures(&t).filter(|m| t.starts_with('#') || m[1].contains(|c: char| c.is_ascii_lowercase())) {
        // "123" alone is a number, not a colour
        let h: String = if m[1].len() == 3 { m[1].chars().flat_map(|c| [c, c]).collect() } else { m[1].into() };
        ([0, 2, 4].map(|i| u32::from_str_radix(&h[i..i + 2], 16).unwrap_or(0)), true)
    } else if let Some(m) = re!(r"^rgba?\(\s*([0-9]{1,3})[\s,]+([0-9]{1,3})[\s,]+([0-9]{1,3})").captures(&t) {
        ([1, 2, 3].map(|i| n(&m[i]) as u32), false)
    } else {
        let m = re!(r"^hsla?\(\s*([0-9]{1,3})(?:deg)?[\s,]+([0-9]{1,3})%?[\s,]+([0-9]{1,3})%?").captures(&t)?;
        (from_hsl(n(&m[1]), n(&m[2]), n(&m[3])), false)
    };
    if rgb.iter().any(|v| *v > 255) { return None }
    let hex = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
    let (hh, ss, ll) = to_hsl(rgb[0], rgb[1], rgb[2]);
    let rgb_text = format!("rgb({}, {}, {})", rgb[0], rgb[1], rgb[2]);
    let hsl_text = format!("hsl({hh}, {ss}%, {ll}%)");
    let main = if from_hex { rgb_text.clone() } else { hex.clone() };
    let sub = [&hex, &rgb_text, &hsl_text].into_iter().filter(|v| **v != main).cloned().collect::<Vec<_>>().join(" · ");
    Some(Answer::Color { text: main, sub, color: hex })
}
