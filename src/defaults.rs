//! Default values, read/null policies and header-order definitions
//! (`lasio.defaults`).

use crate::items::{HeaderItem, SectionItems};
use crate::value::Value;

/// Order of the value and description fields in a header line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// `MNEM.UNIT  VALUE : DESCRIPTION` (LAS 2.0 and later, and LAS 1.2 for
    /// STRT/STOP/STEP/NULL).
    ValueDescr,
    /// `MNEM.UNIT  DESCRIPTION : VALUE` (the LAS 1.2 ~Well section).
    DescrValue,
}

impl Order {
    /// `"value:descr"` / `"descr:value"`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Order::ValueDescr => "value:descr",
            Order::DescrValue => "descr:value",
        }
    }
}

const LAS12_WELL_VALUE_DESCR: [&str; 8] = [
    "STRT", "STOP", "STEP", "NULL", "strt", "stop", "step", "null",
];

/// Versions present in lasio's `ORDER_DEFINITIONS`.
pub const KNOWN_VERSIONS: [f64; 5] = [1.0, 1.2, 2.0, 2.1, 3.0];

/// Look up the version key in `ORDER_DEFINITIONS`. Returns `None` where
/// lasio would raise `KeyError`.
pub fn version_key(version: &Value) -> Option<f64> {
    let v = version.as_f64()?;
    KNOWN_VERSIONS.iter().copied().find(|k| *k == v)
}

/// `ORDER_DEFINITIONS[version][section]` as `(default, exceptions)`.
/// `section` is one of "Version", "Well", "Curves", "Parameter"; any other
/// section name returns `None` (it is not in the table).
pub fn section_orders(version: f64, section: &str) -> Option<(Order, Vec<(&'static str, Order)>)> {
    match section {
        "Version" | "Curves" | "Parameter" => Some((Order::ValueDescr, vec![])),
        "Well" => {
            if version == 1.0 || version == 1.2 {
                Some((
                    Order::DescrValue,
                    LAS12_WELL_VALUE_DESCR
                        .iter()
                        .map(|m| (*m, Order::ValueDescr))
                        .collect(),
                ))
            } else {
                Some((Order::ValueDescr, vec![]))
            }
        }
        _ => None,
    }
}

/// `DEPTH_UNITS`: index-unit name and the unit strings that indicate it,
/// in lasio's dict order.
pub const DEPTH_UNITS: [(&str, &[&str]); 3] = [
    ("FT", &["FT", "F", "FEET", "FOOT"]),
    (
        "M",
        &["M", "METER", "METERS", "METRE", "METRES", "метер", "м"],
    ),
    (".1IN", &[".1IN", "0.1IN", ".1INCH", "0.1INCH"]),
];

/// A regular-expression substitution applied to data lines, with Rust
/// `regex` replacement syntax (`${1}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubDef {
    /// Pattern.
    pub pattern: &'static str,
    /// Replacement.
    pub replacement: &'static str,
}

/// `READ_SUBS`
pub fn read_subs(key: &str) -> Option<Vec<SubDef>> {
    Some(match key {
        "comma-decimal-mark" => vec![SubDef {
            pattern: r"(\d),(\d)",
            replacement: "${1}.${2}",
        }],
        "run-on(-)" => vec![SubDef {
            pattern: r"(\d)-(\d)",
            replacement: "${1} -${2}",
        }],
        "run-on(.)" => vec![SubDef {
            pattern: r"-?\d*\.\d*\.\d*|NaN[\.-]\d+",
            replacement: " NaN NaN ",
        }],
        _ => return None,
    })
}

/// `HYPHEN_SUBS`
pub const HYPHEN_SUBS: [&str; 1] = ["run-on(-)"];

/// `READ_POLICIES`
pub fn read_policy(name: &str) -> Option<Vec<&'static str>> {
    match name {
        "default" => Some(vec!["comma-decimal-mark", "run-on(-)", "run-on(.)"]),
        "comma-delimiter" => Some(vec!["run-on(-)", "run-on(.)", "run-on(NaN.)"]),
        _ => None,
    }
}

