//! Port of lasio's `tests/test_write.py`.

mod common;
use common::*;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use lasio_rs::{CsvHeader, CsvOptions, CurveData, LasFile, UnitsLoc, Value, WriteOptions};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A unique path in the system temp dir (never inside tests/examples).
fn tmp_path(name: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "lasio_rs_test_write_{}_{}_{}",
        std::process::id(),
        n,
        name
    ))
}

/// Write to an in-memory buffer (lasio: `las.write(StringIO(), ...)`).
fn write_str(las: &mut LasFile, opts: &WriteOptions) -> String {
    las.write_string(opts).expect("write")
}

/// Read a text file like Python's text mode (universal newlines).
fn read_text(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .expect("read text")
        .replace("\r\n", "\n")
}

/// Python's `file.readlines()` (lines keep their `\n`).
fn readlines(path: &std::path::Path) -> Vec<String> {
    read_text(path)
        .split_inclusive('\n')
        .map(String::from)
        .collect()
}

#[test]
fn test_write_sect_widths_12() {
    // lasio writes to sys.stdout and captures it with capsys; an in-memory
    // buffer is equivalent.
    let mut las = read("sample_write_sect_widths_12.las");
    let out = write_str(&mut las, &WriteOptions::new().version(1.2));
    assert_eq!(out, read_text(&egfn("test_write_sect_widths_12.txt")));
}

