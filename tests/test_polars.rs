//! `polars` feature: conversion of the data section to a polars DataFrame.
#![cfg(feature = "polars")]

mod common;
use common::*;

use polars::prelude::DataType;

#[test]
fn las_to_polars_includes_index_column_first() {
    let las = read("sample.las");
    let df = las.to_polars().unwrap();
    assert_eq!(df.height(), las["DEPT"].len());
    assert_eq!(df.width(), las.curves.len());
    let names: Vec<String> = df
        .get_column_names()
        .iter()
        .map(|s| s.to_string())
        .collect();
    let want: Vec<String> = las
        .curves
        .iter()
        .map(|c| c.mnemonic().to_string())
        .collect();
    assert_eq!(names, want);
    assert_eq!(names[0], "DEPT");

    let dept = df.column("DEPT").unwrap().f64().unwrap();
    assert_eq!(dept.get(0), Some(1670.0));
    assert_eq!(dept.get(1), Some(1669.875));
    let dt = df.column("DT").unwrap().f64().unwrap();
    assert_eq!(dt.get(0), Some(123.45));
}

#[test]
fn nan_is_preserved_and_dtypes_follow_the_curves() {
    let las = lasio_rs::read_str(
        "~V\n VERS. 2.0 : v\n WRAP. NO : w\n~W\n STRT.M 1 : s\n STOP.M 3 : e\n STEP.M 1 : st\n NULL. -999.25 : n\n~C\n DEPT.M : d\n GR.API : g\n N.UNIT : n\n~A\n 1 10.5 7\n 2 -999.25 8\n 3 12.5 9\n",
    )
    .unwrap();
    let df = las.to_polars().unwrap();
    assert_eq!(df.height(), 3);
    let gr = df.column("GR").unwrap().f64().unwrap();
    assert!(gr.get(1).unwrap().is_nan());
    assert_eq!(gr.get(2), Some(12.5));
    // same dtypes as the port's own DataFrame
    let own = las.df(false).unwrap();
    for name in own.columns.iter() {
        let dt = df.column(name).unwrap().dtype().clone();
        let expect = match own.column(name).unwrap() {
            lasio_rs::CurveData::Float(_) => DataType::Float64,
            lasio_rs::CurveData::Int(_) => DataType::Int64,
            lasio_rs::CurveData::Str(_) => DataType::String,
        };
        assert_eq!(dt, expect, "{name}");
    }
}

#[test]
fn dataframe_to_polars_matches_df() {
    let las = read("sample.las");
    let own = las.df(false).unwrap();
    let pl = own.to_polars().unwrap();
    assert_eq!(pl.width(), own.columns.len() + 1);
    assert_eq!(pl.get_column_names()[0].as_str(), own.index_name);
    let ild = pl.column("ILD").unwrap().f64().unwrap();
    assert_eq!(ild.len(), own.len());
}
