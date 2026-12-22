//! Character-encoding detection and decoding (`lasio.reader.open_with_codecs`).
//!
//! lasio uses `chardet` for auto-detection. This port does the same in
//! stages (see [`detect_encoding`]): BOMs, BOM-less UTF-16, ASCII and strict
//! UTF-8 are recognised directly, and any other 8-bit text is classified by
//! Mozilla's statistical detector (the `chardetng` crate) and reported under
//! a chardet/Python-style name (`"ISO-8859-1"`, `"Windows-1252"`,
//! `"Windows-1251"`, `"KOI8-R"`, `"SHIFT_JIS"`, …). Decoding is done by
//! built-in decoders for the common codecs and `encoding_rs` for the rest.

use crate::error::{LasError, Result};

/// How to handle undecodable bytes (Python's `errors=` argument).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EncodingErrors {
    /// Replace with U+FFFD (lasio's default).
    #[default]
    Replace,
    /// Fail with an error.
    Strict,
    /// Drop undecodable bytes.
    Ignore,
}

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Auto-detect the encoding of a byte sample. Returns `None` for an empty
/// sample (as chardet does).
pub fn detect_encoding(raw: &[u8]) -> Option<String> {
    detect_encoding_sample(raw, true)
}

/// [`detect_encoding`] for a (possibly truncated) sample: `last` is false if
/// more bytes follow the sample.
pub fn detect_encoding_sample(raw: &[u8], last: bool) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with(UTF8_BOM) {
        return Some("UTF-8-SIG".into());
    }
    if raw.starts_with(&[0xFF, 0xFE, 0, 0]) || raw.starts_with(&[0, 0, 0xFE, 0xFF]) {
        return Some("UTF-32".into());
    }
    if raw.starts_with(&[0xFF, 0xFE]) || raw.starts_with(&[0xFE, 0xFF]) {
        return Some("UTF-16".into());
    }
    // BOM-less UTF-16: lots of NUL bytes in alternating positions.
    let pairs = raw.len() / 2;
    if pairs >= 2 {
        let even_nul = raw.iter().step_by(2).filter(|b| **b == 0).count();
        let odd_nul = raw.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
        if odd_nul * 10 >= pairs * 3 && even_nul * 10 < pairs {
            return Some("UTF-16LE".into());
        }
        if even_nul * 10 >= pairs * 3 && odd_nul * 10 < pairs {
            return Some("UTF-16BE".into());
        }
    }
    if raw.iter().all(|b| *b < 0x80) {
        return Some("ascii".into());
    }
    match std::str::from_utf8(raw) {
        Ok(_) => Some("utf-8".into()),
        Err(e) if e.error_len().is_none() && e.valid_up_to() + 4 > raw.len() => {
            // Only an incomplete sequence at the end of the sample.
            Some("utf-8".into())
        }
        Err(_) => Some(detect_legacy(raw, last)),
    }
}

/// Classify non-UTF-8 8-bit text with `chardetng` and name the result the way
/// chardet would.
///
/// `last` says whether `raw` is the end of the input (false for a truncated
/// sample, so a multi-byte character cut at the sample end is not penalised).
fn detect_legacy(raw: &[u8], last: bool) -> String {
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(raw, last);
    let mut guess = detector.guess(None, chardetng::Utf8Detection::Deny);
    // Tie-break (see `python_name`): LAS headers are mostly ASCII, and with
    // only a handful of high bytes chardetng cannot tell the Latin-script
    // single-byte codecs apart (it picks e.g. windows-1250 for a lone 0xBA
    // = `º`). chardet 5 – and lasio's own tests – say ISO-8859-1 there, so
    // fall back to the Western codec unless the high bytes are numerous.
    let high = raw.iter().filter(|b| **b >= 0x80).count();
    if is_latin_alternative(guess) && (high <= 8 || high * 100 <= raw.len()) {
        guess = encoding_rs::WINDOWS_1252;
    }
    python_name(guess, raw)
}

