//! Port of lasio's `tests/test_read_30.py`.

mod common;
use common::*;

use lasio_rs::{Engine, LasFile, ReadOptions};

#[test]
fn test_read_v30_sample() {
    let las = read_st("3.0", "sample_3.0.las");
    assert_eq!(las.version[0].mnemonic(), "VERS");
    assert_eq!(las.version[0].value, 3.0);
    assert_eq!(las.version[0].descr, "CWLS LOG ASCII STANDARD -VERSION 3.0");
    let data = las.data().unwrap();
    assert_eq!(data.nrows, 3);
    assert_eq!(data.row(0).len(), 15);
    assert_eq!(data.get(2, 8).unwrap(), "2850000000000.0");
    assert_eq!(data.get(2, 9).unwrap(), "LOST INTERVAL   ");
}

#[test]
fn test_read_v30_sample_standard_sections() {
    let las = read_st("3.0", "sample_3.0.las");
    assert_eq!(las.curves["DEPT"].unit, "M");
    // ~Log_Definition, a LAS3.0 equivalent of ~Curves, is installed in Curves.
    let curves = las.section("Curves").unwrap();
    assert_eq!(curves.as_curves().unwrap()["DEPT"].unit, "M");
    // ~Log_Parameter is installed in Parameter.
    assert!(!las.section_names().iter().any(|n| n == "Log_Parameter"));
    assert_eq!(las.section("Parameter").unwrap().len(), 71);
    let perf = las.section("Perforations_Definition").unwrap();
    assert_eq!(perf.as_header().unwrap()[0].mnemonic(), "PERFT:1");
}

#[test]
fn test_read_v30_tab_dlm_normal_engine() {
    let las = LasFile::read_with(
        stegfn("3.0", "sample_3.0_tab_dlm.las"),
        &ReadOptions::new().engine(Engine::Normal),
    )
    .unwrap();
    assert_eq!(las["DEPT"].get(1).unwrap(), 1669.875);
}

#[test]
fn test_read_v30_tab_dlm_numpy_engine() {
    let las = LasFile::read_with(
        stegfn("3.0", "sample_3.0_tab_dlm.las"),
        &ReadOptions::new().engine(Engine::Numpy),
    )
    .unwrap();
    assert_eq!(las["DEPT"].get(1).unwrap(), 1669.875);
}
