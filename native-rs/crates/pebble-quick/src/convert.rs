//! The calculator, unit conversion and currency conversion.
use crate::{Answer, Ctx, Kind, fmt, re};

// ---------- calculator: + - * / ^ %, brackets, sqrt sin cos tan log ln abs round, pi e, "15% of 80" ----------

type R = Result<f64, ()>;

struct Parser<'a> { s: &'a str, i: usize, depth: u32 }

impl Parser<'_> {
    fn eat(&mut self, ch: u8) -> bool {
        let hit = self.s.as_bytes().get(self.i) == Some(&ch);
        if hit { self.i += 1 }
        hit
    }

    fn primary(&mut self) -> R {
        self.depth += 1;
        let r = if self.depth > 256 { Err(()) } else { self.primary_inner() };
        self.depth -= 1;
        r
    }

    fn primary_inner(&mut self) -> R {
        if self.eat(b'(') {
            let v = self.sum()?;
            return if self.eat(b')') { Ok(v) } else { Err(()) };
        }
        if self.eat(b'-') { return self.factor().map(|v| -v) }
        if self.eat(b'+') { return self.factor() }
        let rest = &self.s[self.i..];
        if let Some(m) = re!(r"^[0-9]*\.?[0-9]+(?:e[+-]?[0-9]+)?").find(rest) {
            self.i += m.end();
            return m.as_str().parse().map_err(|_| ());
        }
        let word = re!(r"^[a-z]+").find(rest).ok_or(())?.as_str();
        self.i += word.len();
        match word {
            "pi" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            _ => {}
        }
        let f: fn(f64) -> f64 = match word {
            "sqrt" => f64::sqrt, "sin" => f64::sin, "cos" => f64::cos, "tan" => f64::tan, "log" => f64::log10, "ln" => f64::ln,
            "abs" => f64::abs, "round" => |x| (x + 0.5).floor(), "floor" => f64::floor, "ceil" => f64::ceil,
            _ => return Err(()),
        };
        if self.s.as_bytes().get(self.i) != Some(&b'(') { return Err(()) }
        self.primary().map(f)
    }

    fn factor(&mut self) -> R {
        let mut v = self.primary()?;
        while self.eat(b'%') { v /= 100.0 }
        if self.eat(b'^') { v = v.powf(self.factor()?) } // right to left
        Ok(v)
    }

    fn product(&mut self) -> R {
        let mut v = self.factor()?;
        loop {
            if self.eat(b'*') { v *= self.factor()? } else if self.eat(b'/') { v /= self.factor()? } else { return Ok(v) }
        }
    }

    fn sum(&mut self) -> R {
        let mut v = self.product()?;
        loop {
            if self.eat(b'+') { v += self.product()? } else if self.eat(b'-') { v -= self.product()? } else { return Ok(v) }
        }
    }
}

/// The value of an arithmetic expression, or None (a small parser: never eval).
pub fn evaluate(src: &str) -> Option<f64> {
    let lower: Vec<char> = src.to_lowercase().replace('×', "*").replace('÷', "/").chars().collect();
    // "1,000" loses its comma: a comma followed by three digits that end the number
    let mut s = String::new();
    for (i, &ch) in lower.iter().enumerate() {
        let thousands = ch == ',' && lower.get(i + 1..i + 4).is_some_and(|d| d.iter().all(char::is_ascii_digit))
            && !lower.get(i + 4).is_some_and(|n| n.is_ascii_alphanumeric() || *n == '_');
        if !thousands && !ch.is_whitespace() { s.push(ch) }
    }
    if let Some(m) = re!(r"^(-?[0-9.]+)%of(.+)$").captures(&s) { // "15% of 80"
        let of = evaluate(&m[2])?;
        return Some(m[1].parse::<f64>().ok()? / 100.0 * of);
    }
    let mut p = Parser { s: &s, i: 0, depth: 0 };
    let v = p.sum().ok()?;
    (p.i == s.len() && v.is_finite()).then_some(v)
}

pub(crate) fn calc(s: &str, c: &Ctx) -> Option<Answer> {
    // a plain number is no sum
    if !re!(r"(?i)[-+*/^%×÷(]|(?-u:\b)(?:sqrt|sin|cos|tan|log|ln|abs|round|floor|ceil|pi)(?-u:\b)").is_match(s.strip_prefix('-').unwrap_or(s)) { return None }
    evaluate(s).map(|v| Answer::Text { kind: Kind::Calc, text: fmt(v, 10, &c.locale), sub: s.into() })
}

// ---------- currency: "100 usd in eur" ----------

pub(crate) fn currency(s: &str, c: &Ctx) -> Option<Answer> {
    let m = re!(r"(?i)^([0-9.,]+)\s*([a-z]{3})\s+(?:in|to)\s+([a-z]{3})$").captures(s)?;
    let (from, to) = (m[2].to_uppercase(), m[3].to_uppercase());
    let n: f64 = m[1].replace(',', "").parse().ok()?;
    if from == to { return None }
    let Some(rates) = &c.rates else {
        return (from.chars().all(|ch| ch.is_ascii_uppercase()) && !is_unit_name(&from.to_lowercase())).then_some(Answer::Rates);
    };
    let (a, b) = (*rates.get(&from).filter(|v| **v != 0.0)?, *rates.get(&to).filter(|v| **v != 0.0)?);
    let v = n / a * b;
    Some(Answer::Text { kind: Kind::Currency, text: format!("{} {to}", fmt(v, 2, &c.locale)), sub: format!("{} {from} · 1 {from} = {} {to}", fmt(n, 2, &c.locale), fmt(b / a, 4, &c.locale)) })
}

// ---------- units: "5 km in miles", "70 f to c" ----------

