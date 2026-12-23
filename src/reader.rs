//! Low-level parsing routines (`lasio.reader`).
//!
//! The functions here operate on the decoded file split into lines (Python
//! universal-newline semantics). Line numbers are zero-based, as in lasio.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::defaults::{self, NullSub, Order};
use crate::error::{LasError, Result};
use crate::items::{CurveItem, HeaderItem, SectionItems};
use crate::pyfmt::{float_repr, parse_float, parse_int, py_strip};
use crate::value::{CurveData, DType, Value};

// ---------------------------------------------------------------------------
// Regex helpers
// ---------------------------------------------------------------------------

fn regex_cache() -> &'static Mutex<HashMap<String, Arc<fancy_regex::Regex>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<fancy_regex::Regex>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Compile (and cache) a regex with Python `re` compatible syntax.
pub(crate) fn cached_regex(pattern: &str) -> Result<Arc<fancy_regex::Regex>> {
    let mut cache = regex_cache().lock().expect("regex cache poisoned");
    if let Some(r) = cache.get(pattern) {
        return Ok(r.clone());
    }
    let r = Arc::new(
        fancy_regex::Regex::new(pattern)
            .map_err(|e| LasError::Value(format!("invalid regex {pattern:?}: {e}")))?,
    );
    cache.insert(pattern.to_string(), r.clone());
    Ok(r)
}

fn sow_regex() -> &'static regex::Regex {
    static R: OnceLock<regex::Regex> = OnceLock::new();
    R.get_or_init(|| regex::Regex::new(r#"([^\s"']+)|"([^"]*)"|'([^']*)'"#).expect("sow"))
}

fn sot_regex() -> &'static regex::Regex {
    static R: OnceLock<regex::Regex> = OnceLock::new();
    R.get_or_init(|| regex::Regex::new(r#"([^\t"']+)|"([^"]*)"|'([^']*)'"#).expect("sot"))
}

fn comma_decimal_regex() -> &'static regex::Regex {
    static R: OnceLock<regex::Regex> = OnceLock::new();
    R.get_or_init(|| regex::Regex::new(r"(\d),(\d)").expect("comma"))
}

fn findall_join(re: &regex::Regex, line: &str) -> Vec<String> {
    re.captures_iter(line)
        .map(|c| {
            (1..=3)
                .filter_map(|i| c.get(i).map(|m| m.as_str()))
                .collect::<String>()
        })
        .collect()
}

/// Split a data line on whitespace, honouring single/double quoted strings
/// (`split_on_whitespace` / `sow_regex.findall`).
pub fn split_on_whitespace(line: &str) -> Vec<String> {
    findall_join(sow_regex(), line)
}

/// Split a data line on tabs, honouring quoted strings.
pub fn split_on_tabs(line: &str) -> Vec<String> {
    findall_join(sot_regex(), line)
}

/// Split a data line on commas (no quote handling, as in lasio).
pub fn split_on_comma(line: &str) -> Vec<String> {
    line.split(',').map(String::from).collect()
}

/// The data-line splitter chosen from the ~Version `DLM` item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delimiter {
    /// `SPACE` (default)
    Space,
    /// `TAB`
    Tab,
    /// `COMMA`
    Comma,
}

impl Delimiter {
    /// `define_line_splitter`: map a `DLM` value to a splitter.
    pub fn from_dlm(value: &Value) -> Result<Delimiter> {
        match value {
            Value::Str(s) if s == "SPACE" => Ok(Delimiter::Space),
            Value::Str(s) if s == "TAB" => Ok(Delimiter::Tab),
            Value::Str(s) if s == "COMMA" => Ok(Delimiter::Comma),
            other => Err(LasError::Key(format!(
                "unsupported DLM delimiter {other:?} (expected SPACE, TAB or COMMA)"
            ))),
        }
    }

    /// Split a line.
    pub fn split(&self, line: &str) -> Vec<String> {
        match self {
            Delimiter::Space => split_on_whitespace(line),
            Delimiter::Tab => split_on_tabs(line),
            Delimiter::Comma => split_on_comma(line),
        }
    }
}

// ---------------------------------------------------------------------------
// Lines and sections
// ---------------------------------------------------------------------------

