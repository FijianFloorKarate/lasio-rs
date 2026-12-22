//! Port of lasio/tests/test_header_items.py
mod common;
#[allow(unused_imports)]
use common::*;
mod misc1_jsonparse;

use lasio_rs::json::Json;
use lasio_rs::{HeaderItem, LasError, Value};

fn item() -> HeaderItem {
    HeaderItem::new("MN", "m", 20, "test testing")
}

#[test]
fn test_repr() {
    let h = item();
    // pformat(h) falls back to repr(h) for a dict subclass with custom __repr__.
    assert_eq!(h.repr(), format!("{h}"));
}

#[test]
fn test_mmenomic_names_behavior() {
    let mut h = item();

    // `h["mnemonic"] = "ZZZ"` (plain dict-item assignment that does not touch
    // the attribute) has no Rust equivalent: HeaderItem has no item setter.
    // The attribute values are unchanged:
    assert_eq!(h.field("mnemonic").unwrap(), Value::Str("MN".into()));
    assert_eq!(h.mnemonic(), "MN");
    assert_eq!(h.useful_mnemonic(), "MN");

    // mnemonic is changed
    h.set_mnemonic("ZZZ");
    assert_eq!(h.useful_mnemonic(), "ZZZ");
}

#[test]
fn test_getitem() {
    let h = item();
    assert_eq!(h.field("mnemonic").unwrap(), Value::Str("MN".into()));
    assert_eq!(
        h.field("original_mnemonic").unwrap(),
        Value::Str("MN".into())
    );
    assert_eq!(h.field("useful_mnemonic").unwrap(), Value::Str("MN".into()));
    assert_eq!(h.field("unit").unwrap(), Value::Str("m".into()));
    assert!(matches!(h.field("notakey"), Err(LasError::Key(_))));
}

#[test]
fn test_header_json() {
    let h = item();
    let myjson = h.json();
    let result = misc1_jsonparse::loads(&myjson);
    let Json::Object(entries) = &result else {
        panic!("not an object: {myjson}");
    };
    assert!(!entries.is_empty());
    for (key, value) in entries {
        if key == "_type" {
            assert_eq!(*value, Json::Str("HeaderItem".into()));
        } else {
            assert_eq!(*value, Json::from(&h.field(key).unwrap()), "key {key}");
        }
    }
    // `h.json = ...` raising: the Rust API has no setter for `json` (compile-time).
}
