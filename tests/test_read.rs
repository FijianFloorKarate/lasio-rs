//! Port of lasio's `tests/test_read.py`.

mod common;
use common::*;

use std::collections::HashMap;

use lasio_rs::reader::num_value;
use lasio_rs::{
    DType, DTypes, DataValue, Engine, LasError, LasFile, Policy, ReadOptions, Value, WriteOptions,
};

fn mnemonics(las: &LasFile) -> Vec<String> {
    las.curves
        .iter()
        .map(|c| c.mnemonic().to_string())
        .collect()
}

fn ok(path: std::path::PathBuf) -> LasFile {
    LasFile::read(&path).unwrap_or_else(|e| panic!("reading {path:?}: {e}"))
}

#[test]
fn test_read_v12_sample() {
    ok(stegfn("1.2", "sample.las"));
}

#[test]
fn test_read_v12_sample_curve_api() {
    ok(stegfn("1.2", "sample_curve_api.las"));
}

#[test]
fn test_read_v12_sample_minimal() {
    ok(stegfn("1.2", "sample_minimal.las"));
}

#[test]
fn test_read_v12_sample_wrapped() {
    ok(stegfn("1.2", "sample_wrapped.las"));
}

#[test]
fn test_read_v2_sample() {
    ok(stegfn("2.0", "sample_2.0.las"));
}

#[test]
fn test_read_v2_sample_based() {
    ok(stegfn("2.0", "sample_2.0_based.las"));
}

#[test]
fn test_read_v2_sample_minimal() {
    ok(stegfn("2.0", "sample_2.0_minimal.las"));
}

#[test]
fn test_read_v2_sample_wrapped() {
    ok(stegfn("2.0", "sample_2.0_wrapped.las"));
}

#[test]
fn test_read_v2_1_sample() {
    ok(egfn("sample_2.1.las"));
}

#[test]
fn test_dodgy_param_sect() {
    let res = LasFile::read(egfn("dodgy_param_sect.las"));
    assert!(matches!(res, Err(LasError::Header(_))), "{res:?}");
}

#[test]
fn test_ignore_header_errors() {
    read_with(
        "dodgy_param_sect.las",
        &ReadOptions::new().ignore_header_errors(true),
    );
}