/// Split text into lines with Python universal-newline semantics
/// (`\n`, `\r\n` and `\r` all end a line; terminators are removed).
pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => lines.push(std::mem::take(&mut cur)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Position of a section in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionPosition {
    /// Line number of the `~` title line.
    pub first_line: usize,
    /// Last line number of the section (for the final section this is the
    /// number of lines in the file, as in lasio).
    pub last_line: usize,
    /// The stripped title line, starting with `~`.
    pub title: String,
}

/// `find_sections_in_file`
pub fn find_sections(lines: &[String]) -> Vec<SectionPosition> {
    let mut starts: Vec<(usize, String)> = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    for (line_no, line) in lines.iter().enumerate() {
        let sline = py_strip(line);
        if sline.starts_with('~') {
            starts.push((line_no, sline.to_string()));
            if starts.len() > 1 {
                ends.push(line_no - 1);
            }
        }
    }
    ends.push(lines.len());
    starts
        .into_iter()
        .zip(ends)
        .map(|((first_line, title), last_line)| SectionPosition {
            first_line,
            last_line,
            title,
        })
        .collect()
}

/// The kind of a section, from its title (`determine_section_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionType {
    /// `~A…` or `~Log_Data`.
    Data,
    /// `~O…` free text.
    HeaderOther,
    /// LAS 3.0 `~…_Data` sections.
    Las3Data,
    /// All other sections (mnemonic lines).
    HeaderItems,
}

/// `determine_section_type`
pub fn determine_section_type(title: &str) -> SectionType {
    let stitle = py_strip(title);
    if stitle.starts_with("~A") || stitle.contains("~Log_Data") {
        SectionType::Data
    } else if stitle.starts_with("~O") {
        SectionType::HeaderOther
    } else if stitle.to_lowercase().contains("_data") {
        SectionType::Las3Data
    } else {
        SectionType::HeaderItems
    }
}

// ---------------------------------------------------------------------------
// Header lines
// ---------------------------------------------------------------------------

/// The fields of a parsed header line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeaderLine {
    /// Mnemonic.
    pub name: String,
    /// Unit.
    pub unit: String,
    /// Value (unparsed).
    pub value: String,
    /// Description.
    pub descr: String,
}

/// `configure_metadata_patterns`: the regular expressions used to parse a
/// header line, in the order they are tried.
pub fn configure_metadata_patterns(line: &str, section_name: Option<&str>) -> Vec<String> {
    let mut name_re = r"\.?(?P<name>[^.]*)\.";
    let mut value_re = r"(?P<value>.*):";
    let mut desc_re = r"(?P<descr>.*)";
    let mut unit_re = r"(?P<unit>([0-9]+\s)?[^\s]*)";

    let name_missing_period_re = r"(?P<name>[^:]*):";
    let value_missing_period_re = r"(?P<value>.*)";
    let value_without_colon_delimiter_re = r"(?P<value>[^:]*)";
    let mut value_with_time_colon_re =
        r"(?P<value>.*?)(?:(?<!( [0-2][0-3]| hh| HH)):(?!([0-5][0-9]|mm|MM)))";
    let name_with_dots_re = r"\.?(?P<name>[^.].*[.])\.";

    let is_curves = section_name == Some("Curves");

    if let Some(colon) = line.find(':') {
        if !line[..colon].contains('.') {
            name_re = name_missing_period_re;
            value_re = value_missing_period_re;
            desc_re = "";
            unit_re = "";
            value_with_time_colon_re = value_missing_period_re;
        }
    }

    if !line.contains(':') {
        value_re = value_without_colon_delimiter_re;
        desc_re = "";
        if line.contains("..") && is_curves {
            name_re = name_with_dots_re;
        }
    } else {
        static DD: OnceLock<regex::Regex> = OnceLock::new();
        let dd = DD.get_or_init(|| regex::Regex::new(r"[^ ]\.\.").expect("dd"));
        if dd.is_match(line) && is_curves {
            let double_dot = line.find("..").expect("found");
            let desc_colon = line.rfind(':').expect("colon");
            if double_dot < desc_colon {
                name_re = name_with_dots_re;
            }
        }
    }

    let mut patterns = Vec::new();
    if section_name == Some("Parameter") {
        patterns.push(format!(
            "{name_re}{unit_re}{value_with_time_colon_re}{desc_re}"
        ));
    }
    patterns.push(format!("{name_re}{unit_re}{value_re}{desc_re}"));
    patterns
}

