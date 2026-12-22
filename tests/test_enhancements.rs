//! Port of lasio/tests/test_enhancements.py
mod common;
use common::*;

use lasio_rs::{CurveItem, HeaderItem, LasError, MnemonicCase, ReadOptions};

fn last_index(las: &lasio_rs::LasFile) -> f64 {
    *las.index().unwrap().to_f64_vec().unwrap().last().unwrap()
}

#[test]
fn test_autodepthindex() {
    let m = read("autodepthindex_M.las");
    let m_lower = read("autodepthindex_M_lower.las");
    let f = read("autodepthindex_F.las");
    let ft = read("autodepthindex_FT.las");
    let err = read("autodepthindex_M_FT.las");
    assert_eq!(m.index_unit.as_deref(), Some("M"));
    assert_eq!(m_lower.index_unit.as_deref(), Some("M"));
    assert_eq!(f.index_unit.as_deref(), Some("FT"));
    assert_eq!(ft.index_unit.as_deref(), Some("FT"));
    assert_eq!(err.index_unit, None);
}

#[test]
fn test_autodepthindex_inconsistent() {
    let err = read("autodepthindex_M_FT.las");
    assert!(matches!(err.depth_m(), Err(LasError::UnknownUnit(_))));
}

#[test]
fn test_autodepthindex_m() {
    let las = read("autodepthindex_M.las");
    assert_eq!(
        las.depth_ft().unwrap().last().unwrap() * 0.3048,
        last_index(&las)
    );
}

#[test]
fn test_autodepthindex_m_lower() {
    let las = read("autodepthindex_M_lower.las");
    assert_eq!(
        las.depth_ft().unwrap().last().unwrap() * 0.3048,
        last_index(&las)
    );
}

#[test]
fn test_autodepthindex_f() {
    let las = read("autodepthindex_F.las");
    assert_eq!(
        las.depth_m().unwrap().last().unwrap() / 0.3048,
        last_index(&las)
    );
}

#[test]
fn test_autodepthindex_ft() {
    let las = read("autodepthindex_FT.las");
    assert_eq!(
        las.depth_m().unwrap().last().unwrap() / 0.3048,
        last_index(&las)
    );
}

#[test]
fn test_autodepthindex_feet() {
    let las = read("autodepthindex_FEET.las");
    assert_eq!(
        las.depth_m().unwrap().last().unwrap() / 0.3048,
        last_index(&las)
    );
}

#[test]
fn test_autodepthindex_point_one_inch() {
    let las = read("autodepthindex_point_one_inch.las");
    assert_eq!(las.index_unit.as_deref(), Some(".1IN"));
    assert_eq!(
        las.depth_ft().unwrap().last().unwrap() * 120.0,
        last_index(&las)
    );
    assert_eq!(
        (las.depth_m().unwrap().last().unwrap() / 0.3048) * 120.0,
        last_index(&las)
    );
}

#[test]
fn test_df_indexing() {
    let las = read("6038187_v1.2.las");
    let metres = 9.05;
    let spacing = las.well["STEP"].value.as_f64().unwrap();
    let strt = las.well["STRT"].value.as_f64().unwrap();
    let calc_index = ((metres / spacing) - (strt / spacing)).floor() as isize;
    let df = las.df(false).unwrap();
    assert_eq!(
        las["GAMN"].get(calc_index).unwrap(),
        df.loc("GAMN", metres).unwrap()
    );
}

#[test]
fn test_df_reverse() {
    let las = read("sample_rev.las");
    let metres = 1667.0_f64;
    let spacing = las.well["STEP"].value.as_f64().unwrap();
    let strt = las.well["STRT"].value.as_f64().unwrap();
    // Python float floor division `a // b`
    let calc_index = ((metres / spacing).floor() - (strt / spacing).floor()).floor() as isize;
    let df = las.df(false).unwrap();
    assert_eq!(
        las["DT"].get(calc_index).unwrap(),
        df.loc("DT", metres).unwrap()
    );
}