#[test]
fn test_write_to_filename() {
    let mut las = read("sample_write_sect_widths_12.las");
    let path = tmp_path("test.las");
    las.write_to_path(&path, &WriteOptions::new().version(1.2))
        .unwrap();
    assert!(path.is_file());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn test_write_sect_widths_12_curves() {
    let mut las = read("sample_write_sect_widths_12.las");
    let s = write_str(&mut las, &WriteOptions::new().version(1.2));
    for start in ["D.M ", "A.US/M ", "B.K/M3 ", "C.V/V "] {
        assert!(s.contains(&format!("\n{start}")), "missing {start:?}");
    }
}

#[test]
fn test_write_sect_widths_20_narrow() {
    let mut las = read("sample_write_sect_widths_20_narrow.las");
    let s = write_str(&mut las, &WriteOptions::new().version(2.0));
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M   1670.0 : START DEPTH
STOP.M  1669.75 : STOP DEPTH
STEP.M   -0.125 : STEP
NULL.   -999.25 : NULL VALUE
COMP.       ANY : COMPANY
WELL.   AAAAA_2 : WELL
FLD .   WILDCAT : FIELD
LOC .        12 : LOCATION
PROV.   ALBERTA : PROVINCE
SRVC.   LOGGING : SERVICE COMPANY ARE YOU KIDDING THIS IS A REALLY REALLY LONG STRING
DATE. 13-DEC-86 : LOG DATE
UWI .  10012340 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M                 : 1  DEPTH
DT  .US/M 60 520 32 00 : 2  SONIC TRANSIT TIME
RHOB.K/M3 45 350 01 00 : 3  BULK DENSITY
NPHI.V/V  42 890 00 00 : 4  NEUTRON POROSITY
SFLU.OHMM 07 220 04 00 : 5  SHALLOW RESISTIVITY
SFLA.OHMM 07 222 01 00 : 6  SHALLOW RESISTIVITY
ILM .OHMM 07 120 44 00 : 7  MEDIUM RESISTIVITY
ILD .OHMM 07 120 46 00 : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
MUD .   GEL CHEM : MUD TYPE
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.       SAND : NEUTRON MATRIX
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 metres causing the data
between 625 metres and 615 metres to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

#[test]
fn test_write_sect_widths_20_wide() {
    let mut las = read("sample_write_sect_widths_20_wide.las");
    let s = write_str(&mut las, &WriteOptions::new().version(2.0));
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M                                                         1670.0 : START DEPTH
STOP.M                                                        1669.75 : STOP DEPTH
STEP.M                                                         -0.125 : STEP
NULL.                                                         -999.25 : NULL VALUE
COMP.                                            ANY OIL COMPANY INC. : COMPANY
WELL.                                                         AAAAA_2 : WELL
FLD .                                                         WILDCAT : FIELD
LOC .                                                  12-34-12-34W5M : LOCATION
PROV.                                                         ALBERTA : PROVINCE
SRVC. The company that did this logging has a very very long name.... : SERVICE COMPANY
DATE.                                                       13-DEC-86 : LOG DATE
UWI .                                                100123401234W500 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M                 : 1  DEPTH
DT  .US/M 60 520 32 00 : 2  SONIC TRANSIT TIME
RHOB.K/M3 45 350 01 00 : 3  BULK DENSITY
NPHI.V/V  42 890 00 00 : 4  NEUTRON POROSITY
SFLU.OHMM 07 220 04 00 : 5  SHALLOW RESISTIVITY
SFLA.OHMM 07 222 01 00 : 6  SHALLOW RESISTIVITY
ILM .OHMM 07 120 44 00 : 7  MEDIUM RESISTIVITY
ILD .OHMM 07 120 46 00 : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
MUD .   GEL CHEM : MUD TYPE
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.       SAND : NEUTRON MATRIX
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 metres causing the data
between 625 metres and 615 metres to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

#[test]
fn test_write_sample_empty_params() {
    let mut las = read("sample_write_empty_params.las");
    write_str(&mut las, &WriteOptions::new().version(2.0));
}

#[test]
fn test_df_curve_addition_on_export() {
    let mut las = read("sample.las");
    let mut df = las.df(false).unwrap();
    let ild = df.column("ILD").unwrap().to_f64_vec().unwrap();
    df.set_column(
        "ILD_COND",
        ild.iter().map(|x| 1000.0 / x).collect::<Vec<f64>>(),
    );
    // set_data_from_df(df, truncate=False)
    las.set_data_from_df(&df).unwrap();
    let s = write_str(
        &mut las,
        &WriteOptions::new().version(2.0).wrap(false).fmt("%.5f"),
    );
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : One line per depth step
~Well ------------------------------------------------------
STRT.M                  1670.0 :\x20
STOP.M                 1669.75 :\x20
STEP.M                  -0.125 :\x20
NULL.                  -999.25 :\x20
COMP.   # ANY OIL COMPANY LTD. : COMPANY
WELL.   ANY ET AL OIL WELL #12 : WELL
FLD .                     EDAM : FIELD
LOC .           A9-16-49-20W3M : LOCATION
PROV.             SASKATCHEWAN : PROVINCE
SRVC. ANY LOGGING COMPANY LTD. : SERVICE COMPANY
DATE.              25-DEC-1988 : LOG DATE
UWI .         100091604920W300 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT    .M     : 1  DEPTH
DT      .US/M  : 2  SONIC TRANSIT TIME
RHOB    .K/M3  : 3  BULK DENSITY
NPHI    .V/V   : 4   NEUTRON POROSITY
SFLU    .OHMM  : 5  RXO RESISTIVITY
SFLA    .OHMM  : 6  SHALLOW RESISTIVITY
ILM     .OHMM  : 7  MEDIUM RESISTIVITY
ILD     .OHMM  : 8  DEEP RESISTIVITY
ILD_COND.      :\x20
~Params ----------------------------------------------------
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.        0.0 : NEUTRON MATRIX(0=LIME,1=SAND,2=DOLO)
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 meters causing the data
between 625 meters and 615 meters to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000    9.46970
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000    9.46970
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000    9.46970
"
    );
}

#[test]
fn test_multi_curve_mnemonics_rewrite() {
    let mut las = read("sample_issue105_a.las");
    let s = write_str(
        &mut las,
        &WriteOptions::new().version(2.0).wrap(false).fmt("%.5f"),
    );
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : One line per depth step
~Well ------------------------------------------------------
STRT.M                  1670.0 :\x20
STOP.M                 1669.75 :\x20
STEP.M                  -0.125 :\x20
NULL.                  -999.25 :\x20
COMP.   # ANY OIL COMPANY LTD. : COMPANY
WELL.   ANY ET AL OIL WELL #12 : WELL
FLD .                     EDAM : FIELD
LOC .           A9-16-49-20W3M : LOCATION
PROV.             SASKATCHEWAN : PROVINCE
SRVC. ANY LOGGING COMPANY LTD. : SERVICE COMPANY
DATE.              25-DEC-1988 : LOG DATE
UWI .         100091604920W300 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M     : 1  DEPTH
RHO .ohmm  : curve 1,2,3
RHO .ohmm  : curve 10,20,30
RHO .ohmm  : curve 100,200,300
PHI .      : porosity
~Params ----------------------------------------------------
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.        0.0 : NEUTRON MATRIX(0=LIME,1=SAND,2=DOLO)
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 meters causing the data
between 625 meters and 615 meters to be invalid.
~ASCII -----------------------------------------------------
 1670.00000    1.00000   10.00000  100.00000    0.10000
 1669.87500    2.00000   20.00000  200.00000    0.20000
 1669.75000    3.00000   30.00000  300.00000    0.30000
"
    );
}

#[test]
fn test_multi_curve_missing_mnemonics_rewrite() {
    let mut las = read("sample_issue105_b.las");
    let s = write_str(
        &mut las,
        &WriteOptions::new().version(2.0).wrap(false).fmt("%.5f"),
    );
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : One line per depth step
~Well ------------------------------------------------------
STRT.M                  1670.0 :\x20
STOP.M                 1669.75 :\x20
STEP.M                  -0.125 :\x20
NULL.                  -999.25 :\x20
COMP.   # ANY OIL COMPANY LTD. : COMPANY
WELL.   ANY ET AL OIL WELL #12 : WELL
FLD .                     EDAM : FIELD
LOC .           A9-16-49-20W3M : LOCATION
PROV.             SASKATCHEWAN : PROVINCE
SRVC. ANY LOGGING COMPANY LTD. : SERVICE COMPANY
DATE.              25-DEC-1988 : LOG DATE
UWI .         100091604920W300 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M     : 1  DEPTH
    .ohmm  : curve 1,2,3
    .ohmm  : curve 10,20,30
    .ohmm  : curve 100,200,300
PHI .      : porosity
~Params ----------------------------------------------------
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.        0.0 : NEUTRON MATRIX(0=LIME,1=SAND,2=DOLO)
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 meters causing the data
between 625 meters and 615 meters to be invalid.
~ASCII -----------------------------------------------------
 1670.00000    1.00000   10.00000  100.00000    0.10000
 1669.87500    2.00000   20.00000  200.00000    0.20000
 1669.75000    3.00000   30.00000  300.00000    0.30000
"
    );
}