/// `read_header_line`: parse `name.unit value : descr`.
///
/// `pattern` overrides the automatically configured patterns (Python `re`
/// syntax, matched at the start of the line). Returns a `Header` error if no
/// pattern matches (lasio raises inside the parser and converts that to
/// `LASHeaderError`).
pub fn read_header_line(
    line: &str,
    pattern: Option<&str>,
    section_name: Option<&str>,
) -> Result<HeaderLine> {
    let patterns = match pattern {
        Some(p) => vec![p.to_string()],
        None => configure_metadata_patterns(line, section_name),
    };
    for p in patterns {
        let re = cached_regex(&format!("^(?:{p})"))?;
        let caps = re
            .captures(line)
            .map_err(|e| LasError::Header(format!("regex error: {e}")))?;
        if let Some(caps) = caps {
            let mut d = HeaderLine::default();
            for key in ["name", "unit", "value", "descr"] {
                let v = caps.name(key).map(|m| m.as_str()).unwrap_or("");
                let mut v = py_strip(v).to_string();
                if key == "unit" && v.ends_with('.') {
                    v = v.trim_matches('.').to_string();
                }
                match key {
                    "name" => d.name = v,
                    "unit" => d.unit = v,
                    "value" => d.value = v,
                    _ => d.descr = v,
                }
            }
            return Ok(d);
        }
    }
    Err(LasError::Header(format!(
        "could not parse header line {line:?}"
    )))
}

/// `SectionParser.num`: parse a header value into an int or finite float,
/// otherwise return the original string. A comma decimal mark between two
/// digits is accepted.
pub fn num(x: &str) -> Value {
    let replaced = comma_decimal_regex().replace_all(x, "${1}.${2}");
    if let Some(i) = parse_int(&replaced) {
        return Value::Int(i);
    }
    match parse_float(&replaced) {
        Some(f) if f.is_finite() => Value::Float(f),
        _ => Value::Str(x.to_string()),
    }
}

/// `SectionParser.num` applied to an arbitrary value (non-strings are
/// returned unchanged, except floats which numpy would truncate to int).
pub fn num_value(x: &Value) -> Value {
    match x {
        Value::Str(s) => num(s),
        Value::Float(f) if f.is_finite() => Value::Int(f.trunc() as i64),
        other => other.clone(),
    }
}

/// `SectionParser.strip_brackets`
pub fn strip_brackets(x: &str) -> String {
    let x = py_strip(x);
    let chars: Vec<char> = x.chars().collect();
    if chars.len() >= 2 {
        let (a, b) = (chars[0], chars[chars.len() - 1]);
        if (a == '[' && b == ']') || (a == '(' && b == ')') {
            return chars[1..chars.len() - 1].iter().collect();
        }
    }
    x.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParserFunc {
    Metadata,
    Curves,
    Params,
}

/// `SectionParser`: turns parsed header lines into items according to the
/// section type and LAS version.
#[derive(Debug, Clone)]
pub struct SectionParser {
    func: ParserFunc,
    /// Canonical section name ("Curves", "Parameter", "Well", "Version") or
    /// the title for other sections.
    pub section_name2: String,
    default_order: Order,
    orders: HashMap<String, Order>,
}

impl SectionParser {
    /// Create a parser for a section title and LAS version. Fails (lasio:
    /// `KeyError`) if the version is not one lasio knows (1.0, 1.2, 2.0, 2.1,
    /// 3.0).
    pub fn new(title: &str, version: &Value) -> Result<SectionParser> {
        let upper = title.to_uppercase();
        let is_like_las3 = ["_DATA", "_PARAMETER", "_DEFINITION"]
            .iter()
            .any(|s| upper.contains(s));
        let v3 = version.as_f64() == Some(3.0);
        let (func, name2) = if v3 && is_like_las3 {
            (ParserFunc::Metadata, title.to_string())
        } else if upper.starts_with("~C") {
            (ParserFunc::Curves, "Curves".to_string())
        } else if upper.starts_with("~P") {
            (ParserFunc::Params, "Parameter".to_string())
        } else if upper.starts_with("~W") {
            (ParserFunc::Metadata, "Well".to_string())
        } else if upper.starts_with("~V") {
            (ParserFunc::Metadata, "Version".to_string())
        } else {
            log::info!("Unknown section name {upper}");
            (ParserFunc::Metadata, title.to_string())
        };
        let vkey = defaults::version_key(version)
            .ok_or_else(|| LasError::Key(format!("LAS version {version:?} is not supported")))?;
        let mut parser = SectionParser {
            func,
            section_name2: name2,
            default_order: Order::ValueDescr,
            orders: HashMap::new(),
        };
        if let Some((default, exceptions)) = defaults::section_orders(vkey, &parser.section_name2) {
            parser.default_order = default;
            for (m, o) in exceptions {
                parser.orders.insert(m.to_string(), o);
            }
        }
        Ok(parser)
    }

    /// True if this parser produces curve items.
    pub fn is_curves(&self) -> bool {
        self.func == ParserFunc::Curves
    }

    fn metadata(&self, keys: HeaderLine) -> HeaderItem {
        let order = self
            .orders
            .get(&keys.name)
            .copied()
            .unwrap_or(self.default_order);
        let (value, descr) = match order {
            Order::ValueDescr => (keys.value, keys.descr),
            Order::DescrValue => (keys.descr, keys.value),
        };
        let upper = keys.name.to_uppercase();
        let value = if upper == "API" || upper == "UWI" {
            Value::Str(value)
        } else {
            num(&value)
        };
        HeaderItem::new(keys.name, strip_brackets(&keys.unit), value, descr)
    }

    fn params(&self, keys: HeaderLine) -> HeaderItem {
        HeaderItem::new(
            keys.name,
            strip_brackets(&keys.unit),
            num(&keys.value),
            keys.descr,
        )
    }

    fn curves(&self, keys: HeaderLine) -> CurveItem {
        CurveItem::new(
            keys.name,
            strip_brackets(&keys.unit),
            Value::Str(keys.value),
            keys.descr,
            CurveData::default(),
        )
    }
}

/// How to transform header mnemonics while reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MnemonicCase {
    /// Keep the case as written (case-sensitive look-ups).
    Preserve,
    /// Convert to upper case (lasio's default; case-insensitive look-ups).
    #[default]
    Upper,
    /// Convert to lower case (case-insensitive look-ups).
    Lower,
}

