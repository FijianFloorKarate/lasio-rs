//! Port of lasio/tests/test_json.py
//!
//! `json.dumps(las, cls=lasio.JSONEncoder)` maps to `LasFile::to_json()`
//! (`sort_keys=True` → `to_json_sorted()`); `json.loads` maps to a small test
//! parser.
mod common;
use common::*;
mod misc1_jsonparse;

use misc1_jsonparse::{get, len, loads, num, string};

#[test]
fn test_json_encoder_cls_specify() {
    let las = read("sample.las");
    let t = las.to_json();
    let pylj = loads(&t);
    // Verify this is still structurally sound LAS content
    assert_eq!(
        len(get(get(&pylj, "metadata"), "Curves")),
        len(get(&pylj, "data"))
    );
}

#[test]
fn test_json_headers() {
    let las = read_st("2.0", "sample_2.0.las");
    let lj = las.to_json();
    let pylj = loads(&lj);
    let md = get(&pylj, "metadata");
    assert_eq!(num(get(get(md, "Version"), "VERS")), 2.0);
    assert_eq!(string(get(get(md, "Version"), "WRAP")), "NO");
    assert_eq!(num(get(get(md, "Well"), "STRT")), 1670.0);
    assert_eq!(string(get(get(md, "Curves"), "DT")), "60 520 32 00");
    assert_eq!(num(get(get(md, "Parameter"), "DFD")), 1525.0);
}

#[test]
fn test_json_null() {
    // lasio.examples.open("sample_null.las") -> the local example file
    let las = read("sample_null.las");
    let lj = las.to_json_sorted();
    let expected = std::fs::read_to_string(egfn("sample_null.json")).unwrap();
    assert_eq!(lj, expected);
}
