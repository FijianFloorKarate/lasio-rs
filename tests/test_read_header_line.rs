//! Port of lasio's `tests/test_read_header_line.py`.

mod common;
#[allow(unused_imports)]
use common::*;

use lasio_rs::reader::{read_header_line, HeaderLine};

fn rhl(line: &str, section_name: Option<&str>) -> HeaderLine {
    read_header_line(line, None, section_name).unwrap()
}

#[test]
fn test_time_str_and_colon_in_desc() {
    let line = "TIML.hh:mm 23:15 23-JAN-2001:   Time Logger: At Bottom";
    let result = rhl(line, Some("Parameter"));
    assert_eq!(result.value, "23:15 23-JAN-2001");
    assert_eq!(result.descr, "Time Logger: At Bottom");
}

#[test]
fn test_time_str_and_colon_in_desc_2() {
    // https://github.com/kinverarity1/lasio/issues/419
    let line = "STRT.DateTime 2012-09-16T07:44:12-05:00 : START DEPTH";
    let result = rhl(line, Some("Well"));
    assert_eq!(result.value, "2012-09-16T07:44:12-05:00");
    assert_eq!(result.descr, "START DEPTH");
    assert_eq!(result.unit, "DateTime");
}

#[test]
fn test_cyrillic_depth_unit() {
    let line = " DEPT.метер                      :  1  DEPTH";
    let result = rhl(line, Some("Curves"));
    assert_eq!(result.unit, "метер");
}

#[test]
fn test_unit_stat_with_dot() {
    let line = " TDEP  ..1IN                      :  0.1-in";
    let result = rhl(line, Some("Curves"));
    assert_eq!(result.unit, ".1IN");
}

#[test]
fn test_value_field_with_num_colon() {
    let line = "RUN . 01: RUN NUMBER";
    let result = rhl(line, Some("Parameter"));
    assert_eq!(result.value, "01");
    assert_eq!(result.descr, "RUN NUMBER");
}

#[test]
fn test_non_delimiter_colon_in_desc() {
    let line = "QI     .      :         Survey quality: GOOD or BAD versus criteria";
    let result = rhl(line, Some("Parameter"));
    assert_eq!(result.value, "");
    assert_eq!(result.descr, "Survey quality: GOOD or BAD versus criteria");
}

#[test]
fn test_dot_in_name() {
    // issue_264
    let line = "I. Res..OHM-M                  ";
    let result = rhl(line, Some("Curves"));
    assert_eq!(result.name, "I. Res.");
}

#[test]
fn test_pattern_arg() {
    let line = "DEPT.M                      :  1  DEPTH";

    let name_re = "\\.?(?P<name>[^.]*)";
    let unit_re = "\\.(?P<unit>[^\\s]*)";
    let value_re = "(?P<value>.*)";
    let colon_delim = ":";
    let descr_re = "(?P<descr>.*)";

    let pattern_re = [name_re, unit_re, value_re, colon_delim, descr_re].concat();

    let result = read_header_line(line, Some(&pattern_re), Some("Curves")).unwrap();

    assert_eq!(result.name, "DEPT");
    assert_eq!(result.unit, "M");
    assert_eq!(result.value, "");
}

#[test]
fn test_unit_with_space() {
    let line = "HKLA            .1000 lbf                                  :(RT)";
    let result = rhl(line, Some("Parameter"));
    assert_eq!(result.name, "HKLA");
    assert_eq!(result.unit, "1000 lbf");
    assert_eq!(result.value, "");
    assert_eq!(result.descr, "(RT)");
}

#[test]
fn test_line_without_period() {
    let line = "              DRILLED  :12/11/2010";
    let result = rhl(line, None);
    assert_eq!(result.name, "DRILLED");
    assert_eq!(result.value, "12/11/2010");
}

#[test]
fn test_line_without_period_with_space() {
    let line = "              PERM DAT :1";
    let result = rhl(line, None);
    assert_eq!(result.name, "PERM DAT");
    assert_eq!(result.value, "1");
}

#[test]
fn test_line_without_period_with_colon() {
    let line = "\t\t\t  TIME     :14:00:32";
    let result = rhl(line, None);
    assert_eq!(result.name, "TIME");
    assert_eq!(result.value, "14:00:32");
}

#[test]
fn test_line_without_period_with_decimal_value() {
    let line = "              HOLE DIA :85.7";
    let result = rhl(line, None);
    assert_eq!(result.name, "HOLE DIA");
    assert_eq!(result.value, "85.7");
}