/// Latin-script single-byte encodings that chardetng may choose instead of
/// windows-1252 for sparse high bytes.
fn is_latin_alternative(enc: &'static encoding_rs::Encoding) -> bool {
    matches!(
        enc.name(),
        "windows-1250"
            | "windows-1254"
            | "windows-1257"
            | "windows-1258"
            | "ISO-8859-2"
            | "ISO-8859-3"
            | "ISO-8859-4"
            | "ISO-8859-10"
            | "ISO-8859-13"
            | "ISO-8859-14"
            | "ISO-8859-15"
            | "ISO-8859-16"
            | "macintosh"
    )
}

/// chardet/Python-style name for an `encoding_rs` encoding.
///
/// Tie-break for the western case: chardetng reports `windows-1252` for any
/// Latin-1-looking text, while chardet 5 reports `ISO-8859-1` unless a byte
/// in `0x80..=0x9F` (the C1 range, where the two codecs differ) occurs. We do
/// the same, which also keeps lasio's own cp1252/latin-1 test files (a lone
/// `0xBA` = `º`) reported as `ISO-8859-1`.
fn python_name(enc: &'static encoding_rs::Encoding, raw: &[u8]) -> String {
    let n = enc.name();
    if n == "windows-1252" {
        return if raw.iter().any(|b| (0x80..0xA0).contains(b)) {
            "Windows-1252".into()
        } else {
            "ISO-8859-1".into()
        };
    }
    let mapped = match n {
        "windows-874" => "cp874",
        "IBM866" => "cp866",
        "macintosh" => "mac-roman",
        "x-mac-cyrillic" => "mac-cyrillic",
        "Shift_JIS" => "cp932",
        "EUC-KR" => "cp949",
        "Big5" => "big5hkscs",
        "ISO-8859-8-I" => "iso8859-8",
        other => {
            if let Some(num) = other.strip_prefix("windows-") {
                return format!("Windows-{num}");
            }
            if let Some(num) = other.strip_prefix("ISO-8859-") {
                return format!("ISO-8859-{num}");
            }
            return other.to_string();
        }
    };
    mapped.to_string()
}

/// The `encoding_rs` label for a Python codec name that WHATWG does not
/// know under that name.
fn rs_label(name: &str) -> String {
    match norm(name).as_str() {
        "cp874" => "windows-874".into(),
        "mac-roman" | "macroman" | "mac" => "macintosh".into(),
        "mac-cyrillic" | "maccyrillic" => "x-mac-cyrillic".into(),
        "cp932" | "ms932" => "shift_jis".into(),
        "cp949" => "euc-kr".into(),
        "big5hkscs" | "big5-hkscs" => "big5".into(),
        "iso2022-jp" => "iso-2022-jp".into(),
        _ => name.trim().to_string(),
    }
}

/// `adhoc_test_encoding`: try `ascii`, `windows-1252` and `latin-1` on the
/// first read chunk of the file (Python decodes the first 8 KiB on
/// `readline()`), returning the first that decodes without error.
pub fn adhoc_test_encoding(raw: &[u8]) -> Option<String> {
    let chunk = &raw[..raw.len().min(8192)];
    for enc in ["ascii", "windows-1252", "latin-1"] {
        if decode(chunk, enc, EncodingErrors::Strict).is_ok() {
            return Some(enc.to_string());
        }
    }
    None
}

fn norm(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('_', "-")
}

// windows-1252 0x80..=0x9F (None = undefined in Python's cp1252 codec).
const CP1252_HIGH: [Option<char>; 32] = [
    Some('\u{20AC}'),
    None,
    Some('\u{201A}'),
    Some('\u{0192}'),
    Some('\u{201E}'),
    Some('\u{2026}'),
    Some('\u{2020}'),
    Some('\u{2021}'),
    Some('\u{02C6}'),
    Some('\u{2030}'),
    Some('\u{0160}'),
    Some('\u{2039}'),
    Some('\u{0152}'),
    None,
    Some('\u{017D}'),
    None,
    None,
    Some('\u{2018}'),
    Some('\u{2019}'),
    Some('\u{201C}'),
    Some('\u{201D}'),
    Some('\u{2022}'),
    Some('\u{2013}'),
    Some('\u{2014}'),
    Some('\u{02DC}'),
    Some('\u{2122}'),
    Some('\u{0161}'),
    Some('\u{203A}'),
    Some('\u{0153}'),
    None,
    Some('\u{017E}'),
    Some('\u{0178}'),
];

