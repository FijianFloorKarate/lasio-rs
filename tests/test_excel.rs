//! `excel` feature: layout matches lasio's `ExcelConverter`.
#![cfg(feature = "excel")]

mod common;
use common::*;

use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};

fn open(bytes: Vec<u8>) -> Xlsx<Cursor<Vec<u8>>> {
    calamine::open_workbook_from_rs(Cursor::new(bytes)).expect("valid xlsx")
}

fn cells(wb: &mut Xlsx<Cursor<Vec<u8>>>, sheet: &str) -> Vec<Vec<Data>> {
    wb.worksheet_range(sheet)
        .unwrap_or_else(|e| panic!("sheet {sheet}: {e}"))
        .rows()
        .map(|r| r.to_vec())
        .collect()
}

fn s(x: &str) -> Data {
    Data::String(x.to_string())
}

#[test]
fn layout_of_header_and_curves_sheets() {
    let las = read("sample.las");
    let mut wb = open(las.to_excel_bytes().unwrap());
    assert_eq!(wb.sheet_names(), vec!["Header", "Curves"]);

    let header = cells(&mut wb, "Header");
    assert_eq!(
        header[0],
        vec![
            s("Section"),
            s("Mnemonic"),
            s("Unit"),
            s("Value"),
            s("Description")
        ]
    );
    // one row per item: ~Version, ~Well, ~Parameter, ~Curves in that order
    let n = las.version.len() + las.well.len() + las.params.len() + las.curves.len();
    assert_eq!(header.len(), n + 1);
    assert_eq!(header[1][0], s("~Version"));
    assert_eq!(header[1][1], s("VERS"));
    assert_eq!(header[2][1], s("WRAP"));
    let first_well = 1 + las.version.len();
    assert_eq!(header[first_well][0], s("~Well"));
    assert_eq!(header[first_well][1], s("STRT"));
    assert_eq!(header[first_well][2], s("M"));
    assert_eq!(header[first_well][3], Data::Float(1670.0));
    let first_param = first_well + las.well.len();
    assert_eq!(header[first_param][0], s("~Parameter"));
    let first_curve = first_param + las.params.len();
    assert_eq!(header[first_curve][0], s("~Curves"));
    assert_eq!(header[first_curve][1], s("DEPT"));
    assert_eq!(header[first_curve][4], s("1  DEPTH"));
    assert_eq!(header.last().unwrap()[1], s("ILD"));

    let curves = cells(&mut wb, "Curves");
    let names: Vec<Data> = las.curves.iter().map(|c| s(c.mnemonic())).collect();
    assert_eq!(curves[0], names);
    assert_eq!(curves.len(), 1 + las["DEPT"].len());
    assert_eq!(curves[1][0], Data::Float(1670.0));
    assert_eq!(curves[2][0], Data::Float(1669.875));
    assert_eq!(curves[1][1], Data::Float(123.45));
}

#[test]
fn nan_is_an_empty_cell() {
    let las = lasio_rs::read_str(
        "~V\n VERS. 2.0 : v\n WRAP. NO : w\n~W\n STRT.M 1.0 : s\n STOP.M 3.0 : e\n STEP.M 1.0 : st\n NULL. -999.25 : n\n~C\n DEPT.M : d\n GR.API : g\n~A\n 1.0 10.5\n 2.0 -999.25\n 3.0 12.5\n",
    )
    .unwrap();
    let mut wb = open(las.to_excel_bytes().unwrap());
    let curves = cells(&mut wb, "Curves");
    assert_eq!(curves[2][1], Data::Empty);
    assert_eq!(curves[1][1], Data::Float(10.5));
    assert_eq!(curves[3][1], Data::Float(12.5));
}

#[test]
fn to_excel_writes_file_and_requires_xlsx_extension() {
    let las = read("sample.las");
    let dir = std::env::temp_dir();
    let path = dir.join(format!("lasio_rs_excel_{}.xlsx", std::process::id()));
    las.to_excel(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(&bytes[..2], b"PK");
    assert!(las.to_excel(dir.join("nope.csv")).is_err());
}

/// Cell-by-cell comparison with an xlsx written by Python lasio 0.34
/// (openpyxl) from the same file: tests/fixtures/py_lasio_sample.xlsx.
#[test]
fn matches_workbook_written_by_python_lasio() {
    let las = read("sample.las");
    let mut rust = open(las.to_excel_bytes().unwrap());
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("py_lasio_sample.xlsx"),
    )
    .unwrap();
    let mut py = open(bytes);
    assert_eq!(rust.sheet_names(), py.sheet_names());
    for sheet in ["Header", "Curves"] {
        let a = cells(&mut py, sheet);
        let b = cells(&mut rust, sheet);
        assert_eq!(a.len(), b.len(), "{sheet} row count");
        for (i, (ra, rb)) in a.iter().zip(&b).enumerate() {
            assert_eq!(ra, rb, "{sheet} row {}", i + 1);
        }
    }
}
