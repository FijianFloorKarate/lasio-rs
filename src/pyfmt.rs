//! Small re-implementations of the Python string/number behaviour that lasio
//! relies on, so that the Rust port produces byte-identical output:
//!
//! * [`float_repr`] — Python's `repr(float)` (shortest round-trip digits).
//! * [`parse_float`] / [`parse_int`] — Python's `float(str)` / `int(str)`.
//! * [`percent_format`] — Python's `"%.5f" % value` printf-style formatting.
//! * [`wrap_text`] — the subset of `textwrap.TextWrapper.wrap` used by the
//!   LAS writer.
//! * [`py_strip`], [`ljust`], [`rjust`] — whitespace/padding helpers counting
//!   Unicode code points like Python does.

use crate::error::{LasError, Result};

/// Python's notion of whitespace for `str.strip()` / `str.split()`.
pub fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python `str.strip()`.
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

/// Python `str.ljust(width)` (pads with spaces, counts code points).
pub fn ljust(s: &str, width: usize) -> String {
    ljust_with(s, width, ' ')
}

/// Python `str.ljust(width, fill)`.
pub fn ljust_with(s: &str, width: usize, fill: char) -> String {
    let n = s.chars().count();
    let mut out = s.to_string();
    for _ in n..width {
        out.push(fill);
    }
    out
}

/// Python `str.rjust(width)`.
pub fn rjust(s: &str, width: usize) -> String {
    let n = s.chars().count();
    let mut out = String::new();
    for _ in n..width {
        out.push(' ');
    }
    out.push_str(s);
    out
}

/// Number of code points (Python `len(str)`).
pub fn py_len(s: &str) -> usize {
    s.chars().count()
}

/// Python `repr(float)` / `str(float)`.
///
/// Uses the shortest digit string that round-trips (as Python does) and
/// switches to exponent notation when the decimal exponent is `< -4` or
/// `>= 16`.
pub fn float_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.to_string();
    }
    let s = format!("{:e}", x);
    let (mant, exp) = s.split_once('e').expect("exponent format");
    let exp: i32 = exp.parse().expect("exponent integer");
    let neg = mant.starts_with('-');
    let mant = mant.trim_start_matches('-');
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if !(-4..16).contains(&exp) {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp.abs()));
    } else if exp >= 0 {
        let e = exp as usize;
        if digits.len() > e + 1 {
            out.push_str(&digits[..e + 1]);
            out.push('.');
            out.push_str(&digits[e + 1..]);
        } else {
            out.push_str(&digits);
            for _ in digits.len()..e + 1 {
                out.push('0');
            }
            out.push_str(".0");
        }
    } else {
        out.push_str("0.");
        for _ in 0..(-exp - 1) {
            out.push('0');
        }
        out.push_str(&digits);
    }
    out
}

