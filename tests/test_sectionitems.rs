//! Port of lasio's tests/test_sectionitems.py

mod common;
use common::*;

use lasio_rs::{CurveItem, HeaderItem, LasError, LasFile, MnemonicCase, ReadOptions, SectionItems};

fn descrs(las: &LasFile) -> Vec<String> {
    las.curves.iter().map(|c| c.descr.clone()).collect()
}

/// `a`, `b1`, `b2` from the Python tests.
fn abb() -> (Vec<i64>, Vec<i64>, Vec<i64>) {
    (vec![1, 2, 3, 4], vec![5, 9, 1, 4], vec![1, 2, 3, 2])
}

#[test]
fn test_delete_curve() {
    let mut las = read("sample.las");
    las.curves.remove("DT").unwrap();
    assert_eq!(
        las.curves.keys(),
        ["DEPT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    );
}

#[test]
fn test_delete_section_item_by_index() {
    let mut las = read("sample.las");
    las.params.remove_at(1).unwrap();
    assert_eq!(
        las.params.keys(),
        ["BHT", "FD", "MATR", "MDEN", "RMF", "DFD"]
    );
}

#[test]
fn test_delete_section_item_by_mnemonic() {
    let mut las = read("sample.las");
    las.params.remove("MDEN").unwrap();
    assert_eq!(las.params.keys(), ["BHT", "BS", "FD", "MATR", "RMF", "DFD"]);
}

#[test]
fn test_section_items_slice() {
    let las = read("sample.las");
    let sl = las.curves.slice(1..4);
    assert_eq!(sl.keys(), ["DT", "RHOB", "NPHI"]);
}

#[test]
fn test_section_items_indices() {
    let las = read("sample.las");
    let sl = las.curves.slice(1..4);
    assert_eq!(sl.keys(), ["DT", "RHOB", "NPHI"]);
}

#[test]
fn test_append_curve_duplicate() {
    let mut las = LasFile::new();
    let (a, b1, b2) = abb();
    las.append_curve("DEPT", a, "", "", "");
    las.append_curve("B", b1, "", "b1", "");
    las.append_curve("B", b2, "", "b2", "");
    assert_eq!(descrs(&las), ["", "b1", "b2"]);
}

#[test]
fn test_insert_curve_1() {
    let mut las = LasFile::new();
    let (a, b1, b2) = abb();
    las.append_curve("DEPT", a, "", "", "");
    las.append_curve("B", b2, "", "b2", "");
    las.insert_curve(1, "B", b1, "", "b1", "");
    assert_eq!(descrs(&las), ["", "b1", "b2"]);
}

#[test]
fn test_insert_curve_2() {
    let mut las = LasFile::new();
    let (a, b1, b2) = abb();
    las.append_curve("DEPT", a, "", "", "");
    las.append_curve("B", b2, "", "b2", "");
    las.insert_curve(2, "B", b1, "", "b1", "");
    assert_eq!(descrs(&las), ["", "b2", "b1"]);
}

#[test]
fn test_delete_curve_ix() {
    let mut las = LasFile::new();
    let (a, b1, b2) = abb();
    las.append_curve("DEPT", a, "", "", "");
    las.append_curve("B", b2, "", "b2", "");
    las.insert_curve(2, "B", b1, "", "b1", "");
    las.delete_curve(None, Some(0)).unwrap();
    assert_eq!(descrs(&las), ["b2", "b1"]);
}

#[test]
fn test_delete_curve_mnemonic() {
    let mut las = LasFile::new();
    let (a, b1, b2) = abb();
    las.append_curve("DEPT", a, "", "", "");
    las.append_curve("B", b2, "", "b2", "");
    las.insert_curve(2, "B", b1, "", "b1", "");
    las.delete_curve(Some("DEPT"), None).unwrap();
    assert_eq!(descrs(&las), ["b2", "b1"]);
}

fn read_case(case: MnemonicCase) -> LasFile {
    read_with("mnemonic_case.las", &ReadOptions::new().mnemonic_case(case))
}

#[test]
fn test_mnemonic_case_comparison_preserve_1() {
    let las = read_case(MnemonicCase::Preserve);
    assert!(las.curves.contains("Dept"));
}

#[test]
fn test_mnemonic_case_comparison_preserve_2() {
    let las = read_case(MnemonicCase::Preserve);
    assert!(!las.curves.contains("DEPT"));
}

#[test]
fn test_mnemonic_case_comparison_upper() {
    let las = read_case(MnemonicCase::Upper);
    assert!(las.curves.contains("dept"));
}

#[test]
fn test_mnemonic_case_comparison_lower() {
    let las = read_case(MnemonicCase::Lower);
    assert!(las.curves.contains("DEPT"));
    assert!(las.well["null"].value == -999.25);
}

#[test]
fn test_missing_sectionitems_mnemonic() {
    let las = read("sample.las");
    assert!(matches!(
        las.curves.try_get("blahblahblah"),
        Err(LasError::Key(_))
    ));
}

#[test]
fn test_mnemonic_rename_1() {
    let mut las = read("sample.las");
    las.curves.at_mut(-1).unwrap().set_mnemonic("");
    assert_eq!(las.curves.at(-1).unwrap().mnemonic(), "UNKNOWN");
}

#[test]
fn test_get_exists() {
    let mut sitems: SectionItems<HeaderItem> = SectionItems::new();
    sitems.append(HeaderItem::new("WELL", "", "1", ""));
    let item = sitems.get_or_default("WELL", "2");
    assert!(item.value == "1");
}

#[test]
fn test_get_missing_default_str() {
    let sitems: SectionItems<HeaderItem> = SectionItems::new();
    let item = sitems.get_or_default("WELL", "2");
    assert!(item.value == "2");
}

#[test]
fn test_get_missing_default_int() {
    // lasio converts a non-item default with str(); Rust takes the string.
    let sitems: SectionItems<HeaderItem> = SectionItems::new();
    let item = sitems.get_or_default("WELL", &2.to_string());
    assert!(item.value == "2");
}

#[test]
fn test_get_missing_default_item() {
    let sitems: SectionItems<HeaderItem> = SectionItems::new();
    let item = sitems.get_or_item("WELL", &HeaderItem::new("XXX", "", "3", ""));
    assert_eq!(item.mnemonic(), "WELL");
    assert!(item.value == "3");
}

#[test]
fn test_get_missing_curveitem() {
    let mut sitems: SectionItems<CurveItem> = SectionItems::new();
    sitems.append(CurveItem::with_data("DEPT", vec![1i64, 2, 3]));
    let item: CurveItem = sitems.get_or_default("GAMMA", "");
    let data = item.data.to_f64_vec().expect("numeric data");
    assert_eq!(data.len(), 3);
    assert!(data.iter().all(|x| x.is_nan()));
}

#[test]
fn test_get_missing_add() {
    let mut sitems: SectionItems<HeaderItem> = SectionItems::new();
    let item: &mut HeaderItem = sitems.get_or_insert("WELL", "3");
    assert_eq!(item.mnemonic(), "WELL");
    let existing_item = &sitems[0];
    assert_eq!(existing_item.mnemonic(), "WELL");
    assert!(existing_item.value == "3");
}