#[test]
fn test_write_units() {
    let mut las = read("sample.las");
    las.curves[0].unit = "FT".to_string();
    let s = write_str(
        &mut las,
        &WriteOptions::new().version(2.0).wrap(false).fmt("%.5f"),
    );
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : One line per depth step
~Well ------------------------------------------------------
STRT.FT                 1670.0 :\x20
STOP.FT                1669.75 :\x20
STEP.FT                 -0.125 :\x20
NULL.                  -999.25 :\x20
COMP.   # ANY OIL COMPANY LTD. : COMPANY
WELL.   ANY ET AL OIL WELL #12 : WELL
FLD .                     EDAM : FIELD
LOC .           A9-16-49-20W3M : LOCATION
PROV.             SASKATCHEWAN : PROVINCE
SRVC. ANY LOGGING COMPANY LTD. : SERVICE COMPANY
DATE.              25-DEC-1988 : LOG DATE
UWI .         100091604920W300 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.FT    : 1  DEPTH
DT  .US/M  : 2  SONIC TRANSIT TIME
RHOB.K/M3  : 3  BULK DENSITY
NPHI.V/V   : 4   NEUTRON POROSITY
SFLU.OHMM  : 5  RXO RESISTIVITY
SFLA.OHMM  : 6  SHALLOW RESISTIVITY
ILM .OHMM  : 7  MEDIUM RESISTIVITY
ILD .OHMM  : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.        0.0 : NEUTRON MATRIX(0=LIME,1=SAND,2=DOLO)
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 meters causing the data
between 625 meters and 615 meters to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

fn csv_lines(las: &LasFile, opts: &CsvOptions) -> Vec<String> {
    let path = tmp_path("test.csv");
    las.to_csv_path(&path, opts).unwrap();
    let lines = readlines(&path);
    std::fs::remove_file(&path).unwrap();
    lines
}

#[test]
#[allow(non_snake_case)]
fn test_to_csv_units_None() {
    let las = read("sample.las");
    let csv_output = csv_lines(
        &las,
        &CsvOptions {
            units_loc: UnitsLoc::None,
            ..Default::default()
        },
    );
    let proof_output = readlines(&egfn("sample.las_units-none.csv"));
    assert_eq!(csv_output[0], proof_output[0]);
}

#[test]
fn test_to_csv_units_line() {
    let las = read("sample.las");
    let csv_output = csv_lines(
        &las,
        &CsvOptions {
            units_loc: UnitsLoc::Line,
            ..Default::default()
        },
    );
    let proof_output = readlines(&egfn("sample.las_units-line.csv"));
    assert_eq!(csv_output[0], proof_output[0]);
    assert_eq!(csv_output[1], proof_output[1]);
}

#[test]
fn test_to_csv_units_parentheses() {
    let las = read("sample.las");
    let csv_output = csv_lines(
        &las,
        &CsvOptions {
            units_loc: UnitsLoc::Parentheses,
            ..Default::default()
        },
    );
    let proof_output = readlines(&egfn("sample.las_units-parentheses.csv"));
    assert_eq!(csv_output[0], proof_output[0]);
}

#[test]
fn test_to_csv_units_brackets() {
    let las = read("sample.las");
    let csv_output = csv_lines(
        &las,
        &CsvOptions {
            units_loc: UnitsLoc::Brackets,
            ..Default::default()
        },
    );
    let proof_output = readlines(&egfn("sample.las_units-brackets.csv"));
    assert_eq!(csv_output[0], proof_output[0]);
}

#[test]
fn test_to_csv_specify_mnemonics() {
    let las = read("sample.las");
    let names: Vec<String> = (0..las.curves.len()).map(|i| i.to_string()).collect();
    let csv_output = csv_lines(
        &las,
        &CsvOptions {
            mnemonics: CsvHeader::Custom(names),
            ..Default::default()
        },
    );
    assert_eq!(csv_output[0], "0,1,2,3,4,5,6,7\n");
}

#[test]
fn test_to_csv_specify_units() {
    let las = read("sample.las");
    let units: Vec<String> = (0..las.curves.len()).map(|i| i.to_string()).collect();
    let csv_output = csv_lines(
        &las,
        &CsvOptions {
            units: CsvHeader::Custom(units),
            ..Default::default()
        },
    );
    assert_eq!(csv_output[1], "0,1,2,3,4,5,6,7\n");
}

#[test]
fn test_rename_and_write_curve_mnemonic() {
    let mut las = read("sample.las");
    for curve in las.curves.iter_mut() {
        if curve.mnemonic() != "DEPT" {
            let new = format!("New_{}", curve.mnemonic());
            curve.set_mnemonic(new);
        }
    }
    let s = write_str(&mut las, &WriteOptions::new().version(2.0));
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M                  1670.0 :\x20
STOP.M                 1669.75 :\x20
STEP.M                  -0.125 :\x20
NULL.                  -999.25 :\x20
COMP.   # ANY OIL COMPANY LTD. : COMPANY
WELL.   ANY ET AL OIL WELL #12 : WELL
FLD .                     EDAM : FIELD
LOC .           A9-16-49-20W3M : LOCATION
PROV.             SASKATCHEWAN : PROVINCE
SRVC. ANY LOGGING COMPANY LTD. : SERVICE COMPANY
DATE.              25-DEC-1988 : LOG DATE
UWI .         100091604920W300 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT    .M     : 1  DEPTH
New_DT  .US/M  : 2  SONIC TRANSIT TIME
New_RHOB.K/M3  : 3  BULK DENSITY
New_NPHI.V/V   : 4   NEUTRON POROSITY
New_SFLU.OHMM  : 5  RXO RESISTIVITY
New_SFLA.OHMM  : 6  SHALLOW RESISTIVITY
New_ILM .OHMM  : 7  MEDIUM RESISTIVITY
New_ILD .OHMM  : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.        0.0 : NEUTRON MATRIX(0=LIME,1=SAND,2=DOLO)
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 meters causing the data
between 625 meters and 615 meters to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

#[test]
fn test_write_large_depths() {
    let mut las = read("sample.las");
    las.curves[0].data = las.curves[0].data.scaled(10.5 + 0.1).unwrap();
    let path = tmp_path("write_large_depths.las");
    las.write_to_path(&path, &WriteOptions::new()).unwrap();
    let las2 = LasFile::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let a = las.curves[0].data.to_f64_vec().unwrap();
    let b = las2.curves[0].data.to_f64_vec().unwrap();
    assert_eq!(a, b);
}

#[test]
fn test_write_single_step() {
    let mut las = read("single_step_20.las");
    let s = write_str(&mut las, &WriteOptions::new().version(2.0));
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M                  1670.0 : START DEPTH
STOP.M                  1670.0 : STOP DEPTH
STEP.M                     0.0 : STEP
NULL.                  -999.25 : NULL VALUE
COMP.     ANY OIL COMPANY INC. : COMPANY
WELL.                  AAAAA_2 : WELL
FLD .                  WILDCAT : FIELD
LOC .           12-34-12-34W5M : LOCATION
PROV.                  ALBERTA : PROVINCE
SRVC. ANY LOGGING COMPANY INC. : SERVICE COMPANY
DATE.                13-DEC-86 : LOG DATE
UWI .         100123401234W500 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M                 : 1  DEPTH
DT  .US/M 60 520 32 00 : 2  SONIC TRANSIT TIME
RHOB.K/M3 45 350 01 00 : 3  BULK DENSITY
NPHI.V/V  42 890 00 00 : 4  NEUTRON POROSITY
SFLU.OHMM 07 220 04 00 : 5  SHALLOW RESISTIVITY
SFLA.OHMM 07 222 01 00 : 6  SHALLOW RESISTIVITY
ILM .OHMM 07 120 44 00 : 7  MEDIUM RESISTIVITY
ILD .OHMM 07 120 46 00 : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
MUD .   GEL CHEM : MUD TYPE
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.       SAND : NEUTRON MATRIX
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 metres causing the data
between 625 metres and 615 metres to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

/// lasio's expected output for `1.2/sample.las` written as version 2.0
/// (identical in `test_write_12_to_20_ver_in_mem_is_12` and
/// `test_write_12_to_20_ver`).
const SAMPLE_12_AS_20: &str = "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M                  1670.0 :\x20
STOP.M                 1669.75 :\x20
STEP.M                  -0.125 :\x20
NULL.                  -999.25 :\x20
COMP.   # ANY OIL COMPANY LTD. : COMPANY
WELL.   ANY ET AL OIL WELL #12 : WELL
FLD .                     EDAM : FIELD
LOC .           A9-16-49-20W3M : LOCATION
PROV.             SASKATCHEWAN : PROVINCE
SRVC. ANY LOGGING COMPANY LTD. : SERVICE COMPANY
DATE.              25-DEC-1988 : LOG DATE
UWI .         100091604920W300 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M     : 1  DEPTH
DT  .US/M  : 2  SONIC TRANSIT TIME
RHOB.K/M3  : 3  BULK DENSITY
NPHI.V/V   : 4   NEUTRON POROSITY
SFLU.OHMM  : 5  RXO RESISTIVITY
SFLA.OHMM  : 6  SHALLOW RESISTIVITY
ILM .OHMM  : 7  MEDIUM RESISTIVITY
ILD .OHMM  : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.        0.0 : NEUTRON MATRIX(0=LIME,1=SAND,2=DOLO)
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 meters causing the data
between 625 meters and 615 meters to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
";

#[test]
fn test_write_12_to_20_ver_in_mem_is_12() {
    let mut las = read("1.2/sample.las");
    let s = write_str(&mut las, &WriteOptions::new().version(2.0));
    assert!(las.version["VERS"].value == 1.2);
    assert_eq!(s, SAMPLE_12_AS_20);
}

#[test]
fn test_write_12_to_20_ver() {
    let mut las = read("1.2/sample.las");
    las.version["VERS"].value = Value::Int(2);
    let s = write_str(&mut las, &WriteOptions::new());
    assert!(las.version["VERS"].value != 1.2);
    assert_eq!(s, SAMPLE_12_AS_20);
}

#[test]
fn test_write_20_to_12_ver_in_mem_is_20() {
    let mut las = read("2.0/sample_2.0.las");
    let s = write_str(&mut las, &WriteOptions::new().version(1.2));
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS. 1.2 : CWLS LOG ASCII STANDARD - VERSION 1.2
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M         1670.0 : START DEPTH
STOP.M        1669.75 : STOP DEPTH
STEP.M         -0.125 : STEP
NULL.         -999.25 : NULL VALUE
COMP.         COMPANY : ANY OIL COMPANY INC.
WELL.            WELL : AAAAA_2
FLD .           FIELD : WILDCAT
LOC .        LOCATION : 12-34-12-34W5M
PROV.        PROVINCE : ALBERTA
SRVC. SERVICE COMPANY : ANY LOGGING COMPANY INC.
DATE.        LOG DATE : 13-DEC-86
UWI .  UNIQUE WELL ID : 100123401234W500
~Curve Information -----------------------------------------
DEPT.M                 : 1  DEPTH
DT  .US/M 60 520 32 00 : 2  SONIC TRANSIT TIME
RHOB.K/M3 45 350 01 00 : 3  BULK DENSITY
NPHI.V/V  42 890 00 00 : 4  NEUTRON POROSITY
SFLU.OHMM 07 220 04 00 : 5  SHALLOW RESISTIVITY
SFLA.OHMM 07 222 01 00 : 6  SHALLOW RESISTIVITY
ILM .OHMM 07 120 44 00 : 7  MEDIUM RESISTIVITY
ILD .OHMM 07 120 46 00 : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
MUD .   GEL CHEM : MUD TYPE
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.       SAND : NEUTRON MATRIX
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 metres causing the data
between 625 metres and 615 metres to be invalid.
~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

#[test]
fn test_write_empty_text_value() {
    let mut las = read("sample.las");
    las.well["WELL"].value = Value::Str(String::new());
    las.well["COMP"].value = Value::None;
    let path = tmp_path("test.las");
    las.write_to_path(&path, &WriteOptions::new().version(2.0))
        .unwrap();

    let las2 = LasFile::read(&path).unwrap();
    assert!(las2.well["WELL"].value == "");
    assert_eq!(las2.well["WELL"].unit, "");
    assert!(las2.well["COMP"].value == "");
    assert_eq!(las2.well["COMP"].unit, "");

    std::fs::remove_file(&path).unwrap();
}

#[test]
fn test_step_unchanged_by_write() {
    let mut las = read("2.0/sample_2.0.las");
    las.well.set_item_value("UWI", "123456789").unwrap();
    let path = tmp_path("test.las");
    las.write_to_path(&path, &WriteOptions::new().version(2.0))
        .unwrap();
    assert!(las.well["STEP"].value == -0.125);

    std::fs::remove_file(&path).unwrap();
}

/// `np.arange(start, stop, step)` for floats.
fn arange(start: f64, stop: f64, step: f64) -> Vec<f64> {
    let n = ((stop - start) / step).ceil() as usize;
    (0..n).map(|i| start + i as f64 * step).collect()
}

#[test]
fn test_step_unchanged_by_write_2() {
    let testfn = tmp_path("test.las");
    let dstart = 205.283;
    let dstop = 1740.1034;
    let dstep = 0.1524;

    let mut las = LasFile::new();

    let depths = arange(dstart, dstop, dstep);
    las.append_curve("DEPTH", CurveData::Float(depths), "m", "", "");
    las.write_to_path(&testfn, &WriteOptions::new().version(2.0))
        .unwrap();
    assert!(las.well["STEP"].value == "0.15240");

    std::fs::remove_file(&testfn).unwrap();
}

#[test]
fn test_wrong_stop_value() {
    let testfn = tmp_path("test.las");
    let mut las = read("2.0/sample_2.0_wrong_stop_value.las");
    las.write_to_path(&testfn, &WriteOptions::new().version(2.0))
        .unwrap();
    assert!(las.well["STOP"].value == "1669.75000");
    assert!(las.well["STEP"].value == "-0.12500");

    std::fs::remove_file(&testfn).unwrap();
}

#[test]
fn test_write_empty_las() {
    let mut las = LasFile::new();
    let s = write_str(&mut las, &WriteOptions::new().version(2.0));
    assert_eq!(
        s,
        "~Version ---------------------------------------------------
VERS.   2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.    NO : One line per depth step
DLM . SPACE : Column Data Section Delimiter
~Well ------------------------------------------------------
STRT.m       0 : START DEPTH
STOP.m       0 : STOP DEPTH
STEP.m       0 : STEP
NULL. -9999.25 : NULL VALUE
COMP.          : COMPANY
WELL.          : WELL
FLD .          : FIELD
LOC .          : LOCATION
PROV.          : PROVINCE
CNTY.          : COUNTY
STAT.          : STATE
CTRY.          : COUNTRY
SRVC.          : SERVICE COMPANY
DATE.          : DATE
UWI .          : UNIQUE WELL ID
API .          : API NUMBER
~Curve Information -----------------------------------------
~Params ----------------------------------------------------
~Other -----------------------------------------------------
~ASCII -----------------------------------------------------
"
    );
}

/// Header part (everything before the data section title) of
/// `2.0/sample_2.0.las` written with default options.
const SAMPLE_20_HEADER: &str = "~Version ---------------------------------------------------
VERS. 2.0 : CWLS log ASCII Standard -VERSION 2.0
WRAP.  NO : ONE LINE PER DEPTH STEP
~Well ------------------------------------------------------
STRT.M                  1670.0 : START DEPTH
STOP.M                 1669.75 : STOP DEPTH
STEP.M                  -0.125 : STEP
NULL.                  -999.25 : NULL VALUE
COMP.     ANY OIL COMPANY INC. : COMPANY
WELL.                  AAAAA_2 : WELL
FLD .                  WILDCAT : FIELD
LOC .           12-34-12-34W5M : LOCATION
PROV.                  ALBERTA : PROVINCE
SRVC. ANY LOGGING COMPANY INC. : SERVICE COMPANY
DATE.                13-DEC-86 : LOG DATE
UWI .         100123401234W500 : UNIQUE WELL ID
~Curve Information -----------------------------------------
DEPT.M                 : 1  DEPTH
DT  .US/M 60 520 32 00 : 2  SONIC TRANSIT TIME
RHOB.K/M3 45 350 01 00 : 3  BULK DENSITY
NPHI.V/V  42 890 00 00 : 4  NEUTRON POROSITY
SFLU.OHMM 07 220 04 00 : 5  SHALLOW RESISTIVITY
SFLA.OHMM 07 222 01 00 : 6  SHALLOW RESISTIVITY
ILM .OHMM 07 120 44 00 : 7  MEDIUM RESISTIVITY
ILD .OHMM 07 120 46 00 : 8  DEEP RESISTIVITY
~Params ----------------------------------------------------
MUD .   GEL CHEM : MUD TYPE
BHT .DEGC   35.5 : BOTTOM HOLE TEMPERATURE
BS  .MM    200.0 : BIT SIZE
FD  .K/M3 1000.0 : FLUID DENSITY
MATR.       SAND : NEUTRON MATRIX
MDEN.     2710.0 : LOGGING MATRIX DENSITY
RMF .OHMM  0.216 : MUD FILTRATE RESISTIVITY
DFD .K/M3 1525.0 : DRILL FLUID DENSITY
~Other -----------------------------------------------------
Note: The logging tools became stuck at 625 metres causing the data
between 625 metres and 615 metres to be invalid.
";

/// Data rows of `2.0/sample_2.0.las` written with default options.
const SAMPLE_20_ROWS: &str =
    " 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
";

#[test]
fn test_write_data_section_header_default() {
    // Verify default behavior
    let mut las = read("2.0/sample_2.0.las");
    let s = write_str(&mut las, &WriteOptions::new());
    let expected = format!(
        "{SAMPLE_20_HEADER}~ASCII -----------------------------------------------------\n{SAMPLE_20_ROWS}"
    );
    assert_eq!(s, expected);
}

#[test]
fn test_write_data_section_header_with_curve_names() {
    // Verify that the Curve headers are included in the ~ASCII data_header
    let mut las = read("2.0/sample_2.0.las");
    let s = write_str(
        &mut las,
        &WriteOptions::new()
            .mnemonics_header(true)
            .data_section_header("~ASCII"),
    );
    let expected = format!(
        "{SAMPLE_20_HEADER}~ASCII  DEPT         DT       RHOB       NPHI       SFLU       SFLA        ILM        ILD\n{SAMPLE_20_ROWS}"
    );
    assert_eq!(s, expected);
}

#[test]
fn test_write_data_section_header_renamed_with_curve_names() {
    // Verify that the Curve headers are included in the ~A data_header
    let mut las = read("2.0/sample_2.0.las");
    let s = write_str(
        &mut las,
        &WriteOptions::new()
            .mnemonics_header(true)
            .data_section_header("~A"),
    );
    let expected = format!(
        "{SAMPLE_20_HEADER}~A     DEPT         DT       RHOB       NPHI       SFLU       SFLA        ILM        ILD\n{SAMPLE_20_ROWS}"
    );
    assert_eq!(s, expected);
}

#[test]
fn test_data_section_format_default() {
    let mut las = read_st("2.0", "sample_2.0.las");
    let s = write_str(&mut las, &WriteOptions::new());
    // s.seek(1665)
    assert_eq!(
        &s[1665..],
        "~ASCII -----------------------------------------------------
 1670.00000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.87500  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
 1669.75000  123.45000 2550.00000    0.45000  123.45000  123.45000  110.20000  105.60000
"
    );
}

#[test]
fn test_data_section_format_combined_parameters() {
    let mut las = read_st("2.0", "sample_2.0.las");
    let empty_lhs_spacer = "";
    let comma_spacer = ",";
    let no_padding = -1;
    let s = write_str(
        &mut las,
        &WriteOptions::new()
            .lhs_spacer(empty_lhs_spacer)
            .spacer(comma_spacer)
            .len_numeric_field(no_padding),
    );
    // s.seek(1665)
    assert_eq!(
        &s[1665..],
        "~ASCII -----------------------------------------------------
1670.00000,123.45000,2550.00000,0.45000,123.45000,123.45000,110.20000,105.60000
1669.87500,123.45000,2550.00000,0.45000,123.45000,123.45000,110.20000,105.60000
1669.75000,123.45000,2550.00000,0.45000,123.45000,123.45000,110.20000,105.60000
"
    );
}

#[test]
fn test_write_changed_file() {
    // Pull-Request: 555:Fix problem when writing with changed data (different
    // number of depth rows)
    let mut las = read("logging_levels.las");

    let df = las.df(false).unwrap();
    let last = df.len() - 1;
    let new_df = df.filter_rows(|i| i != last);
    assert_eq!(new_df.len() + 1, df.len());

    las.set_data_from_df(&new_df).unwrap();

    let out_file = tmp_path("logging_levels_clipped.las");
    las.write_to_path(&out_file, &WriteOptions::new()).unwrap();
    let las2 = LasFile::read(&out_file).unwrap();
    std::fs::remove_file(&out_file).unwrap();

    // np.allclose(new_df, las2.df(), equal_nan=True): compares the column
    // values (not the index).
    let df2 = las2.df(false).unwrap();
    assert_eq!(new_df.data.len(), df2.data.len());
    for (a, b) in new_df.data.iter().zip(df2.data.iter()) {
        assert_allclose(&a.to_f64_vec().unwrap(), &b.to_f64_vec().unwrap());
    }
}