/// A parsed header section: either curve items or plain header items.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedSection {
    /// Items from a non-curve section.
    Header(SectionItems<HeaderItem>),
    /// Items from a ~Curve section.
    Curves(SectionItems<CurveItem>),
}

impl ParsedSection {
    /// True if an item with this mnemonic is present.
    pub fn contains(&self, mnemonic: &str) -> bool {
        match self {
            ParsedSection::Header(s) => s.contains(mnemonic),
            ParsedSection::Curves(s) => s.contains(mnemonic),
        }
    }

    /// Value of the item with this mnemonic.
    pub fn value_of(&self, mnemonic: &str) -> Option<Value> {
        match self {
            ParsedSection::Header(s) => s.get(mnemonic).map(|i| i.value.clone()),
            ParsedSection::Curves(s) => s.get(mnemonic).map(|i| i.value.clone()),
        }
    }

    /// Convert to header items (curve data is dropped).
    pub fn into_header(self) -> SectionItems<HeaderItem> {
        match self {
            ParsedSection::Header(s) => s,
            ParsedSection::Curves(s) => {
                let t = s.mnemonic_transforms;
                let mut out: SectionItems<HeaderItem> = s
                    .into_vec()
                    .into_iter()
                    .map(|c| {
                        let mut h = HeaderItem::new(
                            c.original_mnemonic().to_string(),
                            c.unit.clone(),
                            c.value.clone(),
                            c.descr.clone(),
                        );
                        h.set_session_mnemonic_only(c.mnemonic().to_string());
                        h
                    })
                    .collect();
                out.mnemonic_transforms = t;
                out
            }
        }
    }

    /// Convert to curve items (header items get empty data).
    pub fn into_curves(self) -> SectionItems<CurveItem> {
        match self {
            ParsedSection::Curves(s) => s,
            ParsedSection::Header(s) => {
                let t = s.mnemonic_transforms;
                let mut out: SectionItems<CurveItem> = s
                    .into_vec()
                    .into_iter()
                    .map(CurveItem::from_header_item)
                    .collect();
                out.mnemonic_transforms = t;
                out
            }
        }
    }
}

/// `parse_header_items_section`
pub fn parse_header_items_section(
    lines: &[String],
    line_nos: (usize, usize),
    version: &Value,
    ignore_header_errors: bool,
    mnemonic_case: MnemonicCase,
    ignore_comments: &[String],
) -> Result<ParsedSection> {
    let (first, last) = line_nos;
    let title = lines
        .get(first)
        .map(|l| py_strip(l))
        .unwrap_or("")
        .to_string();
    let parser = SectionParser::new(&title, version)?;
    let transforms = mnemonic_case != MnemonicCase::Preserve;
    let mut header: SectionItems<HeaderItem> = SectionItems::new();
    let mut curves: SectionItems<CurveItem> = SectionItems::new();
    header.mnemonic_transforms = transforms;
    curves.mnemonic_transforms = transforms;

    let mut line_no = first;
    for raw in lines.iter().skip(first + 1) {
        line_no += 1;
        let line = py_strip(raw);
        if line.is_empty() {
            // empty, ignoring
        } else if ignore_comments
            .iter()
            .any(|c| line.chars().next().map(|f| c.as_str() == f.to_string()) == Some(true))
        {
            // comment, ignoring
        } else {
            if line.starts_with('~') {
                break;
            }
            match read_header_line(line, None, Some(&parser.section_name2)) {
                Err(_) => {
                    let message = format!("Line {} (section {}): \"{}\"", line_no + 1, title, line);
                    if ignore_header_errors {
                        log::warn!("{message}");
                    } else {
                        return Err(LasError::Header(message));
                    }
                }
                Ok(mut values) => {
                    match mnemonic_case {
                        MnemonicCase::Upper => values.name = values.name.to_uppercase(),
                        MnemonicCase::Lower => values.name = values.name.to_lowercase(),
                        MnemonicCase::Preserve => {}
                    }
                    match parser.func {
                        ParserFunc::Curves => curves.append(parser.curves(values)),
                        ParserFunc::Params => header.append(parser.params(values)),
                        ParserFunc::Metadata => header.append(parser.metadata(values)),
                    }
                }
            }
        }
        if line_no == last {
            break;
        }
    }
    Ok(if parser.is_curves() {
        ParsedSection::Curves(curves)
    } else {
        ParsedSection::Header(header)
    })
}