#[test]
fn test_df_curve_names() {
    let las = read("sample_rev.las");
    assert_eq!(las.keys()[1..].to_vec(), las.df(false).unwrap().columns);
}

#[test]
fn test_non_standard_section() {
    let las = read("non-standard-header-section.las");
    assert!(las
        .section_names()
        .contains(&"SPECIAL INFORMATION".to_string()));
}

#[test]
fn test_non_standard_sections() {
    let las = read("non-standard-header-sections.las");
    let names = las.section_names();
    assert!(names.contains(&"SPECIAL INFORMATION".to_string()));
    assert!(names.contains(&"extra special information".to_string()));
}

#[test]
fn test_repr() {
    let h = HeaderItem::new("MN", "m", 20, "test testing");
    // pformat(h) falls back to repr(h) for a dict subclass with custom __repr__.
    assert_eq!(h.repr(), format!("{h}"));
    assert_eq!(
        h.repr(),
        "HeaderItem(mnemonic=\"MN\", unit=\"m\", value=\"20\", descr=\"test testing\")"
    );
}

fn mnemonics(las: &lasio_rs::LasFile) -> Vec<String> {
    las.curves
        .iter()
        .map(|c| c.mnemonic().to_string())
        .collect()
}

#[test]
fn test_mnemonic_case_preserved() {
    let las = read_with(
        "mnemonic_case.las",
        &ReadOptions::new().mnemonic_case(MnemonicCase::Preserve),
    );
    assert_eq!(
        mnemonics(&las),
        vec!["Dept", "Sflu", "NPHI", "SFLU:1", "SFLU:2", "sflu", "SfLu"]
    );
}

#[test]
fn test_mnemonic_case_upper() {
    let las = read_with(
        "mnemonic_case.las",
        &ReadOptions::new().mnemonic_case(MnemonicCase::Upper),
    );
    assert_eq!(
        mnemonics(&las),
        vec!["DEPT", "SFLU:1", "NPHI", "SFLU:2", "SFLU:3", "SFLU:4", "SFLU:5"]
    );
}

#[test]
fn test_mnemonic_case_lower() {
    let las = read_with(
        "mnemonic_case.las",
        &ReadOptions::new().mnemonic_case(MnemonicCase::Lower),
    );
    assert_eq!(
        mnemonics(&las),
        vec!["dept", "sflu:1", "nphi", "sflu:2", "sflu:3", "sflu:4", "sflu:5"]
    );
}

#[test]
fn test_duplicate_append_curve() {
    let mut las = read("sample.las");
    las.append_curve("TEST", vec![1i64, 2, 3], "", "", "");
    las.append_curve("TEST", vec![4i64, 5, 6], "", "", "");
    let m = mnemonics(&las);
    assert_eq!(m[m.len() - 2..].to_vec(), vec!["TEST:1", "TEST:2"]);
}

fn ild_half(las: &lasio_rs::LasFile) -> Vec<f64> {
    las["ILD"]
        .to_f64_vec()
        .unwrap()
        .into_iter()
        .map(|x| x / 2.0)
        .collect()
}

#[test]
fn test_lasfile_setitem_data() {
    let mut las = read("sample.las");
    let data = ild_half(&las);
    las.set_curve_data("EXTRA", data).unwrap();
    assert!(las.curves["EXTRA"].data == [52.8, 52.8, 52.8]);
}

#[test]
fn test_lasfile_setitem_curveitem() {
    let mut las = read("sample.las");
    let data = ild_half(&las);
    las.set_curve_item("EXTRA", CurveItem::with_data("EXTRA", data))
        .unwrap();
    assert!(las.curves["EXTRA"].data == [52.8, 52.8, 52.8]);
}

#[test]
fn test_lasfile_setitem_curveitem_mnemonic_mismatch() {
    let mut las = read("sample.las");
    let data = ild_half(&las);
    let res = las.set_curve_item("EXTRA", CurveItem::with_data("EXTRA2", data));
    assert!(matches!(res, Err(LasError::Key(_))));
}