#[test]
fn test_mnemonic_good() {
    let las = read("mnemonic_good.las");
    assert_eq!(
        mnemonics(&las),
        ["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    );
}

#[test]
fn test_mnemonic_duplicate() {
    let las = read("mnemonic_duplicate.las");
    assert_eq!(
        mnemonics(&las),
        ["DEPT", "DT", "RHOB", "NPHI", "SFLU:1", "SFLU:2", "ILM", "ILD"]
    );
}

#[test]
fn test_mnemonic_leading_period() {
    let las = read("mnemonic_leading_period.las");
    assert_eq!(
        mnemonics(&las),
        ["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    );
}

#[test]
fn test_mnemonic_missing() {
    let las = read("mnemonic_missing.las");
    assert_eq!(
        mnemonics(&las),
        ["DEPT", "DT", "RHOB", "NPHI", "UNKNOWN", "SFLA", "ILM", "ILD"]
    );
}

#[test]
fn test_mnemonic_missing_multiple() {
    let las = read("mnemonic_missing_multiple.las");
    assert_eq!(
        mnemonics(&las),
        [
            "DEPT",
            "DT",
            "RHOB",
            "NPHI",
            "UNKNOWN:1",
            "UNKNOWN:2",
            "ILM",
            "ILD"
        ]
    );
}

#[test]
fn test_multi_curve_mnemonics() {
    let las = read("sample_issue105_a.las");
    assert_eq!(las.keys(), mnemonics(&las));
    assert_eq!(las.keys(), ["DEPT", "RHO:1", "RHO:2", "RHO:3", "PHI"]);
}

#[test]
fn test_multi_missing_curve_mnemonics() {
    let las = read("sample_issue105_b.las");
    assert_eq!(las.keys(), mnemonics(&las));
    assert_eq!(
        las.keys(),
        ["DEPT", "UNKNOWN:1", "UNKNOWN:2", "UNKNOWN:3", "PHI"]
    );
}

#[test]
fn test_multi_curve_mnemonics_gr() {
    let las = read("sample_issue105_c.las");
    assert_eq!(las.keys(), mnemonics(&las));
    assert_eq!(
        las.keys(),
        ["DEPT", "GR:1", "GR:2", "GR[0]", "GR[1]", "GR[2]", "GR[3]", "GR[4]", "GR[5]"]
    );
}

#[test]
fn test_inf_uwi() {
    let las = read_st("2.0", "sample_2.0_inf_uwi.las");
    assert_eq!(las.well["UWI"].value, "300E074350061450");
}

#[test]
fn test_v12_inf_uwi_leading_zero_value() {
    let las = read_st("1.2", "sample_inf_uwi_leading_zero.las");
    assert_eq!(las.well["UWI"].value, "05001095820000");
    assert!(las.well["STRT"].value.is_number());
}

#[test]
fn test_v12_inf_api_leading_zero_value() {
    let las = read_st("1.2", "sample_inf_api_leading_zero.las");
    assert_eq!(las.well["API"].value, "05001095820000");
    assert!(las.well["STRT"].value.is_number());
}

#[test]
fn test_v2_inf_uwi_leading_zero_value() {
    let las = read_st("2.0", "sample_2.0_inf_uwi_leading_zero.las");
    assert_eq!(las.well["UWI"].value, "05001095820000");
    assert!(las.well["STRT"].value.is_number());
}

#[test]
fn test_v2_inf_api_leading_zero_value() {
    let las = read_st("2.0", "sample_2.0_inf_api_leading_zero.las");
    assert_eq!(las.well["API"].value, "05001095820000");
    assert!(las.well["STRT"].value.is_number());
}

#[test]
fn test_missing_vers_loads() {
    read("missing_vers.las");
}

#[test]
fn test_missing_vers_missing_headeritem() {
    let las = read("missing_vers.las");
    assert!(!las.version.contains("VERS"));
}

#[test]
fn test_missing_vers_write_version_none_fails() {
    let mut las = read("missing_vers.las");
    let res = las.write_string(&WriteOptions::new());
    assert!(matches!(res, Err(LasError::Key(_))), "{res:?}");
}

#[test]
fn test_missing_vers_write_version_specified_works() {
    let mut las = read("missing_vers.las");
    las.write_string(&WriteOptions::new().version(1.2)).unwrap();
}

#[test]
fn test_missing_wrap_loads() {
    read("missing_wrap.las");
}

#[test]
fn test_missing_wrap_missing_headeritem() {
    let las = read("missing_wrap.las");
    assert!(!las.version.contains("WRAP"));
}

#[test]
fn test_missing_wrap_write_wrap_none_fails() {
    let mut las = read("missing_wrap.las");
    let res = las.write_string(&WriteOptions::new());
    assert!(matches!(res, Err(LasError::Key(_))), "{res:?}");
}

#[test]
fn test_missing_wrap_write_wrap_specified_works() {
    let mut las = read("missing_wrap.las");
    las.write_string(&WriteOptions::new().wrap(true)).unwrap();
}

#[test]
fn test_missing_null_loads() {
    read("missing_null.las");
}

#[test]
fn test_missing_null_missing_headeritem() {
    let las = read("missing_null.las");
    assert!(!las.well.contains("NULL"));
}

#[test]
fn test_barebones() {
    let las = read("barebones.las");
    assert_eq!(las["DEPT"].get(1).unwrap(), 201.0);
}

#[test]
fn test_barebones_missing_all_sections() {
    let las = read("barebones2.las");
    assert_eq!(las.curves.at(-1).unwrap().mnemonic(), "UNKNOWN:8");
}

#[test]
fn test_not_a_las_file() {
    let res = LasFile::read(egfn("not_a_las_file.las"));
    assert!(matches!(res, Err(LasError::Key(_))), "{res:?}");
}

#[test]
fn test_comma_decimal_mark_data() {
    let las = read("comma_decimal_mark.las");
    assert_eq!(las["SFLU"].get(1).unwrap(), 123.42);
}

#[test]
fn test_comma_decimal_mark_params() {
    let las = read("comma_decimal_mark.las");
    assert_eq!(las.params["MDEN"].value, 2710.1);
}

#[test]
fn test_missing_a_section() {
    let las = read("missing_a_section.las");
    assert_eq!(las.data().unwrap().size(), 0);
}

#[test]
fn test_blank_line_in_header() {
    let las = read("blank_line.las");
    assert_eq!(las.curves[0].mnemonic(), "DEPT");
}

#[test]
fn test_duplicate_step() {
    read("duplicate_step.las");
}

#[test]
fn test_blank_line_at_start() {
    read("blank_line_start.las");
}

#[test]
#[allow(non_snake_case)]
fn test_missing_STRT_STOP() {
    let las = read("sample_TVD.las");
    assert_eq!(las.well.len(), 12);
}

#[test]
#[allow(non_snake_case)]
fn test_UWI_API_leading_zero() {
    let las = read("UWI_API_leading_zero.las");
    assert_eq!(las.well["UWI"].value, "05123370660000");
}

#[test]
fn test_sparse_curves() {
    let las = read("sparse_curves.las");
    assert_eq!(
        las.curves.keys(),
        ["DEPT", "DT", "RHOB", "NPHI", "SFLU", "SFLA", "ILM", "ILD"]
    );
}

#[test]
fn test_issue92() {
    read_with(
        "issue92.las",
        &ReadOptions::new().ignore_header_errors(true),
    );
}

/// The capsys half of the Python test (no "is empty" message printed to
/// stdout) is not portable; only the header assertion is.
#[test]
fn test_emptyparam() {
    let las = read("emptyparam.las");
    let sect = las.section("Parameter").unwrap();
    assert!(sect.is_empty());
    assert!(las.params.is_empty());
}

#[test]
fn test_data_characters_1() {
    let las = read("data_characters.las");
    assert_eq!(las["TIME"].get(0).unwrap(), "00:00:00");
}

#[test]
fn test_data_characters_2() {
    let las = read("data_characters.las");
    assert_eq!(las["DATE"].get(0).unwrap(), "01-Jan-20");
}

#[test]
fn test_data_characters_numeric() {
    let las = read("data_characters_numeric.las");
    assert_eq!(las["DATE"].get(0).unwrap(), "2020-01-01");
}

/// pandas dtype checks mapped onto the crate's `DataFrame` dtypes.
#[test]
fn test_data_characters_types() {
    let las = read("data_characters.las");
    let df = las.df(false).unwrap();
    assert_eq!(df.index.dtype(), DType::Str);
    assert_eq!(df.column("DATE").unwrap().dtype(), DType::Str);
    // DEPT is a column (index is TIME)
    assert_eq!(df.column("DEPT").unwrap().dtype(), DType::Float);
    assert_eq!(df.column("ARC_GR_UNC_RT").unwrap().dtype(), DType::Float);
}

#[test]
fn test_strip_square_brackets() {
    let las = read("sample_bracketed_units.las");
    assert_eq!(las.curves[0].unit, "M");
}

#[test]
fn test_index_unit_equals_f() {
    let las = read_with("autodepthindex_M.las", &ReadOptions::new().index_unit("f"));
    let ft = las.depth_ft().unwrap();
    let idx = las.index().unwrap().to_f64_vec().unwrap();
    assert_eq!(ft, idx);
}

#[test]
fn test_index_unit_equals_m() {
    let las = read_with("autodepthindex_M.las", &ReadOptions::new().index_unit("m"));
    let ft = las.depth_ft().unwrap();
    let idx = las.index().unwrap().to_f64_vec().unwrap();
    assert_eq!(ft.len(), idx.len());
    assert!(ft[1..].iter().zip(&idx[1..]).all(|(a, b)| a != b));
}

/// lasio re-raises numpy's reshape `ValueError`; the crate documents that
/// this case maps to `LasError::Data` (see `src/error.rs`).
#[test]
fn test_read_incorrect_shape() {
    let res = LasFile::read(egfn("sample_lastcolblanked.las"));
    assert!(
        matches!(&res, Err(LasError::Data(m)) if m.contains("Cannot reshape")),
        "{res:?}"
    );
}

#[test]
fn test_dot_delimiter_issue_264() {
    let las = read_st("1.2", "issue-264-dot-delimiter.las");
    assert_eq!(
        mnemonics(&las),
        ["DEPT", "SPEED", "COND.", "GAMMA", "I. RES."]
    );
    let units: Vec<&str> = las.curves.iter().map(|c| c.unit.as_str()).collect();
    assert_eq!(units, ["FT", "M/MIN", "MS/M", "CPS", "OHM-M"]);
    for c in las.curves.iter() {
        assert_eq!(c.value, "");
    }
}

#[test]
fn test_issue_201_non_delimiter_colon_start() {
    let las = read("colon_pick_start.las");
    assert_eq!(las.params["TCS"].descr, "Time Circ. Stopped");
    assert_eq!(las.params["TIML"].unit, "hh:mm");
    assert_eq!(las.params["TIML"].value, "23:15 23-JAN-2001");
    assert_eq!(las.params["TIML"].descr, "Time Logger: At Bottom");
}

#[test]
fn test_issue_201_non_delimiter_colon_end() {
    let las = read("colon_pick_end.las");
    assert_eq!(las.params["TCS"].descr, "Time Circ. Stopped");
    assert_eq!(las.params["TIML"].unit, "hh:mm");
    assert_eq!(las.params["TIML"].value, "23:15 23-JAN-2001");
    assert_eq!(las.params["TIML"].descr, "Time Logger At Bottom:");
}

#[test]
fn test_header_only_file() {
    let las = read("header_only.las");
    assert_eq!(las.well["STRT"].value, 9000.0);
    assert_eq!(las.well["STOP"].value, 10000.0);
    assert_eq!(las.curves[0].mnemonic(), "DEPT");
    assert_eq!(las.curves[0].unit, "ft");
    assert_eq!(las.curves[12].mnemonic(), "WPHI_FIT[1]");
    assert_eq!(las.curves.len(), 21);
}

#[test]
fn test_read_cyrillic_depth_unit() {
    let las = read("sample_cyrillic_depth_unit.las");
    assert_eq!(las.index_unit.as_deref(), Some("M"));
}

/// `SectionParser("~C").num(None) is None`: the crate exposes `num` as free
/// functions; `num_value` is the non-string variant.
#[test]
fn test_section_parser_num_except_pass() {
    assert_eq!(num_value(&Value::None), Value::None);
}

#[test]
fn test_skip_comments_in_data_section() {
    let las = read("skip_data_section_comments.las");
    assert_eq!(las.curves[0].data, [0.3, 0.4, 0.5, 0.6]);
}

#[test]
fn test_quoted_substrings_in_data_section() {
    let las = read("lasio_issue_271.las");
    assert_eq!(
        las.curves[2].data,
        [
            "pick_alpha",
            "pick_beta",
            "pick gamma",
            "pick delta",
            "pick_epsilon"
        ]
    );
}

#[test]
fn test_read_v2_sample_empty_other_section() {
    let las = read_st("2.0", "sample_2.0_empty_other_section.las");
    assert_eq!(las.other, "");
    assert_eq!(las.data().unwrap().get(0, 0).unwrap(), 1670.0);
}

#[test]
fn test_sample_dtypes_specified() {
    let las = read_with(
        "sample_str_in_data.las",
        &ReadOptions::new()
            .read_policy(Policy::none())
            .dtypes(DTypes::List(vec![
                DType::Float,
                DType::Str,
                DType::Int,
                DType::Float,
            ])),
    );
    // DT_STR
    assert!(matches!(las.curves[1].data.get(0), Some(DataValue::Str(_))));
    // RHOB_INT: not a float
    assert!(!matches!(
        las.curves[2].data.get(0),
        Some(DataValue::Float(_))
    ));
    // NPHI_FLOAT
    assert!(matches!(
        las.curves[3].data.get(0),
        Some(DataValue::Float(_))
    ));
}

#[test]
fn test_sample_dtypes_specified_as_dict() {
    let mut m = HashMap::new();
    m.insert("NPHI_FLOAT".to_string(), DType::Str);
    let las = read_with(
        "sample_str_in_data.las",
        &ReadOptions::new()
            .read_policy(Policy::none())
            .dtypes(DTypes::Map(m)),
    );
    assert!(matches!(
        las.curves[2].data.get(0),
        Some(DataValue::Float(_))
    ));
    assert!(matches!(las.curves[3].data.get(0), Some(DataValue::Str(_))));
}

#[test]
fn test_sample_dtypes_specified_as_false() {
    let las = read_with(
        "sample_str_in_data.las",
        &ReadOptions::new()
            .read_policy(Policy::none())
            .dtypes(DTypes::NoConversion),
    );
    for i in 0..4 {
        assert!(
            matches!(las.curves[i].data.get(0), Some(DataValue::Str(_))),
            "curve {i}"
        );
    }
}

#[test]
fn test_index_null_issue227() {
    let las = read("index_null.las");
    assert_eq!(las["DEPT"].get(1).unwrap(), 999.25);
    assert!(las["DT"].get(0).unwrap().is_nan());
}

#[test]
fn test_excess_curves() {
    let las = read("excess_curves.las");
    let expected = ["DEPTH", "TVD", "VS", "GAMMA", "ROP", "TEMP"];
    assert_eq!(las.curves.keys(), expected);
    assert_eq!(las.keys(), expected);
    assert_eq!(las["ROP"].len(), 2);
    assert!(las["ROP"].values().iter().all(|v| v.is_nan()));
    assert_eq!(
        las.df(false).unwrap().columns,
        ["TVD", "VS", "GAMMA", "ROP", "TEMP"]
    );
}

#[test]
fn test_tab_dlm_normal_engine() {
    let las = LasFile::read_with(
        stegfn("2.0", "sample_2.0_tab_dlm.las"),
        &ReadOptions::new().engine(Engine::Normal),
    )
    .unwrap();
    assert_eq!(las["DEPT"].get(1).unwrap(), 1669.875);
}

#[test]
fn test_tab_dlm_numpy_engine() {
    let las = LasFile::read_with(
        stegfn("2.0", "sample_2.0_tab_dlm.las"),
        &ReadOptions::new().engine(Engine::Numpy),
    )
    .unwrap();
    assert_eq!(las["DEPT"].get(1).unwrap(), 1669.875);
}

#[test]
fn test_df_include_units() {
    let las = read("sample_curve_units.las");
    let df = las.df(false).unwrap();
    let dfu = las.df(true).unwrap();
    // #434
    assert_eq!(df.columns[0], "DT");
    assert_eq!(dfu.columns[0], "DT (US/M)");
    assert_eq!(df.columns[3], "NO_UNIT");
    assert_eq!(dfu.columns[3], "NO_UNIT");
    // #582
    assert_eq!(df.columns[5], "ILM:1");
    assert_eq!(df.columns[6], "ILM:2");
    assert_eq!(dfu.columns[5], "ILM (OHMM1)");
    assert_eq!(dfu.columns[6], "ILM (OHMM2)");
}
