//! Minimal JSON emitter reproducing Python's `json.dumps` default output
//! (`", "` / `": "` separators, `ensure_ascii=True`, float `repr`, and the
//! non-standard `NaN`/`Infinity` tokens Python emits for non-finite floats).

use crate::pyfmt::float_repr;
use crate::value::{CurveData, Value};

/// A JSON value with insertion-ordered objects.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    /// `null`
    Null,
    /// `true`/`false`
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A float (Python repr; NaN/inf emitted as `NaN`/`Infinity`).
    Float(f64),
    /// A string.
    Str(String),
    /// An array.
    Array(Vec<Json>),
    /// An object; duplicate keys overwrite the earlier value in place (like a
    /// Python dict built with `dict(zip(keys, values))`).
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Insert into an object, replacing an existing key in place.
    pub fn insert(entries: &mut Vec<(String, Json)>, key: String, value: Json) {
        if let Some(e) = entries.iter_mut().find(|(k, _)| *k == key) {
            e.1 = value;
        } else {
            entries.push((key, value));
        }
    }

    /// Serialise (`json.dumps(obj, sort_keys=sort_keys)`).
    pub fn dumps(&self, sort_keys: bool) -> String {
        let mut out = String::new();
        self.write(&mut out, sort_keys);
        out
    }

    fn write(&self, out: &mut String, sort_keys: bool) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => out.push_str(&i.to_string()),
            Json::Float(f) => {
                if f.is_nan() {
                    out.push_str("NaN")
                } else if f.is_infinite() {
                    out.push_str(if *f > 0.0 { "Infinity" } else { "-Infinity" })
                } else {
                    out.push_str(&float_repr(*f))
                }
            }
            Json::Str(s) => write_str(out, s),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    item.write(out, sort_keys);
                }
                out.push(']');
            }
            Json::Object(entries) => {
                let mut refs: Vec<&(String, Json)> = entries.iter().collect();
                if sort_keys {
                    refs.sort_by(|a, b| a.0.cmp(&b.0));
                }
                out.push('{');
                for (i, (k, v)) in refs.into_iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_str(out, k);
                    out.push_str(": ");
                    v.write(out, sort_keys);
                }
                out.push('}');
            }
        }
    }
}

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

impl From<&Value> for Json {
    fn from(v: &Value) -> Self {
        match v {
            Value::None => Json::Null,
            Value::Int(i) => Json::Int(*i),
            Value::Float(f) => Json::Float(*f),
            Value::Str(s) => Json::Str(s.clone()),
        }
    }
}

/// Curve data as a JSON array; `nan_as_null` replaces float NaN with `null`
/// (as `lasio.JSONEncoder` does for the "data" block).
pub fn curve_data_json(data: &CurveData, nan_as_null: bool) -> Json {
    match data {
        CurveData::Float(v) => Json::Array(
            v.iter()
                .map(|x| {
                    if nan_as_null && x.is_nan() {
                        Json::Null
                    } else {
                        Json::Float(*x)
                    }
                })
                .collect(),
        ),
        CurveData::Int(v) => Json::Array(v.iter().map(|x| Json::Int(*x)).collect()),
        CurveData::Str(v) => Json::Array(v.iter().map(|x| Json::Str(x.clone())).collect()),
    }
}
