// Your own outfit: the shapes of an SVG file from the outfits folder, drawn on Pip's head like Electron's drawImage.
// Paths, circles, ellipses, rects, polygons, polylines and lines; fill, stroke and opacity from attributes, `style=""` and
// <style> class selectors (`.a{fill:#fff}`); `transform` (also nested on <g>); gradients as one flat colour.
// The file is untrusted (the user's own, but anything can sit in that folder): size and element count are capped.
use pebble_ui::gfx::{Affine, Canvas};
use pebble_ui::Color;
use std::collections::HashMap;
use windows::core::Result;

const MAX_BYTES: usize = 512 * 1024;
const MAX_SHAPES: usize = 4000;
const MAX_DEPTH: usize = 64;

type Attrs = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq)]
pub struct SvgOutfit {
    /// viewBox: x, y, width, height
    pub view: [f32; 4],
    #[allow(clippy::type_complexity)]
    shapes: Vec<(String, Option<Color>, Option<(Color, f32)>, Affine)>,
}

/// A tag's attributes: (presentation attributes, the `style=""` declarations).
fn attrs(tag: &str) -> (Attrs, Attrs) {
    let (mut out, mut style) = (vec![], vec![]);
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq].split_whitespace().last().unwrap_or("").to_string();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(end) = after[1..].find(q) else { break };
        let value = &after[1..1 + end];
        if name == "style" { style = decls(value) } else { out.push((name, value.into())); }
        rest = &after[end + 2..];
    }
    (out, style)
}

fn decls(s: &str) -> Attrs {
    s.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().into(), v.trim().into())).collect()
}

/// `.a, .b { fill: #fff }` rules of a <style> block: class name -> declarations (later rules win).
fn css_classes(css: &str, out: &mut HashMap<String, Attrs>) {
    for rule in css.split('}') {
        let Some((sel, body)) = rule.split_once('{') else { continue };
        for s in sel.split(',') {
            if let Some(name) = s.trim().strip_prefix('.').filter(|n| n.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')) {
                out.entry(name.into()).or_default().extend(decls(body));
            }
        }
    }
}

fn nums(s: &str) -> Vec<f32> {
    s.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|n| n.parse().ok()).collect()
}

/// `translate(10 5) rotate(30)`: the first listed is outermost, so a point goes through the last one first.
fn transform(s: &str) -> Affine {
    let mut m = Affine::IDENTITY;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let n = nums(args);
        let t = match (name.trim(), n.as_slice()) {
            ("translate", [x]) => Affine::translate(*x, 0.0),
            ("translate", [x, y]) => Affine::translate(*x, *y),
            ("scale", [s]) => Affine::scale(*s, *s),
            ("scale", [x, y]) => Affine::scale(*x, *y),
            ("rotate", [a]) => Affine::rotate(a.to_radians()),
            ("rotate", [a, x, y]) => Affine::translate(*x, *y).then(Affine::rotate(a.to_radians())).then(Affine::translate(-x, -y)),
            ("matrix", [a, b, c, d, e, f]) => Affine { a: *a, b: *b, c: *c, d: *d, e: *e, f: *f },
            _ => continue, // shortcut: skewX/skewY are skipped, add them when an outfit needs them
        };
        m = m.then(t);
    }
    m
}

/// Gradient id -> one colour: the average of its stops.
// shortcut: gradients drawn as one colour, real gradients when someone's outfit needs them
fn gradients(svg: &str) -> HashMap<String, Color> {
    let mut found: HashMap<String, Color> = HashMap::new();
    let (mut id, mut stops): (Option<String>, Vec<Color>) = (None, vec![]);
    let mut close = |id: &mut Option<String>, stops: &mut Vec<Color>| {
        if let (Some(i), false) = (id.take(), stops.is_empty()) {
            let k = stops.len() as f32;
            let avg = |f: fn(&Color) -> f32| stops.iter().map(f).sum::<f32>() / k;
            found.insert(i, Color { r: avg(|c| c.r), g: avg(|c| c.g), b: avg(|c| c.b), a: avg(|c| c.a) });
        }
        stops.clear();
    };
    for part in svg.split('<').skip(1).take(MAX_SHAPES * 2) {
        let Some(end) = part.find('>') else { continue };
        let tag = &part[..end];
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let closing = tag.starts_with('/');
        match name.as_str() {
            "linearGradient" | "radialGradient" if !closing => {
                close(&mut id, &mut stops);
                id = attrs(&tag[name.len()..]).0.into_iter().find(|(k, _)| k == "id").map(|(_, v)| v);
            }
            "linearGradient" | "radialGradient" => close(&mut id, &mut stops),
            "stop" if !closing && id.is_some() => {
                let (a, s) = attrs(&tag[name.len()..]);
                let col = a.iter().chain(s.iter()).rev().find(|(k, _)| k == "stop-color").and_then(|(_, v)| Color::parse(v.trim()));
                stops.push(col.unwrap_or(Color::rgb(0, 0, 0)));
            }
            _ => {}
        }
    }
    close(&mut id, &mut stops);
    found
}

