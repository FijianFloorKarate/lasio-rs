//! Port of lasio's tests/test_stack_curves.py
#![allow(non_snake_case)]

mod common;
use common::*;

use lasio_rs::LasError;

const CBP_ROW0: [f64; 8] = [0.0144, 0.0055, 0.0001, 0.0, 0.0, 0.0, 0.0, 0.0003];
const NAT_ROW0: [f64; 8] = [
    0.0144, 0.0011, 0.0013, 0.002, 0.0055, 0.0103, 0.0543, 0.2003,
];
const CBP_LIST: [&str; 8] = [
    "CBP1", "CBP2", "CBP3", "CBP4", "CBP5", "CBP6", "CBP7", "CBP8",
];
const NAT_LIST: [&str; 8] = [
    "CBP13", "CBP2003", "CBP11", "CBP1", "CBP103", "CBP543", "CBP20", "CBP55",
];

#[test]
fn test_stack_curves_with_stub() {
    let las = read("multi_channel.las");
    let sc = las.stack_curves("CBP", true).unwrap();
    assert_eq!(sc[0], CBP_ROW0);
}

#[test]
fn test_stack_unordered_curves_with_stub() {
    let las = read("multi_channel_out_of_order.las");
    let sc = las.stack_curves("CBP", true).unwrap();
    assert_eq!(sc[0], CBP_ROW0);
}

#[test]
fn test_stack_unordered_natural_sorting_with_stub() {
    let las = read("multi_channel_natural_sorting.las");
    let sc = las.stack_curves("CBP", true).unwrap();
    assert_eq!(sc[0], NAT_ROW0);
}

#[test]
fn test_stack_curves_with_list() {
    let las = read("multi_channel.las");
    let sc = las.stack_curves(CBP_LIST, true).unwrap();
    assert_eq!(sc[0], CBP_ROW0);
}

#[test]
fn test_stack_curves_with_ndarray() {
    // numpy array of strings -> Vec<String> in Rust.
    let las = read("multi_channel.las");
    let arr: Vec<String> = CBP_LIST.iter().map(|s| s.to_string()).collect();
    let sc = las.stack_curves(arr, true).unwrap();
    assert_eq!(sc[0], CBP_ROW0);
}

#[test]
fn test_stack_unordered_curves_with_list() {
    let las = read("multi_channel_out_of_order.las");
    let sc = las.stack_curves(CBP_LIST, true).unwrap();
    assert_eq!(sc[0], CBP_ROW0);
}

#[test]
fn test_stack_unordered_natural_sorting_with_list() {
    let las = read("multi_channel_natural_sorting.las");
    let sc = las.stack_curves(NAT_LIST, true).unwrap();
    assert_eq!(sc[0], NAT_ROW0);
}

#[test]
fn test_stack_unordered_natural_no_sort_with_list() {
    let las = read("multi_channel_natural_sorting.las");
    let sc = las.stack_curves(NAT_LIST, false).unwrap();
    assert_eq!(
        sc[0],
        [0.0013, 0.2003, 0.0011, 0.0144, 0.0103, 0.0543, 0.002, 0.0055]
    );
}

#[test]
fn test_stack_empty_string() {
    let las = read("multi_channel_natural_sorting.las");
    assert!(matches!(
        las.stack_curves("", true),
        Err(LasError::Value(_))
    ));
}

#[test]
fn test_stack_empty_list() {
    let las = read("multi_channel_natural_sorting.las");
    let empty: Vec<&str> = vec![];
    assert!(matches!(
        las.stack_curves(empty, true),
        Err(LasError::Value(_))
    ));
}

#[test]
fn test_stack_list_with_empty_element() {
    let las = read("multi_channel_natural_sorting.las");
    assert!(matches!(
        las.stack_curves(["CBP1", ""], true),
        Err(LasError::Value(_))
    ));
}

#[test]
fn test_stack_mnemonic_not_in_LAS() {
    let las = read("multi_channel_natural_sorting.las");
    match las.stack_curves("TCMR", true) {
        Err(LasError::Key(msg)) => assert_eq!(msg, "TCMR not found in LAS curves."),
        other => panic!("expected KeyError, got {other:?}"),
    }
}

#[test]
fn test_stack_mnemonics_in_list_not_in_LAS() {
    let las = read("multi_channel_natural_sorting.las");
    match las.stack_curves(["CBP1", "CBP13", "KTIM", "TCMR"], true) {
        Err(LasError::Key(msg)) => assert!(
            msg == "TCMR, KTIM not found in LAS curves."
                || msg == "KTIM, TCMR not found in LAS curves.",
            "{msg}"
        ),
        other => panic!("expected KeyError, got {other:?}"),
    }
}
