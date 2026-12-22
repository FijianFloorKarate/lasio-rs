//! Port of lasio's tests/test_null_policy.py
#![allow(non_snake_case)]

mod common;
use common::*;

use lasio_rs::{LasFile, Policy, PolicyItem, ReadOptions};

fn at(las: &LasFile, mnemonic: &str, i: isize) -> lasio_rs::DataValue {
    las[mnemonic]
        .get(i)
        .unwrap_or_else(|| panic!("{mnemonic}[{i}] out of range"))
}

fn null_policy(p: impl Into<Policy>) -> ReadOptions {
    ReadOptions::new().null_policy(p)
}

fn items(v: Vec<PolicyItem>) -> Policy {
    Policy::Items(v)
}

#[test]
fn test_null_policy_NULL_default() {
    let las = read("null_policy_-999.25.las");
    assert!(at(&las, "DT", 0).is_nan());
}

#[test]
fn test_null_policy_NULL_strict() {
    let las = read_with("null_policy_-999.25.las", &null_policy("strict"));
    assert!(at(&las, "DT", 0).is_nan());
}

#[test]
fn test_null_policy_NULL_none() {
    let las = read_with("null_policy_-999.25.las", &null_policy("none"));
    assert!(at(&las, "DT", 0) == -999.25);
}

#[test]
fn test_null_policy_9999_none() {
    let las = read_with("null_policy_9999.las", &null_policy("none"));
    assert!(at(&las, "DT", 1) == 9999.0);
}

#[test]
fn test_null_policy_9999_strict() {
    let las = read_with("null_policy_9999.las", &null_policy("strict"));
    assert!(at(&las, "DT", 1) == 9999.0);
}

#[test]
fn test_null_policy_9999_common() {
    let las = read_with("null_policy_9999.las", &null_policy("common"));
    assert!(at(&las, "DT", 1) == 9999.0);
}

#[test]
fn test_null_policy_9999_aggressive() {
    let las = read_with("null_policy_9999.las", &null_policy("aggressive"));
    assert!(at(&las, "DT", 1).is_nan());
}

#[test]
fn test_null_policy_9999_all() {
    let las = read_with("null_policy_9999.las", &null_policy("all"));
    assert!(at(&las, "DT", 1).is_nan());
}

#[test]
fn test_null_policy_custom_1_caught_9998() {
    let p = items(vec![9998i64.into(), "NULL".into()]);
    let las = read_with("null_policy_9999.las", &null_policy(p));
    assert!(at(&las, "DT", 0).is_nan());
}

#[test]
fn test_null_policy_custom_1_caught_NULL() {
    let p = items(vec![9998i64.into(), "NULL".into()]);
    let las = read_with("null_policy_9999.las", &null_policy(p));
    assert!(at(&las, "SFLA", 2).is_nan());
}

#[test]
fn test_null_policy_custom_2() {
    let p = items(vec![9998i64.into()]);
    let las = read_with("null_policy_9999.las", &null_policy(p));
    assert!(at(&las, "DT", 0).is_nan());
    assert!(at(&las, "SFLA", 2) == -999.25);
}

#[test]
fn test_null_policy_ERR_strict() {
    // Verify we can read-in text in a mostly numerical column
    let las = read_with("null_policy_ERR.las", &null_policy("strict"));
    assert!(at(&las, "RHOB", 2) == "ERR");
}

#[test]
fn test_null_policy_ERR_custom() {
    let p = items(vec![("ERR", " NaN ").into()]);
    let las = read_with("null_policy_ERR.las", &null_policy(p));
    assert!(at(&las, "RHOB", 2).is_nan());
}

#[test]
fn test_null_policy_text_all_subs_ERR() {
    let las = read_with("null_policy_ERR.las", &null_policy("all"));
    assert!(at(&las, "RHOB", 2).is_nan());
}

#[test]
fn test_null_policy_text_all_keeps_data() {
    let las = read_with("null_policy_ERR.las", &null_policy("all"));
    assert!(at(&las, "ILD", 2) == 105.6);
}

#[test]
fn test_null_policy_text_all_subs_null() {
    let las = read_with("null_policy_(null).las", &null_policy("aggressive"));
    assert!(at(&las, "RHOB", 2).is_nan());
}

#[test]
fn test_null_policy_text_dashes_1() {
    let p = items(vec!["-".into()]);
    let las = read_with("null_policy_dashes.las", &null_policy(p));
    assert!(at(&las, "RHOB", 0).is_nan());
}

#[test]
fn test_null_policy_text_dashes_2() {
    let p = items(vec!["-".into()]);
    let las = read_with("null_policy_dashes.las", &null_policy(p));
    assert!(at(&las, "RHOB", 2).is_nan());
}

#[test]
fn test_null_policy_text_dashes_3() {
    let p = items(vec!["-".into()]);
    let las = read_with("null_policy_dashes.las", &null_policy(p));
    assert!(at(&las, "RHOB", 1) == -2550.0);
}

fn read_runon() -> LasFile {
    read_with(
        "null_policy_runon.las",
        &ReadOptions::new().read_policy("default"),
    )
}

#[test]
fn test_null_policy_runon_replaced_1() {
    let las = read_runon();
    assert!(at(&las, "C04", 1).is_nan());
}

#[test]
fn test_null_policy_runon_replaced_2() {
    let las = read_runon();
    assert!(at(&las, "C05", 1).is_nan());
}

#[test]
fn test_null_policy_runon_ok_1() {
    let las = read_runon();
    assert!(at(&las, "C04", 2) == 7.33);
}

#[test]
fn test_null_policy_runon_ok_2() {
    let las = read_runon();
    assert!(at(&las, "C05", 2) == -19508.961);
}

#[test]
fn test_null_policy_small_non_zero_neg_nums() {
    let las = LasFile::read_with(
        stegfn("2.0", "sample_2.0-small-neg-values.las"),
        &null_policy("aggressive"),
    )
    .unwrap();
    assert!(at(&las, "RHOB", 0) == -0.0733);
    assert!(at(&las, "RHOB", 1).is_nan());
}