fn bad(errors: EncodingErrors, out: &mut String, enc: &str, pos: usize) -> Result<()> {
    match errors {
        EncodingErrors::Replace => {
            out.push('\u{FFFD}');
            Ok(())
        }
        EncodingErrors::Ignore => Ok(()),
        EncodingErrors::Strict => Err(LasError::Encoding(format!(
            "'{enc}' codec can't decode byte at position {pos}"
        ))),
    }
}

fn decode_single_byte(
    raw: &[u8],
    enc: &str,
    errors: EncodingErrors,
    map: impl Fn(u8) -> Option<char>,
) -> Result<String> {
    let mut out = String::with_capacity(raw.len());
    for (i, b) in raw.iter().enumerate() {
        match map(*b) {
            Some(c) => out.push(c),
            None => bad(errors, &mut out, enc, i)?,
        }
    }
    Ok(out)
}

fn decode_utf8(raw: &[u8], errors: EncodingErrors) -> Result<String> {
    match errors {
        EncodingErrors::Replace => Ok(String::from_utf8_lossy(raw).into_owned()),
        EncodingErrors::Strict => std::str::from_utf8(raw)
            .map(|s| s.to_string())
            .map_err(|e| LasError::Encoding(format!("'utf-8' codec can't decode: {e}"))),
        EncodingErrors::Ignore => {
            let mut out = String::new();
            let mut rest = raw;
            loop {
                match std::str::from_utf8(rest) {
                    Ok(s) => {
                        out.push_str(s);
                        break;
                    }
                    Err(e) => {
                        let (good, after) = rest.split_at(e.valid_up_to());
                        out.push_str(std::str::from_utf8(good).expect("valid"));
                        let skip = e.error_len().unwrap_or(after.len());
                        rest = &after[skip..];
                    }
                }
            }
            Ok(out)
        }
    }
}

fn decode_utf16(raw: &[u8], big_endian: bool, errors: EncodingErrors) -> Result<String> {
    let mut units = Vec::with_capacity(raw.len() / 2);
    let (pairs, remainder) = raw.as_chunks::<2>();
    for c in pairs {
        units.push(if big_endian {
            u16::from_be_bytes([c[0], c[1]])
        } else {
            u16::from_le_bytes([c[0], c[1]])
        });
    }
    let mut out = String::with_capacity(units.len());
    for (i, r) in char::decode_utf16(units.iter().copied()).enumerate() {
        match r {
            Ok(c) => out.push(c),
            Err(_) => bad(errors, &mut out, "utf-16", i * 2)?,
        }
    }
    if !remainder.is_empty() {
        bad(errors, &mut out, "utf-16", raw.len() - 1)?;
    }
    Ok(out)
}

