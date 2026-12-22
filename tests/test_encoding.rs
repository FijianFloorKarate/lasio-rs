//! Port of lasio/tests/test_encoding.py
//!
//! lasio's `autodetect_encoding="chardet"` maps to `autodetect_encoding(true)`
//! (the port's chardet-5.1-compatible heuristic). The non-pathlib variants pass
//! the path as a `String`, the pathlib variants as a `PathBuf`.
mod common;
use common::*;

use lasio_rs::encoding::{adhoc_test_encoding, decode_file_bytes, DecodeOptions};
use lasio_rs::{LasFile, ReadOptions};

fn s(name: &str) -> String {
    egfn(name).to_str().unwrap().to_string()
}

fn chardet() -> ReadOptions {
    ReadOptions::new().autodetect_encoding(true)
}

fn enc_upper(las: &LasFile) -> String {
    las.encoding.clone().unwrap().to_uppercase()
}

#[test]
fn test_encoding_attr() {
    let las = LasFile::read_with(s("encodings_utf8.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-8");
}

#[test]
fn test_utf8_chardet() {
    let las = LasFile::read_with(s("encodings_utf8.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-8");
}

#[test]
fn test_utf8wbom_chardet() {
    let las = LasFile::read_with(s("encodings_utf8wbom.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-8-SIG");
}

#[test]
fn test_utf16lebom_chardet() {
    let las = LasFile::read_with(s("encodings_utf16lebom.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-16");
}

#[test]
fn test_utf16le_specified_ok() {
    let las = LasFile::read_with(
        s("encodings_utf16le.las"),
        &ReadOptions::new().encoding("UTF-16-LE"),
    )
    .unwrap();
    assert_eq!(enc_upper(&las), "UTF-16-LE");
}

#[test]
fn test_utf16le_chardet() {
    let las = LasFile::read_with(s("encodings_utf16le.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-16LE");
}

#[test]
fn test_utf16bebom_chardet() {
    let las = LasFile::read_with(s("encodings_utf16bebom.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-16");
}

#[test]
fn test_iso88591_chardet() {
    let las = LasFile::read_with(s("encodings_iso88591.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "ISO-8859-1");
}

#[test]
fn test_cp1252_chardet() {
    let las = LasFile::read_with(s("encodings_cp1252.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "ISO-8859-1");
}

// Verify encodings for pathlib.Path objects

#[test]
fn test_pathlib_utf8_chardet() {
    let las = LasFile::read_with(egfn("encodings_utf8.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-8");
}

#[test]
fn test_pathlib_utf8wbom_chardet() {
    let las = LasFile::read_with(egfn("encodings_utf8wbom.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-8-SIG");
}

#[test]
fn test_pathlib_utf16lebom_chardet() {
    let las = LasFile::read_with(egfn("encodings_utf16lebom.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-16");
}

#[test]
fn test_pathlib_utf16le_specified_ok() {
    let las = LasFile::read_with(
        egfn("encodings_utf16le.las"),
        &ReadOptions::new().encoding("UTF-16-LE"),
    )
    .unwrap();
    assert_eq!(enc_upper(&las), "UTF-16-LE");
}

#[test]
fn test_pathlib_utf16le_chardet() {
    let las = LasFile::read_with(egfn("encodings_utf16le.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-16LE");
}

#[test]
fn test_pathlib_utf16bebom_chardet() {
    let las = LasFile::read_with(egfn("encodings_utf16bebom.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "UTF-16");
}

#[test]
fn test_pathlib_iso88591_chardet() {
    let las = LasFile::read_with(egfn("encodings_iso88591.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "ISO-8859-1");
}

#[test]
fn test_pathlib_cp1252_chardet() {
    let las = LasFile::read_with(egfn("encodings_cp1252.las"), &chardet()).unwrap();
    assert_eq!(enc_upper(&las), "ISO-8859-1");
}

#[test]
fn test_adhoc_test_encoding() {
    let raw = std::fs::read(stegfn("1.2", "sample.las")).unwrap();
    let encoding = adhoc_test_encoding(&raw).unwrap();
    assert_eq!(encoding.to_uppercase(), "ASCII");
}

#[test]
fn test_open_with_codecs_no_autodetect() {
    let raw = std::fs::read(stegfn("1.2", "sample.las")).unwrap();
    let opts = DecodeOptions {
        autodetect_encoding: false,
        ..DecodeOptions::default()
    };
    let (_text, encoding) = decode_file_bytes(&raw, &opts).unwrap();
    assert_eq!(encoding.unwrap().to_uppercase(), "ASCII");
}

#[test]
fn test_open_with_codecs_no_autodetect_chars() {
    let raw = std::fs::read(stegfn("1.2", "sample.las")).unwrap();
    let opts = DecodeOptions {
        autodetect_encoding_chars: Some(0),
        ..DecodeOptions::default()
    };
    let (_text, encoding) = decode_file_bytes(&raw, &opts).unwrap();
    assert_eq!(encoding.unwrap().to_uppercase(), "ASCII");
}