/// Remove underscores that Python would accept as digit separators (only
/// between two ASCII digits). Returns `None` if an underscore is misplaced.
fn strip_digit_underscores(t: &str) -> Option<String> {
    if !t.contains('_') {
        return Some(t.to_string());
    }
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::with_capacity(t.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            let prev_ok = i > 0 && chars[i - 1].is_ascii_digit();
            let next_ok = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
            if !(prev_ok && next_ok) {
                return None;
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Python `float(s)` for a string: surrounding whitespace allowed, accepts
/// `inf`, `infinity`, `nan` (any case, optional sign) and `_` digit
/// separators. Returns `None` where Python would raise `ValueError`.
pub fn parse_float(s: &str) -> Option<f64> {
    let t = py_strip(s);
    if t.is_empty() {
        return None;
    }
    let cleaned = strip_digit_underscores(t)?;
    // Rust accepts a few spellings Python does not (none relevant here) and
    // vice versa; validate the character set to stay on the safe side.
    let lower = cleaned.to_ascii_lowercase();
    let body = lower.trim_start_matches(['+', '-']);
    if body.len() + 1 < lower.len() {
        return None; // more than one sign character
    }
    if body == "inf" || body == "infinity" || body == "nan" {
        return lower.parse::<f64>().ok();
    }
    if !body
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == 'e' || c == '+' || c == '-')
    {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

/// Python `int(s)` (base 10) restricted to the `i64` range, mirroring
/// `numpy.int64(s)`. Returns `None` where Python/numpy would raise.
pub fn parse_int(s: &str) -> Option<i64> {
    let t = py_strip(s);
    if t.is_empty() {
        return None;
    }
    let cleaned = strip_digit_underscores(t)?;
    let (sign, digits) = match cleaned.as_bytes()[0] {
        b'+' => ("", &cleaned[1..]),
        b'-' => ("-", &cleaned[1..]),
        _ => ("", &cleaned[..]),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    format!("{sign}{digits}").parse::<i64>().ok()
}

/// An argument for [`percent_format`].
#[derive(Debug, Clone, PartialEq)]
pub enum FmtArg<'a> {
    /// A floating-point value.
    Float(f64),
    /// An integer value.
    Int(i64),
    /// A string value.
    Str(&'a str),
}

struct Spec {
    left: bool,
    zero: bool,
    plus: bool,
    space: bool,
    alt: bool,
    width: usize,
    precision: Option<usize>,
    conv: char,
}

/// Python printf-style formatting of a single value, e.g.
/// `percent_format("%.5f", FmtArg::Float(1.0)) == "1.00000"`.
///
/// Supports the conversions `d i u f F e E g G s r` with the flags
/// `- + space # 0`, a width and a precision, and literal `%%`.
pub fn percent_format(fmt: &str, arg: FmtArg) -> Result<String> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut used = false;
    while i < chars.len() {
        let c = chars[i];
        if c != '%' {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        if i < chars.len() && chars[i] == '%' {
            out.push('%');
            i += 1;
            continue;
        }
        let mut spec = Spec {
            left: false,
            zero: false,
            plus: false,
            space: false,
            alt: false,
            width: 0,
            precision: None,
            conv: 's',
        };
        while i < chars.len() && "-+ #0".contains(chars[i]) {
            match chars[i] {
                '-' => spec.left = true,
                '+' => spec.plus = true,
                ' ' => spec.space = true,
                '#' => spec.alt = true,
                '0' => spec.zero = true,
                _ => {}
            }
            i += 1;
        }
        while i < chars.len() && chars[i].is_ascii_digit() {
            spec.width = spec.width * 10 + chars[i].to_digit(10).unwrap() as usize;
            i += 1;
        }
        if i < chars.len() && chars[i] == '.' {
            i += 1;
            let mut p = 0usize;
            while i < chars.len() && chars[i].is_ascii_digit() {
                p = p * 10 + chars[i].to_digit(10).unwrap() as usize;
                i += 1;
            }
            spec.precision = Some(p);
        }
        while i < chars.len() && "hlL".contains(chars[i]) {
            i += 1;
        }
        if i >= chars.len() {
            return Err(LasError::Value("incomplete format".into()));
        }
        spec.conv = chars[i];
        i += 1;
        if used {
            return Err(LasError::Type(
                "not enough arguments for format string".into(),
            ));
        }
        used = true;
        out.push_str(&format_one(&spec, &arg)?);
    }
    if !used {
        return Err(LasError::Type(
            "not all arguments converted during string formatting".into(),
        ));
    }
    Ok(out)
}

fn as_f64(arg: &FmtArg, conv: char) -> Result<f64> {
    match arg {
        FmtArg::Float(f) => Ok(*f),
        FmtArg::Int(i) => Ok(*i as f64),
        FmtArg::Str(_) => Err(LasError::Type(format!(
            "%{conv} format: a real number is required, not str"
        ))),
    }
}

fn format_one(spec: &Spec, arg: &FmtArg) -> Result<String> {
    let conv = spec.conv;
    match conv {
        's' | 'r' => {
            let mut s = match arg {
                FmtArg::Float(f) => float_repr(*f),
                FmtArg::Int(i) => i.to_string(),
                FmtArg::Str(s) => {
                    if conv == 'r' {
                        format!("'{s}'")
                    } else {
                        s.to_string()
                    }
                }
            };
            if let Some(p) = spec.precision {
                s = s.chars().take(p).collect();
            }
            Ok(pad(spec, "", &s, false))
        }
        'd' | 'i' | 'u' => {
            let v: i128 = match arg {
                FmtArg::Int(i) => *i as i128,
                FmtArg::Float(f) => {
                    if !f.is_finite() {
                        return Err(LasError::Value(
                            "cannot convert float NaN or infinity to integer".into(),
                        ));
                    }
                    f.trunc() as i128
                }
                FmtArg::Str(_) => {
                    return Err(LasError::Type(
                        "%d format: a real number is required, not str".into(),
                    ))
                }
            };
            let mut digits = v.unsigned_abs().to_string();
            if let Some(p) = spec.precision {
                while digits.len() < p {
                    digits.insert(0, '0');
                }
            }
            Ok(pad(spec, sign_str(spec, v < 0), &digits, true))
        }
        'f' | 'F' | 'e' | 'E' | 'g' | 'G' => {
            let x = as_f64(arg, conv)?;
            let neg = x.is_sign_negative() && !x.is_nan();
            let a = x.abs();
            let body = if a.is_nan() || a.is_infinite() {
                let s = if a.is_nan() { "nan" } else { "inf" };
                if conv.is_ascii_uppercase() {
                    s.to_ascii_uppercase()
                } else {
                    s.to_string()
                }
            } else {
                let p = spec.precision.unwrap_or(6);
                match conv {
                    'f' | 'F' => {
                        let mut s = format!("{:.*}", p, a);
                        if spec.alt && p == 0 {
                            s.push('.');
                        }
                        s
                    }
                    'e' | 'E' => {
                        let s = exp_format(a, p, spec.alt);
                        if conv == 'E' {
                            s.to_ascii_uppercase()
                        } else {
                            s
                        }
                    }
                    _ => {
                        let s = general_format(a, p, spec.alt);
                        if conv == 'G' {
                            s.to_ascii_uppercase()
                        } else {
                            s
                        }
                    }
                }
            };
            let numeric = a.is_finite();
            Ok(pad(spec, sign_str(spec, neg), &body, numeric))
        }
        other => Err(LasError::Value(format!(
            "unsupported format character '{other}'"
        ))),
    }
}

fn sign_str(spec: &Spec, neg: bool) -> &'static str {
    if neg {
        "-"
    } else if spec.plus {
        "+"
    } else if spec.space {
        " "
    } else {
        ""
    }
}

fn pad(spec: &Spec, sign: &str, body: &str, numeric: bool) -> String {
    let len = py_len(sign) + py_len(body);
    if len >= spec.width {
        return format!("{sign}{body}");
    }
    let fill = spec.width - len;
    if spec.left {
        format!("{sign}{body}{}", " ".repeat(fill))
    } else if spec.zero && numeric {
        format!("{sign}{}{body}", "0".repeat(fill))
    } else {
        format!("{}{sign}{body}", " ".repeat(fill))
    }
}

/// `%.{p}e` formatting of a non-negative finite value, Python style
/// (exponent with sign and at least two digits).
fn exp_format(a: f64, p: usize, alt: bool) -> String {
    let s = format!("{:.*e}", p, a);
    let (mant, exp) = s.split_once('e').expect("exp");
    let exp: i32 = exp.parse().expect("exp int");
    let mut mant = mant.to_string();
    if alt && p == 0 {
        mant.push('.');
    }
    format!("{mant}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
}

/// `%.{p}g` formatting of a non-negative finite value, Python style.
fn general_format(a: f64, p: usize, alt: bool) -> String {
    let p = if p == 0 { 1 } else { p };
    let x = if a == 0.0 {
        0
    } else {
        let s = format!("{:.*e}", p - 1, a);
        s.split_once('e').unwrap().1.parse::<i32>().unwrap()
    };
    if x >= -4 && (x as i64) < p as i64 {
        let prec = (p as i64 - 1 - x as i64).max(0) as usize;
        let mut s = format!("{:.*}", prec, a);
        if !alt {
            if s.contains('.') {
                while s.ends_with('0') {
                    s.pop();
                }
                if s.ends_with('.') {
                    s.pop();
                }
            }
        } else if !s.contains('.') {
            s.push('.');
        }
        s
    } else {
        let s = exp_format(a, p - 1, alt);
        if alt {
            return s;
        }
        let (mant, exp) = s.split_once('e').unwrap();
        let mut mant = mant.to_string();
        if mant.contains('.') {
            while mant.ends_with('0') {
                mant.pop();
            }
            if mant.ends_with('.') {
                mant.pop();
            }
        }
        format!("{mant}e{exp}")
    }
}

/// Wrap a line of text the way `textwrap.TextWrapper(width=width).wrap()`
/// does for LAS data rows: whitespace is preserved inside a line, dropped at
/// line breaks (except leading whitespace of the first line), and words longer
/// than `width` are split.
///
/// Difference from Python: hyphenated alphabetic words are not split at the
/// hyphen (`break_on_hyphens`); LAS numeric data never triggers that rule.
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    // _munge_whitespace: expand tabs (tabsize 8) and turn other whitespace
    // into spaces.
    let mut munged = String::new();
    let mut col = 0usize;
    for c in text.chars() {
        if c == '\t' {
            let n = 8 - (col % 8);
            for _ in 0..n {
                munged.push(' ');
            }
            col += n;
        } else if c == '\n' || c == '\r' || c == '\u{b}' || c == '\u{c}' {
            munged.push(' ');
            col += 1;
        } else {
            munged.push(c);
            col += 1;
        }
    }
    // Split into alternating whitespace / non-whitespace chunks.
    let mut chunks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_ws: Option<bool> = None;
    for c in munged.chars() {
        let ws = c == ' ';
        if cur_ws == Some(ws) || cur_ws.is_none() {
            cur.push(c);
        } else {
            chunks.push(std::mem::take(&mut cur));
            cur.push(c);
        }
        cur_ws = Some(ws);
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks.reverse();
    let width = width.max(1);
    let mut lines: Vec<String> = Vec::new();
    while !chunks.is_empty() {
        let mut cur_line: Vec<String> = Vec::new();
        let mut cur_len = 0usize;
        if !lines.is_empty() && chunks.last().map(|c| c.trim().is_empty()) == Some(true) {
            chunks.pop();
        }
        while let Some(chunk) = chunks.last() {
            let l = py_len(chunk);
            if cur_len + l <= width {
                cur_len += l;
                cur_line.push(chunks.pop().unwrap());
            } else {
                break;
            }
        }
        if let Some(chunk) = chunks.last() {
            if py_len(chunk) > width {
                // _handle_long_word with break_long_words=True
                let space_left = if width > cur_len { width - cur_len } else { 1 };
                let chunk = chunks.pop().unwrap();
                let head: String = chunk.chars().take(space_left).collect();
                let tail: String = chunk.chars().skip(space_left).collect();
                cur_line.push(head);
                chunks.push(tail);
            }
        }
        if cur_line.last().map(|c| c.trim().is_empty()) == Some(true) {
            cur_line.pop();
        }
        if !cur_line.is_empty() {
            lines.push(cur_line.concat());
        }
        // Avoid infinite loop on a dangling empty chunk.
        if chunks.last().map(|c| c.is_empty()) == Some(true) {
            chunks.pop();
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_matches_python() {
        assert_eq!(float_repr(1670.0), "1670.0");
        assert_eq!(float_repr(-0.125), "-0.125");
        assert_eq!(float_repr(0.1), "0.1");
        assert_eq!(float_repr(1e16), "1e+16");
        assert_eq!(float_repr(1e15), "1000000000000000.0");
        assert_eq!(float_repr(1e-5), "1e-05");
        assert_eq!(float_repr(0.0001), "0.0001");
        assert_eq!(float_repr(2.85e12), "2850000000000.0");
        assert_eq!(float_repr(-999.25), "-999.25");
        assert_eq!(float_repr(1.5e-7), "1.5e-07");
    }

    #[test]
    fn percent_format_matches_python() {
        let f = |s: &str, x: f64| percent_format(s, FmtArg::Float(x)).unwrap();
        assert_eq!(f("%.5f", 1670.0), "1670.00000");
        assert_eq!(f("%.5f", -0.125), "-0.12500");
        assert_eq!(f("%g", 1e-5), "1e-05");
        assert_eq!(f("%.3e", 12345.678), "1.235e+04");
        assert_eq!(f("%10.2f|", 1.23456), "      1.23|");
        assert_eq!(f("%g", 100000.0), "100000");
        assert_eq!(f("%g", 1000000.0), "1e+06");
        assert_eq!(f("%.2f", f64::NAN), "nan");
        assert_eq!(f("%-8.1f|", 2.0), "2.0     |");
        assert_eq!(f("%08.2f", -3.5), "-0003.50");
        assert_eq!(percent_format("%d", FmtArg::Float(3.7)).unwrap(), "3");
        assert_eq!(percent_format("%.5f", FmtArg::Int(5)).unwrap(), "5.00000");
        assert!(percent_format("%.5f", FmtArg::Str("x")).is_err());
    }

    #[test]
    fn parse_numbers() {
        assert_eq!(parse_int("01"), Some(1));
        assert_eq!(parse_int("1.5"), None);
        assert_eq!(parse_int("-12"), Some(-12));
        assert_eq!(parse_int("1_000"), Some(1000));
        assert_eq!(parse_int("99999999999999999999"), None);
        assert_eq!(parse_float(" 1.5 "), Some(1.5));
        assert!(parse_float("NaN").unwrap().is_nan());
        assert_eq!(parse_float("-inf"), Some(f64::NEG_INFINITY));
        assert_eq!(parse_float("1e5"), Some(1e5));
        assert_eq!(parse_float("5."), Some(5.0));
        assert_eq!(parse_float(".5"), Some(0.5));
        assert_eq!(parse_float("1,5"), None);
        assert_eq!(parse_float(""), None);
        assert_eq!(parse_float("abc"), None);
        assert_eq!(parse_float("--1"), None);
    }

    #[test]
    fn wrap_like_textwrap() {
        let s = "  910.00000    -999.25";
        assert_eq!(wrap_text(s, 79), vec![s.to_string()]);
        let long = " 1 2 3 4 5";
        assert_eq!(wrap_text(long, 4), vec![" 1 2", "3 4", "5"]);
    }
}