/// Decode `raw` with a Python codec name (`"utf-8"`, `"utf-8-sig"`,
/// `"ascii"`, `"latin-1"`, `"windows-1252"`, `"utf-16"`, `"utf-16-le"`,
/// `"utf-16-be"`, …). Unknown names are looked up in `encoding_rs` by WHATWG
/// label.
pub fn decode(raw: &[u8], encoding: &str, errors: EncodingErrors) -> Result<String> {
    let n = norm(encoding);
    match n.as_str() {
        "utf-8" | "utf8" | "u8" | "utf" => decode_utf8(raw, errors),
        "utf-8-sig" | "utf8-sig" => {
            let body = raw.strip_prefix(UTF8_BOM).unwrap_or(raw);
            decode_utf8(body, errors)
        }
        "ascii" | "us-ascii" | "646" => {
            decode_single_byte(raw, "ascii", errors, |b| (b < 0x80).then_some(b as char))
        }
        "latin-1" | "latin1" | "iso-8859-1" | "iso8859-1" | "8859" | "cp819" | "l1"
        | "iso-ir-100" => decode_single_byte(raw, "latin-1", errors, |b| Some(b as char)),
        "windows-1252" | "cp1252" => decode_single_byte(raw, "cp1252", errors, |b| {
            if (0x80..0xA0).contains(&b) {
                CP1252_HIGH[(b - 0x80) as usize]
            } else {
                Some(b as char)
            }
        }),
        "utf-16" | "utf16" => {
            if let Some(body) = raw.strip_prefix(&[0xFF, 0xFE]) {
                decode_utf16(body, false, errors)
            } else if let Some(body) = raw.strip_prefix(&[0xFE, 0xFF]) {
                decode_utf16(body, true, errors)
            } else {
                decode_utf16(raw, false, errors)
            }
        }
        "utf-16-le" | "utf-16le" | "utf16le" => decode_utf16(raw, false, errors),
        "utf-16-be" | "utf-16be" | "utf16be" => decode_utf16(raw, true, errors),
        _ => {
            let enc = encoding_rs::Encoding::for_label(rs_label(encoding).as_bytes())
                .ok_or_else(|| LasError::Encoding(format!("unknown encoding: {encoding}")))?;
            let (text, had_errors) = enc.decode_without_bom_handling(raw);
            if had_errors {
                match errors {
                    EncodingErrors::Strict => {
                        return Err(LasError::Encoding(format!(
                            "'{encoding}' codec can't decode the input"
                        )))
                    }
                    EncodingErrors::Ignore => return Ok(text.replace('\u{FFFD}', "")),
                    EncodingErrors::Replace => {}
                }
            }
            Ok(text.into_owned())
        }
    }
}

/// Options controlling how bytes are decoded.
#[derive(Debug, Clone)]
pub struct DecodeOptions {
    /// Explicit encoding (overridden by a UTF-8 BOM, as in lasio).
    pub encoding: Option<String>,
    /// Error handling.
    pub encoding_errors: EncodingErrors,
    /// Auto-detect the encoding when none is given.
    pub autodetect_encoding: bool,
    /// Number of bytes to sample for detection (`None`/0 = whole file).
    pub autodetect_encoding_chars: Option<usize>,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        DecodeOptions {
            encoding: None,
            encoding_errors: EncodingErrors::Replace,
            autodetect_encoding: true,
            autodetect_encoding_chars: Some(4000),
        }
    }
}

/// Decode raw file bytes following `open_with_codecs`. Returns the text and
/// the encoding name that was used.
pub fn decode_file_bytes(raw: &[u8], opts: &DecodeOptions) -> Result<(String, Option<String>)> {
    let mut encoding = opts.encoding.clone();
    let mut autodetect = opts.autodetect_encoding;
    if raw.starts_with(UTF8_BOM) {
        encoding = Some("utf-8-sig".into());
        autodetect = false;
    }
    if autodetect && encoding.is_none() {
        let sample = match opts.autodetect_encoding_chars {
            Some(n) if n > 0 => &raw[..raw.len().min(n)],
            _ => raw,
        };
        encoding = if sample.len() < raw.len() {
            detect_encoding_sample(sample, false)
        } else {
            detect_encoding(sample)
        };
    }
    if encoding.is_none() {
        encoding = adhoc_test_encoding(raw);
        if let Some(e) = &encoding {
            log::info!(
                "{e} was found by ad hoc to work but note it might not be the correct encoding"
            );
        }
    }
    let enc = encoding.clone().unwrap_or_else(|| "utf-8".into());
    let text = decode(raw, &enc, opts.encoding_errors)?;
    Ok((text, encoding))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_basic() {
        assert_eq!(detect_encoding(b"abc").as_deref(), Some("ascii"));
        assert_eq!(detect_encoding("é".as_bytes()).as_deref(), Some("utf-8"));
        assert_eq!(
            detect_encoding(&[0x61, 0xE9, 0x62]).as_deref(),
            Some("ISO-8859-1")
        );
        assert_eq!(detect_encoding(&[]), None);
    }

    #[test]
    fn decode_cp1252_undefined_is_error_strict() {
        assert!(decode(&[0x81], "windows-1252", EncodingErrors::Strict).is_err());
        assert_eq!(
            decode(&[0x80], "windows-1252", EncodingErrors::Strict).unwrap(),
            "\u{20AC}"
        );
    }
}