/// Free-text section contents (the ~Other section loop in `LASFile.read`).
pub fn read_other_section(lines: &[String], first: usize, last: usize) -> String {
    let mut line_no = first;
    let mut contents: Vec<String> = Vec::new();
    for line in lines.iter().skip(first) {
        if line.starts_with('~') && line_no == last {
            break;
        }
        if line.starts_with('~') {
            continue;
        }
        line_no += 1;
        contents.push(py_strip(line).to_string());
        if line_no == last {
            break;
        }
    }
    contents.join("\n")
}

// ---------------------------------------------------------------------------
// Read and null policies
// ---------------------------------------------------------------------------

/// A regex substitution applied to each data line before splitting.
#[derive(Debug, Clone)]
pub struct Substitution {
    /// Pattern (Python `re` syntax, compiled with `fancy-regex`).
    pub pattern: String,
    /// Replacement (Rust `regex` syntax, e.g. `${1}`).
    pub replacement: String,
    regex: Arc<fancy_regex::Regex>,
}

impl PartialEq for Substitution {
    fn eq(&self, other: &Self) -> bool {
        self.pattern == other.pattern && self.replacement == other.replacement
    }
}

impl Substitution {
    /// Compile a substitution.
    pub fn new(pattern: &str, replacement: &str) -> Result<Substitution> {
        Ok(Substitution {
            pattern: pattern.to_string(),
            replacement: replacement.to_string(),
            regex: cached_regex(pattern)?,
        })
    }

    /// Apply to a line (`re.sub`).
    pub fn apply(&self, line: &str) -> String {
        self.regex
            .replace_all(line, self.replacement.as_str())
            .into_owned()
    }
}

/// A read or null policy: either a named policy or an explicit list.
#[derive(Debug, Clone, PartialEq)]
pub enum Policy {
    /// A named policy, e.g. `"default"`, `"strict"`, `"common"`,
    /// `"aggressive"`, `"all"`, `"none"`, `"numbers-only"`.
    Named(String),
    /// An explicit list of substitution keys, numbers and regexes. An empty
    /// list disables all substitutions (lasio's `read_policy=()`).
    Items(Vec<PolicyItem>),
}

impl Policy {
    /// A named policy.
    pub fn named(name: &str) -> Policy {
        Policy::Named(name.to_string())
    }

    /// No substitutions.
    pub fn none() -> Policy {
        Policy::Items(Vec::new())
    }

    /// True if this is the named policy `name`.
    pub fn is_named(&self, name: &str) -> bool {
        matches!(self, Policy::Named(n) if n == name)
    }
}

impl From<&str> for Policy {
    fn from(s: &str) -> Self {
        Policy::Named(s.to_string())
    }
}

/// One element of an explicit policy list.
#[derive(Debug, Clone, PartialEq)]
pub enum PolicyItem {
    /// A key of `READ_SUBS` / `NULL_SUBS`, e.g. `"run-on(-)"`, `"9999"`,
    /// `"NULL"`, `"-"`.
    Key(String),
    /// A numeric value to replace with NaN.
    Number(f64),
    /// A regex substitution (Python-syntax pattern, Rust-syntax
    /// replacement), e.g. `("ERR", " NaN ")`.
    Regex(String, String),
}

impl From<&str> for PolicyItem {
    fn from(s: &str) -> Self {
        PolicyItem::Key(s.to_string())
    }
}
impl From<f64> for PolicyItem {
    fn from(x: f64) -> Self {
        PolicyItem::Number(x)
    }
}
impl From<i64> for PolicyItem {
    fn from(x: i64) -> Self {
        PolicyItem::Number(x as f64)
    }
}
impl From<(&str, &str)> for PolicyItem {
    fn from(x: (&str, &str)) -> Self {
        PolicyItem::Regex(x.0.to_string(), x.1.to_string())
    }
}