/// `NULL_POLICIES`. Note that lasio's "aggressive" and "all" lists contain
/// the accidental concatenation `"9999.99" "2147483647"` →
/// `"9999.992147483647"`, which is not a known substitution and therefore
/// silently ignored; this port reproduces that.
pub fn null_policy(name: &str) -> Option<Vec<&'static str>> {
    let common = vec![
        "NULL", "(null)", "-", "9999.25", "999.25", "NA", "INF", "IO", "IND",
    ];
    let aggressive = vec![
        "NULL",
        "(null)",
        "--",
        "9999.25",
        "999.25",
        "NA",
        "INF",
        "IO",
        "IND",
        "999",
        "999.99",
        "9999",
        "9999.992147483647",
        "32767",
        "-0.0",
    ];
    match name {
        "none" => Some(vec![]),
        "strict" => Some(vec!["NULL"]),
        "common" => Some(common),
        "aggressive" => Some(aggressive),
        "all" => {
            let mut v = vec![
                "NULL",
                "(null)",
                "-",
                "9999.25",
                "999.25",
                "NA",
                "INF",
                "IO",
                "IND",
                "999",
                "999.99",
                "9999",
                "9999.992147483647",
                "32767",
                "-0.0",
            ];
            v.push("numbers-only");
            Some(v)
        }
        "numbers-only" => Some(vec!["numbers-only"]),
        _ => None,
    }
}

/// One element of a `NULL_SUBS` entry.
#[derive(Debug, Clone, PartialEq)]
pub enum NullSub {
    /// The special `NULL` marker (replace the file's ~W NULL value).
    VersionNull,
    /// Replace this numeric value with NaN.
    Number(f64),
    /// Regex substitution.
    Regex(SubDef),
}

/// `NULL_SUBS`
pub fn null_subs(key: &str) -> Option<Vec<NullSub>> {
    let rx = |p: &'static str, r: &'static str| {
        NullSub::Regex(SubDef {
            pattern: p,
            replacement: r,
        })
    };
    let nums = |a: f64| vec![NullSub::Number(-a), NullSub::Number(a)];
    Some(match key {
        "NULL" => vec![NullSub::VersionNull],
        "999.25" => nums(999.25),
        "9999.25" => nums(9999.25),
        "999.99" => nums(999.99),
        "9999.99" => nums(9999.99),
        "999" => nums(999.0),
        "9999" => nums(9999.0),
        "2147483647" => nums(2147483647.0),
        "32767" => nums(32767.0),
        "(null)" => vec![rx(
            r" \(null\)|\(null\) | \(NULL\)|\(NULL\) | null|null | NULL|NULL ",
            " NaN ",
        )],
        "-" => vec![rx(r" -+ ", " NaN ")],
        "NA" => vec![rx(r"(#N/A)[ ]|[ ](#N/A)", " NaN ")],
        "INF" => vec![rx(r"(-?1\.#INF)[ ]|[ ](-?1\.#INF[0-9]*)", " NaN ")],
        "IO" => vec![rx(r"(-?1\.#IO)[ ]|[ ](-?1\.#IO)", " NaN ")],
        "IND" => vec![rx(r"(-?1\.#IND)[ ]|[ ](-?1\.#IND[0-9]*)", " NaN ")],
        "-0.0" => vec![rx(r"(-0\.0)[ ]|[ ](-0\.00*[^1-9])", " NaN ")],
        "numbers-only" => vec![rx(r"([^ 0-9.\-+]+)[ ]|[ ]([^ 0-9.\-+]+)", " NaN ")],
        _ => return None,
    })
}

/// The default ~Version section of a new `LasFile`.
pub fn default_version_section() -> SectionItems<HeaderItem> {
    SectionItems::from_items(vec![
        HeaderItem::new("VERS", "", 2.0, "CWLS log ASCII Standard -VERSION 2.0"),
        HeaderItem::new("WRAP", "", "NO", "One line per depth step"),
        HeaderItem::new("DLM", "", "SPACE", "Column Data Section Delimiter"),
    ])
}

/// The default ~Well section of a new `LasFile`.
pub fn default_well_section() -> SectionItems<HeaderItem> {
    SectionItems::from_items(vec![
        HeaderItem::new("STRT", "m", f64::NAN, "START DEPTH"),
        HeaderItem::new("STOP", "m", f64::NAN, "STOP DEPTH"),
        HeaderItem::new("STEP", "m", f64::NAN, "STEP"),
        HeaderItem::new("NULL", "", -9999.25, "NULL VALUE"),
        HeaderItem::new("COMP", "", "", "COMPANY"),
        HeaderItem::new("WELL", "", "", "WELL"),
        HeaderItem::new("FLD", "", "", "FIELD"),
        HeaderItem::new("LOC", "", "", "LOCATION"),
        HeaderItem::new("PROV", "", "", "PROVINCE"),
        HeaderItem::new("CNTY", "", "", "COUNTY"),
        HeaderItem::new("STAT", "", "", "STATE"),
        HeaderItem::new("CTRY", "", "", "COUNTRY"),
        HeaderItem::new("SRVC", "", "", "SERVICE COMPANY"),
        HeaderItem::new("DATE", "", "", "DATE"),
        HeaderItem::new("UWI", "", "", "UNIQUE WELL ID"),
        HeaderItem::new("API", "", "", "API NUMBER"),
    ])
}