fn paint(v: &str, grads: &HashMap<String, Color>) -> Option<Color> {
    let v = v.trim();
    if let Some(id) = v.strip_prefix("url(") { return grads.get(id.split(')').next()?.trim().trim_matches(['#', '\'', '"'])).copied() }
    let named = |n: &str| Some(match n {
        "white" => (255, 255, 255), "black" => (0, 0, 0), "red" => (255, 0, 0), "green" => (0, 128, 0), "lime" => (0, 255, 0),
        "blue" => (0, 0, 255), "yellow" => (255, 255, 0), "orange" => (255, 165, 0), "purple" => (128, 0, 128), "pink" => (255, 192, 203),
        "gray" | "grey" => (128, 128, 128), "silver" => (192, 192, 192), "gold" => (255, 215, 0), "brown" => (165, 42, 42),
        "cyan" | "aqua" => (0, 255, 255), "magenta" | "fuchsia" => (255, 0, 255), "navy" => (0, 0, 128), "teal" => (0, 128, 128),
        "maroon" => (128, 0, 0), "olive" => (128, 128, 0), "violet" => (238, 130, 238), "indigo" => (75, 0, 130),
        _ => return None,
    });
    let lower = v.to_ascii_lowercase();
    match lower.as_str() {
        "none" | "transparent" => None,
        _ => Some(if let Some(args) = lower.strip_prefix("rgb(").or_else(|| lower.strip_prefix("rgba(")) {
            let n: Vec<f32> = args.trim_end_matches(')').split([',', ' ', '/']).filter(|x| !x.is_empty())
                .map(|x| x.trim_end_matches('%').parse().unwrap_or(0.0)).collect();
            let c = |i: usize| n.get(i).map_or(0, |x| x.clamp(0.0, 255.0) as u8);
            Color::rgb(c(0), c(1), c(2))
        } else if let Some((r, g, b)) = named(&lower) {
            Color::rgb(r, g, b)
        } else {
            Color::parse(v).unwrap_or(Color::rgb(0, 0, 0)) // shortcut: only common CSS names; others draw black
        }),
    }
}

#[cfg(test)]
mod paint_tests {
    #[test]
    fn names_and_rgb() {
        let g = Default::default();
        assert_eq!(super::paint("Red", &g), Some(pebble_ui::Color::rgb(255, 0, 0)));
        assert_eq!(super::paint("rgb(10, 20, 30)", &g), Some(pebble_ui::Color::rgb(10, 20, 30)));
        assert_eq!(super::paint("none", &g), None);
    }
}

