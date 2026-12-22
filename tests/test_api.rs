//! Port of lasio/tests/test_api.py
mod common;
use common::*;

use lasio_rs::{CurveData, CurveItem, LasError, LasFile};

#[test]
fn test_version() {
    assert!(lasio_rs::VERSION.contains('.'));
    assert!(lasio_rs::LASIO_VERSION.contains('.'));
}

#[test]
fn test_keys_curve_mnemonics() {
    let las = read("sample.las");
    assert_eq!(
        las.keys(),
        vec!["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    );
}

#[test]
#[allow(non_snake_case)]
fn test_LASFile_getitem() {
    let las = read("sample.las");
    assert!(las["DT"] == [123.45, 123.45, 123.45]);
}

#[test]
#[allow(non_snake_case)]
fn test_LASFile_getitem_int() {
    let las = read("sample.las");
    assert!(las[1] == [123.45, 123.45, 123.45]);
    assert!(*las.curve_data_at(1).unwrap() == [123.45, 123.45, 123.45]);
}

#[test]
#[allow(non_snake_case)]
fn test_LASFile_getitem_int_negative() {
    let las = read("sample.las");
    assert!(*las.curve_data_at(-2).unwrap() == [110.2, 110.2, 110.2]);
}

#[test]
fn test_data_array_slice() {
    let las = read("sample.las");
    assert_eq!(las[1], las.data().unwrap().column(1));
}

#[test]
fn test_curves_attribute() {
    let las = read("sample.las");
    // isinstance(las.curves[1], CurveItem): enforced by the type system.
    let item: &CurveItem = &las.curves[1];
    assert_eq!(item.mnemonic(), "DT");
}

#[test]
fn test_get_curves_method() {
    let las = read("sample.las");
    assert_eq!(las.get_curve("DT"), Some(&las.curves[1]));
}

#[test]
fn test_missing_lasfile_mnemonic() {
    let las = read("sample.las");
    assert!(matches!(
        las.curve_data("blahblahblah"),
        Err(LasError::Key(_))
    ));
}

#[test]
fn test_append_curve_and_item() {
    let mut las = LasFile::new();
    let data: Vec<i64> = vec![1, 2, 3];
    las.append_curve("TEST1", data.clone(), "", "", "");
    las.append_curve_item(CurveItem::with_data("TEST2", data));
    assert!(las["TEST1"].array_equal(&las["TEST2"]));
}

#[test]
fn test_data_attr() {
    let mut las = LasFile::new();
    las.append_curve("TEST1", vec![1i64, 2, 3], "", "", "");
    las.append_curve_item(CurveItem::with_data("TEST2", vec![4i64, 5, 6]));
    las.append_curve("TEST3", vec![7i64, 8, 9], "", "", "");
    let data = las.data().unwrap();
    assert_eq!(data.shape(), (3, 3));
    assert_eq!(data.values, CurveData::Int(vec![1, 4, 7, 2, 5, 8, 3, 6, 9]));
}

#[test]
fn test_update_curve() {
    // lasio.examples.open("sample.las") -> the local example file
    let mut las = read("sample.las");
    let scaled = las["NPHI"].scaled(100.0).unwrap();
    las.set_curve_data("NPHI", scaled).unwrap();
    let keys = las.keys();
    assert!(keys.iter().any(|k| k == "NPHI"));
    assert!(!keys.iter().any(|k| k == "NPHI:1"));
    assert!(!keys.iter().any(|k| k == "NPHI:2"));
}

#[test]
fn test_replace_curve() {
    let mut las = read("sample.las");
    let scaled = las["NPHI"].scaled(100.0).unwrap();
    // CurveItem("NPHI", "%", "Porosity", data=...): third positional arg is `value`.
    las.set_curve_item("NPHI", CurveItem::new("NPHI", "%", "Porosity", "", scaled))
        .unwrap();
    assert_eq!(
        las.keys(),
        vec!["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    );
    assert!(las["NPHI"] == [45.0, 45.0, 45.0]);
}