/// (kind, size in the kind's base unit)
fn unit_def(k: &str) -> Option<(&'static str, f64)> {
    Some(match k {
        // length (metres)
        "mm" => ("len", 0.001), "cm" => ("len", 0.01), "m" => ("len", 1.0), "km" => ("len", 1000.0), "in" => ("len", 0.0254), "ft" => ("len", 0.3048),
        "yd" => ("len", 0.9144), "mi" => ("len", 1609.344),
        // mass (grams)
        "mg" => ("mass", 0.001), "g" => ("mass", 1.0), "kg" => ("mass", 1000.0), "t" => ("mass", 1e6), "oz" => ("mass", 28.349_523_125), "lb" => ("mass", 453.592_37),
        // volume (litres)
        "ml" => ("vol", 0.001), "l" => ("vol", 1.0), "tsp" => ("vol", 0.004_928_92), "tbsp" => ("vol", 0.014_786_8), "cup" => ("vol", 0.24),
        "floz" => ("vol", 0.029_573_5), "gal" => ("vol", 3.785_411_784),
        // data (bytes)
        "b" => ("data", 1.0), "kb" => ("data", 1e3), "mb" => ("data", 1e6), "gb" => ("data", 1e9), "tb" => ("data", 1e12), "kib" => ("data", 1024.0),
        "mib" => ("data", 1_048_576.0), "gib" => ("data", 1_073_741_824.0), "tib" => ("data", 1_099_511_627_776.0),
        // time (seconds)
        "ms" => ("time", 0.001), "s" => ("time", 1.0), "min" => ("time", 60.0), "h" => ("time", 3600.0), "d" => ("time", 86400.0), "wk" => ("time", 604_800.0),
        // speed (metres per second)
        "kmh" => ("speed", 1.0 / 3.6), "mph" => ("speed", 0.44704), "mps" => ("speed", 1.0), "kn" => ("speed", 0.514_444),
        _ => return None,
    })
}

fn alias(k: &str) -> Option<&'static str> {
    Some(match k {
        "meter" | "meters" | "metre" | "metres" => "m", "kilometer" | "kilometers" | "kilometre" | "kilometres" => "km", "centimeter" | "centimeters" => "cm",
        "millimeter" | "millimeters" => "mm", "inch" | "inches" => "in", "foot" | "feet" => "ft", "yard" | "yards" => "yd", "mile" | "miles" => "mi",
        "gram" | "grams" => "g", "kilogram" | "kilograms" | "kilo" | "kilos" => "kg", "ton" | "tons" | "tonne" | "tonnes" => "t", "ounce" | "ounces" => "oz",
        "pound" | "pounds" | "lbs" => "lb", "liter" | "liters" | "litre" | "litres" => "l", "milliliter" | "milliliters" => "ml", "gallon" | "gallons" => "gal",
        "cups" => "cup", "byte" | "bytes" => "b", "sec" | "secs" | "second" | "seconds" => "s", "mins" | "minute" | "minutes" => "min", "hr" | "hrs" | "hour" | "hours" => "h",
        "day" | "days" => "d", "week" | "weeks" => "wk", "km/h" | "kph" => "kmh", "m/s" => "mps", "knot" | "knots" => "kn",
        "c" | "°c" | "celsius" => "c", "f" | "°f" | "fahrenheit" => "f", "k" | "kelvin" => "k",
        _ => return None,
    })
}

fn is_unit_name(k: &str) -> bool { unit_def(k).is_some() || alias(k).is_some() }

const KEYS: [&str; 40] = ["mm", "cm", "m", "km", "in", "ft", "yd", "mi", "mg", "g", "kg", "t", "oz", "lb", "ml", "l", "tsp", "tbsp", "cup", "floz", "gal", "b", "kb", "mb",
    "gb", "tb", "kib", "mib", "gib", "tib", "ms", "s", "min", "h", "d", "wk", "kmh", "mph", "mps", "kn"];

fn unit(u: &str) -> Option<&'static str> {
    let k = u.trim().to_lowercase();
    alias(&k).or_else(|| KEYS.into_iter().find(|n| *n == k))
}

pub(crate) fn units(s: &str, c: &Ctx) -> Option<Answer> {
    let m = re!(r"(?i)^(-?[0-9.,]+)\s*([a-z°/]+(?:\s?[a-z]+)?)\s+(?:in|to)\s+([a-z°/]+)$").captures(s)?;
    let n: f64 = m[1].replace(',', "").parse().ok()?;
    let (from, to) = (unit(&m[2])?, unit(&m[3])?);
    if from == to { return None }
    let temp = |u: &str| matches!(u, "c" | "f" | "k");
    let v = if temp(from) || temp(to) {
        if !temp(from) || !temp(to) { return None }
        let kelvin = match from { "c" => n + 273.15, "f" => (n - 32.0) * 5.0 / 9.0 + 273.15, _ => n };
        match to { "c" => kelvin - 273.15, "f" => (kelvin - 273.15) * 9.0 / 5.0 + 32.0, _ => kelvin }
    } else {
        let (a, b) = (unit_def(from)?, unit_def(to)?);
        if a.0 != b.0 { return None }
        n * a.1 / b.1
    };
    let label = |u: &str| if temp(u) { if u == "k" { "K".to_string() } else { format!("°{}", u.to_uppercase()) } } else { u.to_string() };
    // six figures of a tiny result, not six decimals (1 mm in miles is not 0.000001)
    let digits = if v != 0.0 && v.abs() < 0.1 { (5 - v.abs().log10().floor() as i64).clamp(6, 20) as usize } else { 6 };
    Some(Answer::Text { kind: Kind::Unit, text: format!("{} {}", fmt(v, digits, &c.locale), label(to)), sub: format!("{} {}", fmt(n, 10, &c.locale), label(from)) })
}