/// The resolved substitutions for a read.
#[derive(Debug, Clone, Default)]
pub struct Substitutions {
    /// Regex substitutions, in application order.
    pub regexp_subs: Vec<Substitution>,
    /// Numeric values replaced by NaN.
    pub numerical_subs: Vec<f64>,
    /// Whether the file's ~Well NULL value should be replaced by NaN.
    pub version_null: bool,
}

fn expand_key(
    typ: &str,
    key: &str,
    out_regex: &mut Vec<Substitution>,
    out_num: &mut Vec<f64>,
    version_null: &mut bool,
) -> Result<bool> {
    if typ == "read" {
        if let Some(subs) = defaults::read_subs(key) {
            for s in subs {
                out_regex.push(Substitution::new(s.pattern, s.replacement)?);
            }
            return Ok(true);
        }
        Ok(false)
    } else {
        if let Some(subs) = defaults::null_subs(key) {
            for s in subs {
                match s {
                    NullSub::VersionNull => *version_null = true,
                    NullSub::Number(n) => out_num.push(n),
                    NullSub::Regex(d) => {
                        out_regex.push(Substitution::new(d.pattern, d.replacement)?)
                    }
                }
            }
            return Ok(true);
        }
        Ok(false)
    }
}

/// `get_substitutions`: resolve read and null policies.
pub fn get_substitutions(read_policy: &Policy, null_policy: &Policy) -> Result<Substitutions> {
    let mut out = Substitutions::default();
    for (typ, policy) in [("read", read_policy), ("null", null_policy)] {
        match policy {
            Policy::Named(name) => {
                let keys = if typ == "read" {
                    defaults::read_policy(name)
                } else {
                    defaults::null_policy(name)
                }
                .ok_or_else(|| LasError::Value(format!("unknown {typ} policy {name:?}")))?;
                for key in keys {
                    // Unknown keys inside a named policy are skipped (lasio:
                    // `if sub in subs`).
                    expand_key(
                        typ,
                        key,
                        &mut out.regexp_subs,
                        &mut out.numerical_subs,
                        &mut out.version_null,
                    )?;
                }
            }
            Policy::Items(items) => {
                for item in items {
                    match item {
                        PolicyItem::Key(k) => {
                            let found = expand_key(
                                typ,
                                k,
                                &mut out.regexp_subs,
                                &mut out.numerical_subs,
                                &mut out.version_null,
                            )?;
                            if !found {
                                // lasio's `else: all_subs.append(item)`: an
                                // unknown key is carried along but has no
                                // effect. Not an error.
                                log::warn!("ignoring unknown {typ} substitution key {k:?}");
                            }
                        }
                        PolicyItem::Number(n) => out.numerical_subs.push(*n),
                        PolicyItem::Regex(p, r) => out.regexp_subs.push(Substitution::new(p, r)?),
                    }
                }
            }
        }
    }
    Ok(out)
}

fn hyphen_subs() -> Vec<(String, String)> {
    defaults::HYPHEN_SUBS
        .iter()
        .flat_map(|k| defaults::read_subs(k).unwrap_or_default())
        .map(|s| (s.pattern.to_string(), s.replacement.to_string()))
        .collect()
}

// ---------------------------------------------------------------------------
// Data section
// ---------------------------------------------------------------------------

/// `inspect_data_section`: count the columns in the first lines of a data
/// section. Mirrors lasio's file-cursor behaviour: reading starts at
/// `cursor` (the first line read is treated as the title) and the returned
/// cursor is where reading stopped.
///
/// Returns `(n_columns or -1, recommended substitutions, new cursor)`.
pub fn inspect_data_section(
    lines: &[String],
    cursor: usize,
    line_nos: (usize, usize),
    regexp_subs: &[Substitution],
    ignore_data_comments: &str,
) -> (i64, Vec<Substitution>, usize) {
    let mut pos = cursor;
    if pos < lines.len() {
        pos += 1; // title line
    }
    let mut line_no = line_nos.0;
    let mut item_counts: Vec<usize> = Vec::new();
    let mut hyphen_count = 0usize;
    let mut i = 0usize;
    while pos < lines.len() {
        let raw = &lines[pos];
        pos += 1;
        line_no += 1;
        let mut line = py_strip(raw).to_string();
        if line.contains('-') {
            hyphen_count += 1;
        }
        if line.starts_with(ignore_data_comments) {
            i += 1;
            continue;
        }
        for sub in regexp_subs {
            line = sub.apply(&line);
        }
        item_counts.push(split_on_whitespace(&line).len());
        if line_no == line_nos.1 || i >= 20 {
            break;
        }
        i += 1;
    }

    let mut recommended: Vec<Substitution> = regexp_subs.to_vec();
    if hyphen_count == item_counts.len() {
        log::debug!(
            "Found a hyphen in every line of the sample data section ({} lines)",
            item_counts.len()
        );
        let hs = hyphen_subs();
        recommended.retain(|s| {
            !hs.iter()
                .any(|(p, r)| *p == s.pattern && *r == s.replacement)
        });
    }
    let first = item_counts.first().copied();
    let n = match first {
        Some(n) if item_counts.iter().all(|c| *c == n) => n as i64,
        _ => -1,
    };
    (n, recommended, pos)
}

