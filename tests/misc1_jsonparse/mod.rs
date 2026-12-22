//! Tiny JSON parser (stand-in for Python's `json.loads`) used by the ported
//! test_json / test_header_items tests. Parses into `lasio_rs::json::Json`.
#![allow(dead_code)]

use lasio_rs::json::Json;

/// `json.loads(text)`; panics on malformed input.
pub fn loads(text: &str) -> Json {
    let chars: Vec<char> = text.chars().collect();
    let mut p = Parser { s: chars, i: 0 };
    let v = p.value();
    p.ws();
    assert_eq!(p.i, p.s.len(), "trailing characters in JSON");
    v
}

/// `obj[key]` for a JSON object; panics if missing.
pub fn get<'a>(obj: &'a Json, key: &str) -> &'a Json {
    match obj {
        Json::Object(entries) => entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .unwrap_or_else(|| panic!("key {key:?} not found")),
        _ => panic!("not an object"),
    }
}

/// `len(obj)` for an object or array.
pub fn len(v: &Json) -> usize {
    match v {
        Json::Object(e) => e.len(),
        Json::Array(a) => a.len(),
        _ => panic!("no len()"),
    }
}

/// Numeric value (int or float) as f64.
pub fn num(v: &Json) -> f64 {
    match v {
        Json::Int(i) => *i as f64,
        Json::Float(f) => *f,
        _ => panic!("not a number: {v:?}"),
    }
}

/// String value.
pub fn string(v: &Json) -> &str {
    match v {
        Json::Str(s) => s,
        _ => panic!("not a string: {v:?}"),
    }
}

struct Parser {
    s: Vec<char>,
    i: usize,
}

impl Parser {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_whitespace() {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: char) {
        self.ws();
        assert_eq!(self.s.get(self.i), Some(&c), "expected {c:?} at {}", self.i);
        self.i += 1;
    }

    fn starts(&self, lit: &str) -> bool {
        let n = lit.chars().count();
        self.i + n <= self.s.len() && self.s[self.i..self.i + n].iter().copied().eq(lit.chars())
    }

    fn value(&mut self) -> Json {
        self.ws();
        let c = self.s[self.i];
        match c {
            '{' => {
                self.i += 1;
                let mut entries = Vec::new();
                self.ws();
                if self.s[self.i] == '}' {
                    self.i += 1;
                    return Json::Object(entries);
                }
                loop {
                    self.ws();
                    let k = self.string();
                    self.eat(':');
                    let v = self.value();
                    Json::insert(&mut entries, k, v);
                    self.ws();
                    if self.s[self.i] == ',' {
                        self.i += 1;
                    } else {
                        self.eat('}');
                        return Json::Object(entries);
                    }
                }
            }
            '[' => {
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.s[self.i] == ']' {
                    self.i += 1;
                    return Json::Array(items);
                }
                loop {
                    items.push(self.value());
                    self.ws();
                    if self.s[self.i] == ',' {
                        self.i += 1;
                    } else {
                        self.eat(']');
                        return Json::Array(items);
                    }
                }
            }
            '"' => Json::Str(self.string()),
            _ => {
                for (lit, v) in [
                    ("null", Json::Null),
                    ("true", Json::Bool(true)),
                    ("false", Json::Bool(false)),
                    ("NaN", Json::Float(f64::NAN)),
                    ("Infinity", Json::Float(f64::INFINITY)),
                    ("-Infinity", Json::Float(f64::NEG_INFINITY)),
                ] {
                    if self.starts(lit) {
                        self.i += lit.chars().count();
                        return v;
                    }
                }
                let start = self.i;
                while self.i < self.s.len() && "+-0123456789.eE".contains(self.s[self.i]) {
                    self.i += 1;
                }
                let t: String = self.s[start..self.i].iter().collect();
                if t.contains(['.', 'e', 'E']) {
                    Json::Float(t.parse().expect("float"))
                } else {
                    Json::Int(t.parse().expect("int"))
                }
            }
        }
    }

    fn string(&mut self) -> String {
        self.eat('"');
        let mut out = String::new();
        let mut units: Vec<u16> = Vec::new();
        loop {
            let c = self.s[self.i];
            self.i += 1;
            if c == '\\' {
                let e = self.s[self.i];
                self.i += 1;
                if e == 'u' {
                    let h: String = self.s[self.i..self.i + 4].iter().collect();
                    self.i += 4;
                    units.push(u16::from_str_radix(&h, 16).expect("hex"));
                    continue;
                }
                out.extend(char::decode_utf16(units.drain(..)).map(|r| r.expect("utf16")));
                out.push(match e {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    other => other,
                });
                continue;
            }
            out.extend(char::decode_utf16(units.drain(..)).map(|r| r.expect("utf16")));
            if c == '"' {
                return out;
            }
            out.push(c);
        }
    }
}
