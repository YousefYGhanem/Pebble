// SVG path data ("M6 3h9l4 4v14H6z…") as a path: the island's line icons and marks are kept as the Electron app's SVG
// strings, so they stay the same drawings. Commands: M L H V C S Q T A Z, absolute and relative.
use crate::gfx::{Gfx, Path};
use windows::core::Result;

fn numbers(s: &str) -> Vec<f32> {
    // "1.5.5" is 1.5 and .5; "-1-2" is -1 and -2; arc flags may touch ("0 011 1"): the parser below reads them one digit
    let mut out = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' {
            let start = i;
            let mut dot = c == '.';
            i += 1;
            while i < b.len() {
                let d = b[i] as char;
                if d.is_ascii_digit() { i += 1; }
                else if d == '.' && !dot { dot = true; i += 1; }
                else if (d == 'e' || d == 'E') && i + 1 < b.len() { i += 1; if b[i] == b'-' || b[i] == b'+' { i += 1; } }
                else { break }
            }
            out.push(s[start..i].parse().unwrap_or(0.0));
        } else { i += 1; }
    }
    out
}

/// The commands of a path: (letter, the text of its numbers).
fn commands(d: &str) -> Vec<(char, &str)> {
    let mut out = vec![];
    let mut start = None;
    for (i, c) in d.char_indices() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            if let Some((j, k)) = start { out.push((k, &d[j..i])); }
            start = Some((i + 1, c));
        }
    }
    if let Some((j, k)) = start { out.push((k, &d[j..])); }
    out
}

/// Arc flags may be written without spaces ("a1 1 0 011 1"): split them out of the numbers as single digits.
fn arc_args(raw: &str) -> Vec<f32> {
    let mut out = vec![];
    let mut rest = raw.trim_start_matches([' ', ',']);
    while !rest.is_empty() {
        for k in 0..7 {
            rest = rest.trim_start_matches([' ', ',']);
            if rest.is_empty() { break }
            if k == 3 || k == 4 {
                out.push(if rest.starts_with('1') { 1.0 } else { 0.0 });
                rest = &rest[1..];
            } else {
                let n = numbers(rest).first().copied().unwrap_or(0.0);
                let len = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e')).unwrap_or(rest.len());
                // a second "." or "-" starts the next number
                let mut end = 1.min(len);
                let bytes = rest.as_bytes();
                let mut dot = bytes[0] == b'.';
                while end < len { let c = bytes[end]; if c == b'-' || c == b'+' || (c == b'.' && dot) { break } else if c == b'.' { dot = true; } end += 1; }
                out.push(n);
                rest = &rest[end.max(1)..];
            }
        }
    }
    out
}

/// Builds the path at 1 unit = 1 app px (scale it with the canvas transform).
pub fn path(gfx: &Gfx, d: &str) -> Result<Path> {
    let mut p = gfx.path()?;
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut last_ctrl: Option<(char, f32, f32)> = None; // for S and T
    for (cmd, raw) in commands(d) {
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let up = cmd.to_ascii_uppercase();
        let nums = if up == 'A' { arc_args(raw) } else { numbers(raw) };
        match up {
            'M' => for (j, c) in nums.as_chunks::<2>().0.iter().enumerate() {
                let (nx, ny) = if rel && j > 0 { (x + c[0], y + c[1]) } else { (ox + c[0], oy + c[1]) };
                if j == 0 { p.move_to(nx, ny); sx = nx; sy = ny; } else { p.line_to(nx, ny); }
                (x, y) = (nx, ny);
            },
            'L' => for c in nums.as_chunks::<2>().0 { let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) }; (x, y) = (bx + c[0], by + c[1]); p.line_to(x, y); },
            'H' => for &n in &nums { x = if rel { x + n } else { n }; p.line_to(x, y); },
            'V' => for &n in &nums { y = if rel { y + n } else { n }; p.line_to(x, y); },
            'C' => for c in nums.as_chunks::<6>().0 {
                let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                p.cubic_to(bx + c[0], by + c[1], bx + c[2], by + c[3], bx + c[4], by + c[5]);
                last_ctrl = Some(('C', bx + c[2], by + c[3]));
                (x, y) = (bx + c[4], by + c[5]);
            },
            'S' => for c in nums.as_chunks::<4>().0 {
                let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                let (c1x, c1y) = match last_ctrl { Some(('C', lx, ly)) => (2.0 * x - lx, 2.0 * y - ly), _ => (x, y) };
                p.cubic_to(c1x, c1y, bx + c[0], by + c[1], bx + c[2], by + c[3]);
                last_ctrl = Some(('C', bx + c[0], by + c[1]));
                (x, y) = (bx + c[2], by + c[3]);
            },
            'Q' => for c in nums.as_chunks::<4>().0 {
                let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                p.quad_to(bx + c[0], by + c[1], bx + c[2], by + c[3]);
                last_ctrl = Some(('Q', bx + c[0], by + c[1]));
                (x, y) = (bx + c[2], by + c[3]);
            },
            'T' => for c in nums.as_chunks::<2>().0 {
                let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                let (qx, qy) = match last_ctrl { Some(('Q', lx, ly)) => (2.0 * x - lx, 2.0 * y - ly), _ => (x, y) };
                p.quad_to(qx, qy, bx + c[0], by + c[1]);
                last_ctrl = Some(('Q', qx, qy));
                (x, y) = (bx + c[0], by + c[1]);
            },
            'A' => for c in nums.as_chunks::<7>().0 {
                let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                let (nx, ny) = (bx + c[5], by + c[6]);
                if c[0] == 0.0 || c[1] == 0.0 { p.line_to(nx, ny) } else { p.arc_to(c[0].abs(), c[1].abs(), c[2], c[3] != 0.0, c[4] != 0.0, nx, ny) }
                (x, y) = (nx, ny);
            },
            'Z' => { p.close(); (x, y) = (sx, sy); }
            _ => {}
        }
        if !matches!(up, 'C' | 'S' | 'Q' | 'T') { last_ctrl = None; }
    }
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_split_the_way_svg_does() {
        assert_eq!(numbers("1.5.5-2,3e1"), vec![1.5, 0.5, -2.0, 30.0]);
        assert_eq!(commands("M6 3h9l4 4v14H6z"), vec![('M', "6 3"), ('h', "9"), ('l', "4 4"), ('v', "14"), ('H', "6"), ('z', "")]);
        assert_eq!(arc_args("9 9 0 1 0 0 18"), vec![9.0, 9.0, 0.0, 1.0, 0.0, 0.0, 18.0]);
        assert_eq!(arc_args("1 1 0 011 1"), vec![1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(arc_args("2.2 2.2 0 0 1-3.8 1"), vec![2.2, 2.2, 0.0, 0.0, 1.0, -3.8, 1.0]);
    }
}