/// Requested data types for curves (`dtypes` argument).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum DTypes {
    /// Float if the first row's value parses as a float, else string
    /// (lasio's default `"auto"`).
    #[default]
    Auto,
    /// One dtype per column, in order.
    List(Vec<DType>),
    /// By curve mnemonic; unspecified curves are converted to float.
    Map(HashMap<String, DType>),
    /// No conversion: every column stays a string (`dtypes=False`).
    NoConversion,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
}

fn tok_string(t: &Tok) -> String {
    match t {
        Tok::Num(f) => float_repr(*f),
        Tok::Str(s) => s.clone(),
    }
}

/// Parameters for [`read_data_section_normal`].
#[derive(Debug, Clone)]
pub struct NormalEngineParams<'a> {
    /// Regex substitutions.
    pub regexp_subs: &'a [Substitution],
    /// Numeric values replaced by NaN.
    pub value_null_subs: &'a [f64],
    /// Data-section comment prefix.
    pub ignore_data_comments: &'a str,
    /// Expected number of columns.
    pub n_columns: i64,
    /// Column dtypes (`Map` must already be resolved to `List`).
    pub dtypes: &'a DTypes,
    /// Line splitter.
    pub delimiter: Delimiter,
}

/// `read_data_section_iterative_normal_engine`: read a data section into
/// columns, applying substitutions, NULL replacement and dtype conversion.
///
/// Difference from lasio: reading always stops at the end of the section.
/// lasio continues into the following section when the section's last line
/// is blank or a comment.
pub fn read_data_section_normal(
    lines: &[String],
    line_nos: (usize, usize),
    p: &NormalEngineParams<'_>,
) -> Result<Vec<CurveData>> {
    let (first, last) = line_nos;
    let mut toks: Vec<Tok> = Vec::new();
    let end = last.min(lines.len().saturating_sub(1));
    for raw in lines.iter().take(end + 1).skip(first + 1) {
        let mut line = py_strip(raw).to_string();
        if line.starts_with(p.ignore_data_comments) {
            continue;
        }
        for sub in p.regexp_subs {
            line = sub.apply(&line);
        }
        let line = line.replace('\u{1a}', "");
        if line.is_empty() {
            continue;
        }
        for item in p.delimiter.split(&line) {
            match parse_float(&item) {
                Some(f) => toks.push(Tok::Num(f)),
                None => toks.push(Tok::Str(item)),
            }
        }
    }

    let all_numeric = toks.iter().all(|t| matches!(t, Tok::Num(_)));
    if all_numeric {
        for t in toks.iter_mut() {
            if let Tok::Num(f) = t {
                if p.value_null_subs.contains(f) {
                    *f = f64::NAN;
                }
            }
        }
    }

    let mut n_columns = p.n_columns;
    if toks.is_empty() {
        log::warn!("Data section is empty therefore setting n_columns to zero");
        n_columns = 0;
    }
    if n_columns <= 0 {
        if !toks.is_empty() && *p.dtypes == DTypes::Auto {
            // lasio: the 1-D array is indexed as 2-D for dtype detection.
            return Err(LasError::Index(
                "too many indices for array: data present but no columns expected \
                 (no curve definitions and an inconsistent column count)"
                    .into(),
            ));
        }
        return Ok(Vec::new());
    }
    let ncols = n_columns as usize;
    if !toks.len().is_multiple_of(ncols) {
        return Err(LasError::Data(format!(
            "Cannot reshape ~A data size ({},) into {} columns",
            toks.len(),
            ncols
        )));
    }
    let nrows = toks.len() / ncols;

    let dtypes: Vec<Option<DType>> = match p.dtypes {
        DTypes::Auto => (0..ncols)
            .map(|c| {
                Some(if all_numeric {
                    DType::Float
                } else {
                    match &toks[c] {
                        Tok::Num(_) => DType::Float,
                        Tok::Str(s) => {
                            if parse_float(s).is_some() {
                                DType::Float
                            } else {
                                DType::Str
                            }
                        }
                    }
                })
            })
            .collect(),
        DTypes::NoConversion => vec![Some(DType::Str); ncols],
        DTypes::List(list) => {
            if list.len() < ncols {
                return Err(LasError::Index(format!(
                    "dtypes list has {} entries but the data has {} columns",
                    list.len(),
                    ncols
                )));
            }
            list.iter().take(ncols).map(|d| Some(*d)).collect()
        }
        DTypes::Map(_) => {
            return Err(LasError::Value(
                "dtypes map must be resolved before reading".into(),
            ))
        }
    };

    let mut columns = Vec::with_capacity(ncols);
    for (c, dtype) in dtypes.into_iter().enumerate() {
        let col: Vec<&Tok> = (0..nrows).map(|r| &toks[r * ncols + c]).collect();
        let dtype = dtype.expect("dtype");
        let data = if all_numeric {
            let v: Vec<f64> = col
                .iter()
                .map(|t| match t {
                    Tok::Num(f) => *f,
                    Tok::Str(_) => unreachable!(),
                })
                .collect();
            match dtype {
                DType::Float => CurveData::Float(v),
                DType::Str => CurveData::Float(v).to_string_vec().into(),
                DType::Int => CurveData::Int(CurveData::Float(v).to_i64_vec().expect("int")),
            }
        } else {
            let strs: Vec<String> = col.iter().map(|t| tok_string(t)).collect();
            match dtype {
                DType::Str => CurveData::Str(strs),
                DType::Float => match strs
                    .iter()
                    .map(|s| parse_float(s))
                    .collect::<Option<Vec<f64>>>()
                {
                    Some(v) => CurveData::Float(v),
                    None => {
                        log::warn!("Could not convert curve #{c} to float");
                        CurveData::Str(strs)
                    }
                },
                DType::Int => match strs
                    .iter()
                    .map(|s| parse_int(s))
                    .collect::<Option<Vec<i64>>>()
                {
                    Some(v) => CurveData::Int(v),
                    None => {
                        log::warn!("Could not convert curve #{c} to int");
                        CurveData::Str(strs)
                    }
                },
            }
        };
        columns.push(data);
    }
    Ok(columns)
}

