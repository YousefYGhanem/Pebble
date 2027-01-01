// Markdown for Pip's answers and agents' plans (md.ts): headings, nested lists, code blocks, inline code, bold and
// italics. Parsed into blocks of styled runs the island lays out itself, so agent text can never become markup.
use pebble_core::theme::Color;
use pebble_ui::gfx::{Canvas, Font, Gfx, Span, Text};
use windows::core::Result;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Para,
    /// 1 (largest) to 6
    Heading(u8),
    /// a list item: its indent level (0, 1, …) and marker ("•", "1.")
    Item(u8, String),
    Code,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block { pub kind: Kind, pub runs: Vec<(String, Span)> }

/// `code`, **bold** and *italic* runs of one line.
pub fn inline(s: &str) -> Vec<(String, Span)> {
    let mut out: Vec<(String, Span)> = Vec::new();
    let push = |out: &mut Vec<(String, Span)>, t: &str, span: Span| {
        if t.is_empty() { return }
        match out.last_mut() { Some((last, s)) if *s == span => last.push_str(t), _ => out.push((t.into(), span)) }
    };
    let mut rest = s;
    while !rest.is_empty() {
        // the earliest opening that has its closing
        let found = [("`", "`", Span::Code), ("**", "**", Span::Bold), ("*", "*", Span::Italic)].into_iter().filter_map(|(open, close, span)| {
            let i = rest.find(open)?;
            let body = &rest[i + open.len()..];
            let j = body.find(close)?;
            let inner = &body[..j];
            // *italic* needs a word right after the star; ** inside a bold is not an italic
            let ok = !inner.is_empty() && (span != Span::Italic || !inner.starts_with(char::is_whitespace) && !inner.contains('*') && !body.starts_with('*'));
            ok.then_some((i, open.len(), j, close.len(), span))
        }).min_by_key(|f| (f.0, std::cmp::Reverse(f.1)));
        let Some((i, ol, j, cl, span)) = found else { push(&mut out, rest, Span::Plain); break };
        push(&mut out, &rest[..i], Span::Plain);
        push(&mut out, &rest[i + ol..i + ol + j], span);
        rest = &rest[i + ol + j + cl..];
    }
    out
}

pub fn parse(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut code: Option<Vec<&str>> = None;
    // open lists' indents (spaces), innermost last
    let mut lists: Vec<usize> = Vec::new();
    let mut numbers: Vec<u32> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            match code.take() {
                Some(lines) => out.push(Block { kind: Kind::Code, runs: vec![(lines.join("\n"), Span::Code)] }),
                None => { lists.clear(); code = Some(Vec::new()) }
            }
            continue
        }
        if let Some(c) = code.as_mut() { c.push(line); continue }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if indent == 0 && (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            lists.clear();
            out.push(Block { kind: Kind::Heading(hashes as u8), runs: inline(trimmed[hashes..].trim()) });
            continue
        }
        let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
        let marker = if trimmed.starts_with("- ") || trimmed.starts_with("* ") { Some((None, 2)) }
            else if digits > 0 && (trimmed[digits..].starts_with(". ") || trimmed[digits..].starts_with(") ")) { Some((trimmed[..digits].parse::<u32>().ok(), digits + 2)) }
            else { None };
        if let Some((number, len)) = marker {
            while lists.last().is_some_and(|l| *l > indent) { lists.pop(); numbers.pop(); }
            if lists.last() != Some(&indent) { lists.push(indent); numbers.push(0); }
            let level = lists.len() as u8 - 1;
            let n = numbers.last_mut().expect("pushed above");
            *n += 1;
            let mark = match number { Some(_) => format!("{n}."), None => "•".into() };
            out.push(Block { kind: Kind::Item(level, mark), runs: inline(trimmed[len..].trim()) });
        } else if trimmed.is_empty() {
            lists.clear(); numbers.clear();
        } else {
            lists.clear(); numbers.clear();
            out.push(Block { kind: Kind::Para, runs: inline(trimmed) });
        }
    }
    if let Some(lines) = code { out.push(Block { kind: Kind::Code, runs: vec![(lines.join("\n"), Span::Code)] }) }
    out
}

/// A piece of laid-out Markdown, at (x, y) inside its block.
/// `words`: where its words are (UTF-16 position, length), none for code and list markers.
pub struct Part { pub x: f32, pub y: f32, pub text: Text, pub code: bool, pub words: Vec<(u32, u32)> }

/// Markdown laid out `w` wide in `font`: its pieces and its size.
/// `rtl`: it is read right to left.
pub struct Laid { pub parts: Vec<Part>, pub w: f32, pub h: f32, rtl: bool }