impl SvgOutfit {
    /// Reads an SVG file's text; None when it has nothing drawable (or is too big to trust).
    pub fn parse(svg: &str) -> Option<SvgOutfit> {
        if svg.len() > MAX_BYTES { return None }
        let svg = svg.replace("<![CDATA[", "").replace("]]>", "");
        let grads = gradients(&svg);
        let mut classes = HashMap::new();
        let num = |a: &[(String, String)], k: &str| a.iter().rev().find(|(n, _)| n == k).and_then(|(_, v)| v.trim().trim_end_matches("px").parse::<f32>().ok());
        let mut view = None;
        let mut stack: Vec<(Attrs, Affine)> = vec![(vec![], Affine::IDENTITY)];
        let mut shapes = vec![];
        for part in svg.split('<').skip(1) {
            if shapes.len() >= MAX_SHAPES { break }
            let Some(end) = part.find('>') else { continue };
            let tag = &part[..end];
            if let Some(close) = tag.strip_prefix('/') {
                if close.trim() == "g" && stack.len() > 1 { stack.pop(); }
                continue;
            }
            let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if name == "style" { css_classes(&part[end + 1..], &mut classes); continue }
            let (own, style) = attrs(&tag[name.len()..]);
            let (parent, parent_m) = stack.last().cloned().unwrap_or((vec![], Affine::IDENTITY));
            let parent_opacity = num(&parent, "opacity").unwrap_or(1.0);
            let mut a = parent;
            a.retain(|(k, _)| !matches!(k.as_str(), "d" | "x" | "y" | "width" | "height" | "cx" | "cy" | "r" | "rx" | "ry" | "points" | "x1" | "y1" | "x2" | "y2" | "opacity"));
            let m = parent_m.then(own.iter().find(|(k, _)| k == "transform").map_or(Affine::IDENTITY, |(_, v)| transform(v)));
            // CSS order: attributes, then class rules, then style=""
            let class_rules: Attrs = own.iter().find(|(k, _)| k == "class").map(|(_, v)| v.split_whitespace().filter_map(|c| classes.get(c)).flatten().cloned().collect()).unwrap_or_default();
            a.extend(own);
            a.extend(class_rules);
            a.extend(style);
            let g = |k: &str| num(&a, k).unwrap_or(0.0);
            let d = match name.as_str() {
                "svg" => {
                    let vb: Vec<f32> = a.iter().find(|(k, _)| k == "viewBox").map(|(_, v)| nums(v)).unwrap_or_default();
                    view = if vb.len() == 4 { Some([vb[0], vb[1], vb[2], vb[3]]) } else { num(&a, "width").zip(num(&a, "height")).map(|(w, h)| [0.0, 0.0, w, h]) };
                    a.retain(|(k, _)| k != "width" && k != "height");
                    stack.push((a, Affine::IDENTITY));
                    continue;
                }
                "g" => {
                    if !tag.ends_with('/') && stack.len() < MAX_DEPTH {
                        a.push(("opacity".into(), (parent_opacity * num(&a, "opacity").unwrap_or(1.0)).to_string()));
                        stack.push((a, m));
                    }
                    continue
                }
                "path" => a.iter().rev().find(|(k, _)| k == "d").map(|(_, v)| v.clone()).unwrap_or_default(),
                "circle" | "ellipse" => {
                    let (cx, cy) = (g("cx"), g("cy"));
                    let (rx, ry) = if name == "circle" { (g("r"), g("r")) } else { (g("rx"), g("ry")) };
                    format!("M{} {}A{rx} {ry} 0 1 0 {} {}A{rx} {ry} 0 1 0 {} {}Z", cx - rx, cy, cx + rx, cy, cx - rx, cy)
                }
                "rect" => format!("M{} {}h{}v{}h{}Z", g("x"), g("y"), g("width"), g("height"), -g("width")),
                "line" => format!("M{} {}L{} {}", g("x1"), g("y1"), g("x2"), g("y2")),
                "polygon" | "polyline" => {
                    let pts = a.iter().rev().find(|(k, _)| k == "points").map(|(_, v)| v.clone()).unwrap_or_default();
                    format!("M{}{}", pts, if name == "polygon" { "Z" } else { "" })
                }
                _ => continue, // unknown elements (text, image, filter ...) are skipped
            };
            if d.trim().is_empty() { continue }
            let alpha = parent_opacity * num(&a, "opacity").unwrap_or(1.0);
            let get = |k: &str| a.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            let default_fill = if name == "line" || name == "polyline" { None } else { Some(Color::rgb(0, 0, 0)) };
            let fill = get("fill").map_or(default_fill, |v| paint(v, &grads)).map(|c| c.alpha(alpha * num(&a, "fill-opacity").unwrap_or(1.0)));
            let stroke = get("stroke").and_then(|v| paint(v, &grads)).map(|c| (c.alpha(alpha * num(&a, "stroke-opacity").unwrap_or(1.0)), num(&a, "stroke-width").unwrap_or(1.0)));
            shapes.push((d, fill, stroke, m));
        }
        let view = view.filter(|v| v[2] > 0.0 && v[3] > 0.0)?;
        (!shapes.is_empty()).then_some(SvgOutfit { view, shapes })
    }