/// Fast path equivalent to lasio's "numpy" engine (`numpy.genfromtxt`):
/// whitespace-separated numeric data, `#` starts a comment anywhere on a
/// line, blank lines are skipped. Returns `None` whenever genfromtxt would
/// fail (non-numeric token, ragged rows), in which case lasio falls back to
/// the normal engine.
///
/// Differences from lasio: the row limit is the section end (lasio's
/// `max_rows` drops the last row of a data section that is followed by
/// another section), and a single data row followed by blank lines is not
/// mis-shaped.
pub fn read_data_section_fast(
    lines: &[String],
    line_nos: (usize, usize),
) -> Option<Vec<CurveData>> {
    let (first, last) = line_nos;
    let end = last.min(lines.len().saturating_sub(1));
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut ncols: Option<usize> = None;
    for raw in lines.iter().take(end + 1).skip(first + 1) {
        let content = raw.split('#').next().unwrap_or("");
        let mut row = Vec::new();
        for tok in content
            .split(crate::pyfmt::is_py_space)
            .filter(|t| !t.is_empty())
        {
            row.push(parse_float(tok)?);
        }
        if row.is_empty() {
            continue;
        }
        match ncols {
            None => ncols = Some(row.len()),
            Some(n) if n != row.len() => return None,
            _ => {}
        }
        rows.push(row);
    }
    let ncols = ncols.unwrap_or(0);
    Some(
        (0..ncols)
            .map(|c| CurveData::Float(rows.iter().map(|r| r[c]).collect()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sow_splits_quotes() {
        assert_eq!(
            split_on_whitespace(r#"1 "pick gamma" 'x y' z"#),
            vec!["1", "pick gamma", "x y", "z"]
        );
    }

    #[test]
    fn universal_newlines() {
        assert_eq!(split_lines("a\r\nb\rc\nd"), vec!["a", "b", "c", "d"]);
        assert_eq!(split_lines("a\n"), vec!["a"]);
        assert_eq!(split_lines("a\n\n"), vec!["a", ""]);
    }

    #[test]
    fn num_rules() {
        assert_eq!(num("2"), Value::Int(2));
        assert_eq!(num("2.0"), Value::Float(2.0));
        assert_eq!(num("1,5"), Value::Float(1.5));
        assert_eq!(num("abc"), Value::Str("abc".into()));
        assert_eq!(num("inf"), Value::Str("inf".into()));
        assert_eq!(num(""), Value::Str("".into()));
    }
}