pub fn lay(gfx: &Gfx, font: &Font, text: &str, w: f32) -> Result<Laid> {
    let blocks = parse(text);
    let n = blocks.len();
    let (mut parts, mut y, mut width) = (Vec::new(), 0.0f32, 0.0f32);
    for (i, b) in blocks.into_iter().enumerate() {
        let (f, indent) = match &b.kind {
            Kind::Heading(l) => (Font { size: font.size * if *l <= 2 { 1.12 } else { 1.04 }, weight: 600, ..font.clone() }, 0.0),
            Kind::Item(level, _) => (font.clone(), 16.0 + *level as f32 * 14.0),
            Kind::Para | Kind::Code => (font.clone(), 0.0),
        };
        let code = b.kind == Kind::Code;
        if let Kind::Item(_, mark) = &b.kind {
            let mt = gfx.text(mark, font, 30.0)?;
            parts.push(Part { x: indent - mt.width - 5.0, y, text: mt, code: false, words: vec![] });
        }
        let (dx, pad) = if code { (8.0, 6.0) } else { (indent, 0.0) };
        let tt = gfx.rich(&b.runs, &f.wrapped(), w - dx - pad - if code { 8.0 } else { 0.0 })?;
        width = width.max(tt.width + dx + if code { 8.0 } else { 0.0 });
        let h = tt.height + 2.0 * pad;
        let words = if code { vec![] } else { word_places(&b.runs.iter().map(|r| r.0.as_str()).collect::<String>()) };
        parts.push(Part { x: dx, y: y + pad, text: tt, code, words });
        y += h + if i + 1 < n { if matches!(b.kind, Kind::Item(..)) { 2.0 } else { 6.0 } } else { 0.0 };
    }
    Ok(Laid { parts, w: width, h: y, rtl: pebble_ui::gfx::reads_rtl(text) })
}

fn word_places(s: &str) -> Vec<(u32, u32)> {
    let mut at = 0;
    s.split(' ').filter_map(|w| { let (from, n) = (at, w.encode_utf16().count() as u32); at += n + 1; (n > 0).then_some((from, n)) }).collect()
}

/// Draws laid-out Markdown at (x, y); code blocks get `code_bg` behind them. `landed`: how far each word has faded in
/// (the ones past its end are there already).
pub fn draw(c: &mut Canvas, l: &Laid, x: f32, y: f32, color: Color, code_bg: Color, landed: &[f32]) -> Result<()> {
    // an answer in English on an Arabic page has its list marks on the left, and the other way around
    if l.rtl == c.turned() { return parts(c, l, x, y, color, code_bg, landed) }
    c.turn(x, l.w);
    let r = parts(c, l, x, y, color, code_bg, landed);
    c.turn(x, l.w);
    r
}

fn parts(c: &mut Canvas, l: &Laid, x: f32, y: f32, color: Color, code_bg: Color, landed: &[f32]) -> Result<()> {
    let mut landed = landed.iter();
    for p in &l.parts {
        if p.code {
            let bg = c.gfx.rrect(x, y + p.y - 6.0, p.text.width + 16.0, p.text.height + 12.0, 8.0, 8.0)?;
            c.fill(&bg, code_bg);
        }
        let faint: Vec<(u32, u32, f32)> = p.words.iter().zip(landed.by_ref().chain(std::iter::repeat(&1.0))).filter(|(_, a)| **a < 1.0).map(|((at, n), a)| (*at, *n, *a)).collect();
        c.text_faint(&p.text, x + p.x, y + p.y, color, &faint)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(s: &str) -> (String, Span) { (s.into(), Span::Plain) }

    #[test]
    fn inline_styles() {
        assert_eq!(inline("run `cargo test` **now** or *later*"), vec![
            plain("run "), ("cargo test".into(), Span::Code), plain(" "), ("now".into(), Span::Bold), plain(" or "), ("later".into(), Span::Italic),
        ]);
        assert_eq!(inline("2 * 3 * 4"), vec![plain("2 * 3 * 4")], "a lone star is just a star");
        assert_eq!(inline("`a*b*c`"), vec![("a*b*c".into(), Span::Code)], "nothing is styled inside code");
        assert_eq!(inline("**unclosed"), vec![plain("**unclosed")]);
    }

    #[test]
    fn blocks() {
        let b = parse("# Plan\n\nFirst do this:\n1. read\n2. edit\n   - the test\n- last\n```\nlet x = 1;\n```");
        assert_eq!(b[0], Block { kind: Kind::Heading(1), runs: vec![plain("Plan")] });
        assert_eq!(b[1], Block { kind: Kind::Para, runs: vec![plain("First do this:")] });
        assert_eq!(b[2].kind, Kind::Item(0, "1.".into()));
        assert_eq!(b[3].kind, Kind::Item(0, "2.".into()));
        assert_eq!(b[4].kind, Kind::Item(1, "•".into()));
        assert_eq!(b[5].kind, Kind::Item(0, "•".into()));
        assert_eq!(b[6], Block { kind: Kind::Code, runs: vec![("let x = 1;".into(), Span::Code)] });
    }

    #[test]
    fn words_know_their_place() { assert_eq!(word_places("né  𝄞a b"), [(0, 2), (4, 3), (8, 1)]); }

    #[test]
    fn an_unclosed_code_block_still_shows() {
        assert_eq!(parse("```\nhalf").last().unwrap().kind, Kind::Code);
    }
}