    /// On the head, a little over the top: as wide as Pip (w*1.05), its height from the picture's shape.
    pub(crate) fn draw(&self, c: &mut Canvas, w: f32, h: f32) -> Result<()> {
        let [vx, vy, vw, vh] = self.view;
        let ow = w * 1.05;
        let (k, oh) = (ow / vw, ow * vh / vw);
        c.with(Affine::translate(-ow / 2.0, -h / 2.0 - oh * 0.75).then(Affine::scale(k, k)).then(Affine::translate(-vx, -vy)), |c| {
            for (d, fill, stroke, m) in &self.shapes {
                let p = pebble_ui::svg::path(c.gfx, d)?;
                c.with(*m, |c| {
                    if let Some(f) = fill { c.fill(&p, *f); }
                    if let Some((s, sw)) = stroke { c.stroke(&p, *s, *sw); }
                });
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_svg_outfit() {
        let o = SvgOutfit::parse(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20"><g fill="#f00" opacity="0.5"><circle cx="5" cy="5" r="4"/><rect x="1" y="1" width="2" height="3" style="fill:none;stroke:#00f;stroke-width:2"/></g><path d="M0 0L4 4"/></svg>"##).unwrap();
        assert_eq!(o.view, [0.0, 0.0, 40.0, 20.0]);
        assert_eq!(o.shapes.len(), 3);
        assert_eq!(o.shapes[0].1, Some(Color::rgb(255, 0, 0).alpha(0.5)));
        assert_eq!(o.shapes[1].1, None);
        assert_eq!(o.shapes[1].2, Some((Color::rgb(0, 0, 255).alpha(0.5), 2.0)));
        assert_eq!(o.shapes[2].1, Some(Color::rgb(0, 0, 0)));
        assert!(SvgOutfit::parse("<svg width='10' height='10'></svg>").is_none());
    }

    #[test]
    fn nested_transforms_multiply() {
        let o = SvgOutfit::parse(r##"<svg viewBox="0 0 10 10"><g transform="translate(10 0)"><g transform="scale(2)"><rect width="1" height="1" transform="translate(1 1)"/></g></g></svg>"##).unwrap();
        let m = o.shapes[0].3; // (0,0) -> +1 -> scale 2 -> (2,2) -> +10 in x
        assert_eq!((m.a, m.d, m.e, m.f), (2.0, 2.0, 12.0, 2.0));
        let r = transform("rotate(90 5 5)");
        assert!((r.e - 10.0).abs() < 1e-4 && r.f.abs() < 1e-4); // (0,0) lands on (10,0)
        assert_eq!(transform("matrix(1 2 3 4 5 6)"), Affine { a: 1.0, b: 2.0, c: 3.0, d: 4.0, e: 5.0, f: 6.0 });
    }

    #[test]
    fn class_styles_beat_attributes() {
        let o = SvgOutfit::parse(r##"<svg viewBox="0 0 10 10"><style>.a{fill:#fff} .b, .c{stroke:#00f;stroke-width:3}</style><rect class="a b" fill="#f00" width="2" height="2"/></svg>"##).unwrap();
        assert_eq!(o.shapes[0].1, Some(Color::rgb(255, 255, 255)));
        assert_eq!(o.shapes[0].2, Some((Color::rgb(0, 0, 255), 3.0)));
    }

    #[test]
    fn gradient_is_one_averaged_colour() {
        let o = SvgOutfit::parse(r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="#000000"/><stop offset="1" style="stop-color:#ffffff"/></linearGradient></defs><circle cx="5" cy="5" r="4" fill="url(#g)"/></svg>"##).unwrap();
        let f = o.shapes[0].1.unwrap();
        assert!((f.r - 0.5).abs() < 0.01 && (f.b - 0.5).abs() < 0.01);
    }

    #[test]
    fn broken_files_do_not_panic() {
        for s in ["", "<", "<svg", "<svg viewBox='0 0", "<svg viewBox='0 0 5 5'><path d=", "<svg viewBox='0 0 5 5'><g><g></svg></g>", "<svg viewBox='0 0 5 5'><rect transform='rotate(' width='1' height='1'/><style>{{{ .a{</style><circle fill='url(#'/>", "\u{0}<\u{1F600}>=\"'"] {
            let _ = SvgOutfit::parse(s);
        }
        assert!(SvgOutfit::parse(&format!("<svg viewBox='0 0 5 5'>{}", " ".repeat(MAX_BYTES))).is_none());
        let many = format!("<svg viewBox='0 0 5 5'>{}</svg>", "<rect width='1' height='1'/>".repeat(MAX_SHAPES + 500));
        assert_eq!(SvgOutfit::parse(&many).map(|o| o.shapes.len()), Some(MAX_SHAPES));
    }
}
