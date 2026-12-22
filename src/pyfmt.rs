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

fn wordsep_re() -> &'static fancy_regex::Regex {
    static RE: std::sync::OnceLock<fancy_regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        let ws = r"[\t\n\x0b\x0c\r ]";
        let nws = r"[^\t\n\x0b\x0c\r ]";
        let wp = r#"[\w!"'&.,?]"#;
        let lt = r"[^\d\W]";
        let pat = format!(
            r"({ws}+|(?<={wp})-{{2,}}(?=\w)|{nws}+?(?:-(?:(?<={lt}{{2}}-)|(?<={lt}-{lt}-))(?={lt}-?{lt})|(?={ws}|\z)|(?<={wp})(?=-{{2,}}\w)))"
        );
        fancy_regex::Regex::new(&pat).expect("valid wordsep regex")
    })
}

/// Wrap a line of text the way `textwrap.TextWrapper(width=width).wrap()`
/// does for LAS data rows: whitespace is preserved inside a line, dropped at
/// line breaks (except leading whitespace of the first line), and words longer
/// than `width` are split.
///
/// Words are broken after hyphens exactly as `break_on_hyphens=True` (the
/// default) does, using CPython's `wordsep_re`, and long words are broken at a
/// hyphen when one is available (CPython 3.15 `_handle_long_word`).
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
    // TextWrapper._split with break_on_hyphens=True (CPython's `wordsep_re`).
    let mut chunks: Vec<String> = Vec::new();
    let mut last = 0usize;
    for m in wordsep_re().find_iter(&munged).flatten() {
        if m.start() > last {
            chunks.push(munged[last..m.start()].to_string());
        }
        chunks.push(m.as_str().to_string());
        last = m.end();
    }
    if last < munged.len() {
        chunks.push(munged[last..].to_string());
    }
    chunks.retain(|c| !c.is_empty());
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
        if let Some(chunk) = chunks.pop_if(|c| py_len(c) > width) {
            // _handle_long_word with break_long_words=True,
            // break_on_hyphens=True (CPython 3.15 semantics).
            let space_left = if width < 1 {
                1
            } else {
                width.saturating_sub(cur_len)
            };
            if space_left > 0 {
                let cs: Vec<char> = chunk.chars().collect();
                let mut end = space_left;
                if cs.len() > space_left {
                    // break after the last hyphen within the first
                    // `space_left` chars, but only if there are
                    // non-hyphens before it
                    if let Some(h) = cs[..space_left].iter().rposition(|c| *c == '-') {
                        if h > 0 && cs[..h].iter().any(|c| *c != '-') {
                            end = h + 1;
                        }
                    }
                }
                let end = end.min(cs.len());
                cur_line.push(cs[..end].iter().collect());
                chunks.push(cs[end..].iter().collect());
            } else if cur_line.is_empty() {
                cur_line.push(chunk);
            } else {
                chunks.push(chunk);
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

    #[test]
    fn wrap_breaks_on_hyphens_like_textwrap() {
        // Generated by scratch/gm72_gen_wrap.py from Python 3.15 textwrap.TextWrapper.
        const CASES: &[(&str, usize, &[&str])] = &[
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                1,
                &[
                    "1", ".", "0", "A", "B", "C", "-", "D", "E", "F", "-", "G", "H", "I", "2", ".",
                    "0", "w", "e", "l", "l", "-", "k", "n", "o", "w", "n", "-", "t", "h", "i", "n",
                    "g",
                ],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                2,
                &[
                    " 1", ".0", "AB", "C-", "DE", "F-", "GH", "I", "2.", "0", "we", "ll", "-k",
                    "no", "wn", "-t", "hi", "ng",
                ],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                3,
                &[
                    "1.0", "ABC", "-DE", "F-", "GHI", "2.0", "wel", "l-k", "now", "n-t", "hin", "g",
                ],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                4,
                &[
                    " 1.0", "ABC-", "DEF-", "GHI", "2.0", "well", "-kno", "wn-t", "hing",
                ],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                5,
                &[
                    " 1.0", "ABC-", "DEF-", "GHI", "2.0", "well-", "known", "-", "thing",
                ],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                7,
                &[" 1.0", "ABC-", "DEF-GHI", "2.0", "well-", "known-", "thing"],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                10,
                &[" 1.0 ABC-", "DEF-GHI", "2.0 well-", "known-", "thing"],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                16,
                &[" 1.0 ABC-DEF-GHI", "2.0 well-known-", "thing"],
            ),
            (
                " 1.0 ABC-DEF-GHI 2.0 well-known-thing",
                79,
                &[" 1.0 ABC-DEF-GHI 2.0 well-known-thing"],
            ),
            (
                "foo-bar-baz-qux",
                1,
                &[
                    "f", "o", "o", "-", "b", "a", "r", "-", "b", "a", "z", "-", "q", "u", "x",
                ],
            ),
            (
                "foo-bar-baz-qux",
                2,
                &["fo", "o-", "ba", "r-", "ba", "z-", "qu", "x"],
            ),
            ("foo-bar-baz-qux", 3, &["foo", "-ba", "r-b", "az-", "qux"]),
            ("foo-bar-baz-qux", 4, &["foo-", "bar-", "baz-", "qux"]),
            ("foo-bar-baz-qux", 5, &["foo-", "bar-", "baz-", "qux"]),
            ("foo-bar-baz-qux", 7, &["foo-", "bar-", "baz-qux"]),
            ("foo-bar-baz-qux", 10, &["foo-bar-", "baz-qux"]),
            ("foo-bar-baz-qux", 16, &["foo-bar-baz-qux"]),
            ("foo-bar-baz-qux", 79, &["foo-bar-baz-qux"]),
            (
                "a--b--c dd-ee",
                1,
                &["a", "-", "-", "b", "-", "-", "c", "d", "d", "-", "e", "e"],
            ),
            (
                "a--b--c dd-ee",
                2,
                &["a", "--", "b", "--", "c", "dd", "-", "ee"],
            ),
            ("a--b--c dd-ee", 3, &["a--", "b--", "c", "dd-", "ee"]),
            ("a--b--c dd-ee", 4, &["a--b", "--c", "dd-", "ee"]),
            ("a--b--c dd-ee", 5, &["a--b", "--c", "dd-ee"]),
            ("a--b--c dd-ee", 7, &["a--b--c", "dd-ee"]),
            ("a--b--c dd-ee", 10, &["a--b--c", "dd-ee"]),
            ("a--b--c dd-ee", 16, &["a--b--c dd-ee"]),
            ("a--b--c dd-ee", 79, &["a--b--c dd-ee"]),
            (
                "x-1 y-z 12-34 ab-cd",
                1,
                &[
                    "x", "-", "1", "y", "-", "z", "1", "2", "-", "3", "4", "a", "b", "-", "c", "d",
                ],
            ),
            (
                "x-1 y-z 12-34 ab-cd",
                2,
                &["x-", "1", "y-", "z", "12", "-3", "4", "ab", "-", "cd"],
            ),
            (
                "x-1 y-z 12-34 ab-cd",
                3,
                &["x-1", "y-z", "12-", "34", "ab-", "cd"],
            ),
            (
                "x-1 y-z 12-34 ab-cd",
                4,
                &["x-1", "y-z", "12-", "34", "ab-", "cd"],
            ),
            ("x-1 y-z 12-34 ab-cd", 5, &["x-1", "y-z", "12-34", "ab-cd"]),
            ("x-1 y-z 12-34 ab-cd", 7, &["x-1 y-z", "12-34", "ab-cd"]),
            ("x-1 y-z 12-34 ab-cd", 10, &["x-1 y-z", "12-34 ab-", "cd"]),
            ("x-1 y-z 12-34 ab-cd", 16, &["x-1 y-z 12-34", "ab-cd"]),
            ("x-1 y-z 12-34 ab-cd", 79, &["x-1 y-z 12-34 ab-cd"]),
            (
                "-- --- ---- a-",
                1,
                &["-", "-", "-", "-", "-", "-", "-", "-", "-", "a", "-"],
            ),
            ("-- --- ---- a-", 2, &["--", "--", "-", "--", "--", "a-"]),
            ("-- --- ---- a-", 3, &["--", "---", "---", "-", "a-"]),
            ("-- --- ---- a-", 4, &["--", "---", "----", "a-"]),
            ("-- --- ---- a-", 5, &["--", "---", "----", "a-"]),
            ("-- --- ---- a-", 7, &["-- ---", "---- a-"]),
            ("-- --- ---- a-", 10, &["-- ---", "---- a-"]),
            ("-- --- ---- a-", 16, &["-- --- ---- a-"]),
            ("-- --- ---- a-", 79, &["-- --- ---- a-"]),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                1,
                &[
                    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "-", "k", "l", "m", "n", "o",
                    "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
                ],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                2,
                &[
                    "ab", "cd", "ef", "gh", "ij", "-k", "lm", "no", "pq", "rs", "tu", "vw", "xy",
                    "z",
                ],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                3,
                &[
                    "abc", "def", "ghi", "j-k", "lmn", "opq", "rst", "uvw", "xyz",
                ],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                4,
                &["abcd", "efgh", "ij-k", "lmno", "pqrs", "tuvw", "xyz"],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                5,
                &["abcde", "fghij", "-klmn", "opqrs", "tuvwx", "yz"],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                7,
                &["abcdefg", "hij-klm", "nopqrst", "uvwxyz"],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                10,
                &["abcdefghij", "-klmnopqrs", "tuvwxyz"],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                16,
                &["abcdefghij-", "klmnopqrstuvwxyz"],
            ),
            (
                "abcdefghij-klmnopqrstuvwxyz",
                79,
                &["abcdefghij-klmnopqrstuvwxyz"],
            ),
            (
                "---abcdefghijklmnop",
                1,
                &[
                    "-", "-", "-", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
                    "n", "o", "p",
                ],
            ),
            (
                "---abcdefghijklmnop",
                2,
                &["--", "-a", "bc", "de", "fg", "hi", "jk", "lm", "no", "p"],
            ),
            (
                "---abcdefghijklmnop",
                3,
                &["---", "abc", "def", "ghi", "jkl", "mno", "p"],
            ),
            (
                "---abcdefghijklmnop",
                4,
                &["---a", "bcde", "fghi", "jklm", "nop"],
            ),
            (
                "---abcdefghijklmnop",
                5,
                &["---ab", "cdefg", "hijkl", "mnop"],
            ),
            ("---abcdefghijklmnop", 7, &["---abcd", "efghijk", "lmnop"]),
            ("---abcdefghijklmnop", 10, &["---abcdefg", "hijklmnop"]),
            ("---abcdefghijklmnop", 16, &["---abcdefghijklm", "nop"]),
            ("---abcdefghijklmnop", 79, &["---abcdefghijklmnop"]),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                1,
                &[
                    "a", "b", "-", "c", "d", "-", "e", "f", "-", "g", "h", "-", "i", "j", "-", "k",
                    "l", "-", "m", "n", "-", "o", "p",
                ],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                2,
                &[
                    "ab", "-c", "d-", "ef", "-g", "h-", "ij", "-k", "l-", "mn", "-", "op",
                ],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                3,
                &["ab-", "cd-", "ef-", "gh-", "ij-", "kl-", "mn-", "op"],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                4,
                &["ab-", "cd-", "ef-", "gh-", "ij-", "kl-", "mn-", "op"],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                5,
                &["ab-", "cd-", "ef-", "gh-", "ij-", "kl-", "mn-op"],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                7,
                &["ab-cd-", "ef-gh-", "ij-kl-", "mn-op"],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                10,
                &["ab-cd-ef-", "gh-ij-kl-", "mn-op"],
            ),
            (
                "ab-cd-ef-gh-ij-kl-mn-op",
                16,
                &["ab-cd-ef-gh-ij-", "kl-mn-op"],
            ),
            ("ab-cd-ef-gh-ij-kl-mn-op", 79, &["ab-cd-ef-gh-ij-kl-mn-op"]),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                1,
                &[
                    "1", "2", ".", "5", "s", "a", "n", "d", "s", "t", "o", "n", "e", "-", "s", "h",
                    "a", "l", "e", "-", "l", "i", "m", "e", "s", "t", "o", "n", "e", "3", ".", "4",
                    "-", "9", "9", "9", ".", "2", "5", "4", ".", "4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                2,
                &[
                    " 1", "2.", "5", "sa", "nd", "st", "on", "e-", "sh", "al", "e-", "li", "me",
                    "st", "on", "e", "3.", "4", "-9", "99", ".2", "5", "4.", "4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                3,
                &[
                    " 12", ".5", "san", "dst", "one", "-sh", "ale", "-li", "mes", "ton", "e",
                    "3.4", "-99", "9.2", "5", "4.4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                4,
                &[
                    "12.5", "sand", "ston", "e-sh", "ale-", "lime", "ston", "e", "3.4", "-999",
                    ".25", "4.4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                5,
                &[
                    " 12.5", "sands", "tone-", "shale", "-lime", "stone", "3.4 -", "999.2", "5 4.4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                7,
                &[
                    " 12.5 s", "andston", "e-", "shale-l", "imeston", "e 3.4", "-999.25", "4.4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                10,
                &[
                    " 12.5",
                    "sandstone-",
                    "shale-",
                    "limestone",
                    "3.4",
                    "-999.25",
                    "4.4",
                ],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                16,
                &[" 12.5 sandstone-", "shale-limestone", "3.4 -999.25 4.4"],
            ),
            (
                " 12.5 sandstone-shale-limestone 3.4 -999.25 4.4",
                79,
                &[" 12.5 sandstone-shale-limestone 3.4 -999.25 4.4"],
            ),
            (
                "word--another-word",
                1,
                &[
                    "w", "o", "r", "d", "-", "-", "a", "n", "o", "t", "h", "e", "r", "-", "w", "o",
                    "r", "d",
                ],
            ),
            (
                "word--another-word",
                2,
                &["wo", "rd", "--", "an", "ot", "he", "r-", "wo", "rd"],
            ),
            (
                "word--another-word",
                3,
                &["wor", "d--", "ano", "the", "r-w", "ord"],
            ),
            (
                "word--another-word",
                4,
                &["word", "--an", "othe", "r-", "word"],
            ),
            ("word--another-word", 5, &["word", "--ano", "ther-", "word"]),
            ("word--another-word", 7, &["word--a", "nother-", "word"]),
            ("word--another-word", 10, &["word--", "another-", "word"]),
            ("word--another-word", 16, &["word--another-", "word"]),
            ("word--another-word", 79, &["word--another-word"]),
            (
                "e-mail self-aware 1-2-3-4-5",
                1,
                &[
                    "e", "-", "m", "a", "i", "l", "s", "e", "l", "f", "-", "a", "w", "a", "r", "e",
                    "1", "-", "2", "-", "3", "-", "4", "-", "5",
                ],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                2,
                &[
                    "e-", "ma", "il", "se", "lf", "-a", "wa", "re", "1-", "2-", "3-", "4-", "5",
                ],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                3,
                &[
                    "e-", "mai", "l s", "elf", "-aw", "are", "1-", "2-", "3-", "4-5",
                ],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                4,
                &["e-", "mail", "self", "-awa", "re 1", "-2-", "3-4-", "5"],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                5,
                &["e-", "mail", "self-", "aware", "1-2-", "3-4-5"],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                7,
                &["e-mail", "self-", "aware 1", "-2-3-4-", "5"],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                10,
                &["e-mail", "self-aware", "1-2-3-4-5"],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                16,
                &["e-mail self-", "aware 1-2-3-4-5"],
            ),
            (
                "e-mail self-aware 1-2-3-4-5",
                79,
                &["e-mail self-aware 1-2-3-4-5"],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                1,
                &[
                    "c", "a", "f", "\u{e9}", "-", "c", "r", "\u{e8}", "m", "e", "-", "b", "r",
                    "\u{fb}", "l", "\u{e9}", "e", "l", "o", "n", "g", "-", "l", "o", "n", "g", "-",
                    "l", "o", "n", "g",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                2,
                &[
                    "ca", "f\u{e9}", "-c", "r\u{e8}", "me", "-b", "r\u{fb}", "l\u{e9}", "e", "lo",
                    "ng", "-l", "on", "g-", "lo", "ng",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                3,
                &[
                    "caf", "\u{e9}-c", "r\u{e8}m", "e-b", "r\u{fb}l", "\u{e9}e", "lon", "g-l",
                    "ong", "-lo", "ng",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                4,
                &[
                    "caf\u{e9}",
                    "-cr\u{e8}",
                    "me-b",
                    "r\u{fb}l\u{e9}",
                    "e lo",
                    "ng-l",
                    "ong-",
                    "long",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                5,
                &[
                    "caf\u{e9}-",
                    "cr\u{e8}me",
                    "-br\u{fb}l",
                    "\u{e9}e",
                    "long-",
                    "long-",
                    "long",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                7,
                &[
                    "caf\u{e9}-",
                    "cr\u{e8}me-",
                    "br\u{fb}l\u{e9}e",
                    "long-",
                    "long-",
                    "long",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                10,
                &[
                    "caf\u{e9}-",
                    "cr\u{e8}me-",
                    "br\u{fb}l\u{e9}e",
                    "long-long-",
                    "long",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                16,
                &[
                    "caf\u{e9}-cr\u{e8}me-",
                    "br\u{fb}l\u{e9}e long-",
                    "long-long",
                ],
            ),
            (
                "caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long",
                79,
                &["caf\u{e9}-cr\u{e8}me-br\u{fb}l\u{e9}e long-long-long"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                1,
                &[
                    "l", "e", "a", "d", "i", "n", "g", "-", "t", "a", "b", "t", "r", "a", "i", "l",
                    "i", "n", "g", "-", "t", "a", "b",
                ],
            ),
            (
                "\tleading-tab trailing-tab\t",
                2,
                &[
                    "le", "ad", "in", "g-", "ta", "b", "tr", "ai", "li", "ng", "-t", "ab",
                ],
            ),
            (
                "\tleading-tab trailing-tab\t",
                3,
                &["  l", "ead", "ing", "-", "tab", "tra", "ili", "ng-", "tab"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                4,
                &["lead", "ing-", "tab", "trai", "ling", "-tab"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                5,
                &["   le", "ading", "-tab", "trail", "ing-", "tab"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                7,
                &[" leadin", "g-tab t", "railing", "-tab"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                10,
                &["leading-", "tab", "trailing-", "tab"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                16,
                &["        leading-", "tab trailing-tab"],
            ),
            (
                "\tleading-tab trailing-tab\t",
                79,
                &["        leading-tab trailing-tab"],
            ),
            ("a-b", 1, &["a", "-", "b"]),
            ("a-b", 2, &["a-", "b"]),
            ("a-b", 3, &["a-b"]),
            ("a-b", 4, &["a-b"]),
            ("a-b", 5, &["a-b"]),
            ("a-b", 7, &["a-b"]),
            ("a-b", 10, &["a-b"]),
            ("a-b", 16, &["a-b"]),
            ("a-b", 79, &["a-b"]),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                1,
                &[
                    "a", "a", "a", "a", "-", "b", "b", "b", "b", "-", "c", "c", "c", "c", "-", "d",
                    "d", "d", "d", "-", "e", "e", "e", "e",
                ],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                2,
                &[
                    "aa", "aa", "-b", "bb", "b-", "cc", "cc", "-d", "dd", "d-", "ee", "ee",
                ],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                3,
                &["aaa", "a-b", "bbb", "-cc", "cc-", "ddd", "d-e", "eee"],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                4,
                &["aaaa", "-bbb", "b-cc", "cc-d", "ddd-", "eeee"],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                5,
                &["aaaa-", "bbbb-", "cccc-", "dddd-", "eeee"],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                7,
                &["aaaa-", "bbbb-", "cccc-", "dddd-", "eeee"],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                10,
                &["aaaa-bbbb-", "cccc-dddd-", "eeee"],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                16,
                &["aaaa-bbbb-cccc-", "dddd-eeee"],
            ),
            (
                "aaaa-bbbb-cccc-dddd-eeee",
                79,
                &["aaaa-bbbb-cccc-dddd-eeee"],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                1,
                &[
                    "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x",
                    "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "x", "-", "y",
                    "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y",
                    "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y", "y",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                2,
                &[
                    "xx", "xx", "xx", "xx", "xx", "xx", "xx", "xx", "xx", "xx", "xx", "xx", "xx",
                    "xx", "xx", "-y", "yy", "yy", "yy", "yy", "yy", "yy", "yy", "yy", "yy", "yy",
                    "yy", "yy", "yy", "yy", "y",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                3,
                &[
                    "xxx", "xxx", "xxx", "xxx", "xxx", "xxx", "xxx", "xxx", "xxx", "xxx", "-yy",
                    "yyy", "yyy", "yyy", "yyy", "yyy", "yyy", "yyy", "yyy", "yyy", "y",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                4,
                &[
                    "xxxx", "xxxx", "xxxx", "xxxx", "xxxx", "xxxx", "xxxx", "xx-y", "yyyy", "yyyy",
                    "yyyy", "yyyy", "yyyy", "yyyy", "yyyy", "y",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                5,
                &[
                    "xxxxx", "xxxxx", "xxxxx", "xxxxx", "xxxxx", "xxxxx", "-yyyy", "yyyyy",
                    "yyyyy", "yyyyy", "yyyyy", "yyyyy", "y",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                7,
                &[
                    "xxxxxxx", "xxxxxxx", "xxxxxxx", "xxxxxxx", "xx-yyyy", "yyyyyyy", "yyyyyyy",
                    "yyyyyyy", "yyyyy",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                10,
                &[
                    "xxxxxxxxxx",
                    "xxxxxxxxxx",
                    "xxxxxxxxxx",
                    "-yyyyyyyyy",
                    "yyyyyyyyyy",
                    "yyyyyyyyyy",
                    "y",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                16,
                &[
                    "xxxxxxxxxxxxxxxx",
                    "xxxxxxxxxxxxxx-y",
                    "yyyyyyyyyyyyyyyy",
                    "yyyyyyyyyyyyy",
                ],
            ),
            (
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy",
                79,
                &["xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyy"],
            ),
            (
                "1.0-2.0-3.0 -4.0",
                1,
                &[
                    "1", ".", "0", "-", "2", ".", "0", "-", "3", ".", "0", "-", "4", ".", "0",
                ],
            ),
            (
                "1.0-2.0-3.0 -4.0",
                2,
                &["1.", "0-", "2.", "0-", "3.", "0", "-4", ".0"],
            ),
            (
                "1.0-2.0-3.0 -4.0",
                3,
                &["1.0", "-2.", "0-", "3.0", "-4.", "0"],
            ),
            ("1.0-2.0-3.0 -4.0", 4, &["1.0-", "2.0-", "3.0", "-4.0"]),
            ("1.0-2.0-3.0 -4.0", 5, &["1.0-", "2.0-", "3.0", "-4.0"]),
            ("1.0-2.0-3.0 -4.0", 7, &["1.0-", "2.0-3.0", "-4.0"]),
            ("1.0-2.0-3.0 -4.0", 10, &["1.0-2.0-", "3.0 -4.0"]),
            ("1.0-2.0-3.0 -4.0", 16, &["1.0-2.0-3.0 -4.0"]),
            ("1.0-2.0-3.0 -4.0", 79, &["1.0-2.0-3.0 -4.0"]),
            (
                "ab-c-d-e-f",
                1,
                &["a", "b", "-", "c", "-", "d", "-", "e", "-", "f"],
            ),
            ("ab-c-d-e-f", 2, &["ab", "-", "c-", "d-", "e-", "f"]),
            ("ab-c-d-e-f", 3, &["ab-", "c-", "d-", "e-f"]),
            ("ab-c-d-e-f", 4, &["ab-", "c-d-", "e-f"]),
            ("ab-c-d-e-f", 5, &["ab-c-", "d-e-f"]),
            ("ab-c-d-e-f", 7, &["ab-c-d-", "e-f"]),
            ("ab-c-d-e-f", 10, &["ab-c-d-e-f"]),
            ("ab-c-d-e-f", 16, &["ab-c-d-e-f"]),
            ("ab-c-d-e-f", 79, &["ab-c-d-e-f"]),
            (
                "a-b-c-d-e-f-g",
                1,
                &[
                    "a", "-", "b", "-", "c", "-", "d", "-", "e", "-", "f", "-", "g",
                ],
            ),
            (
                "a-b-c-d-e-f-g",
                2,
                &["a-", "b-", "c-", "d-", "e-", "f-", "g"],
            ),
            ("a-b-c-d-e-f-g", 3, &["a-", "b-", "c-", "d-", "e-", "f-g"]),
            ("a-b-c-d-e-f-g", 4, &["a-b-", "c-d-", "e-", "f-g"]),
            ("a-b-c-d-e-f-g", 5, &["a-b-", "c-d-", "e-f-g"]),
            ("a-b-c-d-e-f-g", 7, &["a-b-c-", "d-e-f-g"]),
            ("a-b-c-d-e-f-g", 10, &["a-b-c-d-e-", "f-g"]),
            ("a-b-c-d-e-f-g", 16, &["a-b-c-d-e-f-g"]),
            ("a-b-c-d-e-f-g", 79, &["a-b-c-d-e-f-g"]),
        ];
        for (text, width, expected) in CASES {
            let got = wrap_text(text, *width);
            let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
            assert_eq!(got, want, "text={text:?} width={width}");
        }
    }

    #[test]
    fn wrap_hyphen_examples() {
        assert_eq!(wrap_text("foo-bar-baz", 8), vec!["foo-bar-", "baz"]);
        // hyphen between non-letters is not a break point
        assert_eq!(wrap_text("1-2 3", 3), vec!["1-2", "3"]);
    }
}
