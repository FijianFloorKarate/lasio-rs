//! Tests for chardetng-based encoding detection, using small synthetic
//! fixtures built from lasio's public `sample.las` header (see
//! tests/fixtures; regenerate with scratch/gm72_make_fixtures.py).

use std::path::PathBuf;

use lasio_rs::encoding::{detect_encoding, EncodingErrors};
use lasio_rs::{LasFile, ReadOptions};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn read(name: &str) -> LasFile {
    LasFile::read_with(fixture(name), &ReadOptions::new().autodetect_encoding(true))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn cp1252_smart_quotes_and_euro() {
    let las = read("enc_cp1252_smart.las");
    assert_eq!(las.encoding.as_deref(), Some("Windows-1252"));
    assert_eq!(
        las.well["COMP"].value.to_string(),
        "Operator\u{2019}s \u{201c}Smart\u{201d} Oil \u{2013} Edam Ltd. \u{20ac}50 \u{2122}"
    );
    assert_eq!(
        las.well["SRVC"].value.to_string(),
        "Logging \u{2026} \u{2022} Services"
    );
    assert_eq!(las.curves.len(), 8);
}

#[test]
fn latin1_accented_letters() {
    let las = read("enc_latin1_accents.las");
    assert_eq!(las.encoding.as_deref(), Some("ISO-8859-1"));
    assert_eq!(
        las.well["COMP"].value.to_string(),
        "Soci\u{e9}t\u{e9} G\u{e9}n\u{e9}rale du P\u{e9}trole"
    );
    assert_eq!(
        las.well["PROV"].value.to_string(),
        "Qu\u{e9}bec - For\u{ea}t \u{d1}and\u{fa}"
    );
    assert_eq!(
        las.well["SRVC"].value.to_string(),
        "\u{c0} la carte \u{e7}a va na\u{ef}ve"
    );
}

#[test]
fn odd_header_bytes_prefer_western_codec() {
    // A handful of high bytes: chardetng alone says windows-1250 (which would
    // turn ½ into ˝ and ø into ř); the tie-break keeps the Western codec.
    let las = read("enc_odd_header.las");
    assert_eq!(las.encoding.as_deref(), Some("Windows-1252"));
    assert_eq!(
        las.well["COMP"].value.to_string(),
        "Temp 25\u{b0}C \u{b1}2 \u{b5}m \u{bd} \u{d7} \u{f8} \u{a0}end"
    );
    assert_eq!(
        las.well["WELL"].value.to_string(),
        "W\u{e4}ll \u{2018}A\u{2019} \u{161}\u{17e}"
    );
}

#[test]
fn cyrillic_is_trusted_to_chardetng() {
    let las = read("enc_cp1251_cyrillic.las");
    assert_eq!(las.encoding.as_deref(), Some("Windows-1251"));
    assert_eq!(
        las.well["COMP"].value.to_string(),
        "\u{41d}\u{435}\u{444}\u{442}\u{44c} \u{438} \u{413}\u{430}\u{437} \u{41b}\u{442}\u{434}"
    );
}

#[test]
fn lasio_cp1252_and_latin1_examples_still_decode_ordinal_indicator() {
    for name in ["encodings_cp1252.las", "encodings_iso88591.las"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("examples")
            .join(name);
        let raw = std::fs::read(&path).unwrap();
        assert_eq!(
            detect_encoding(&raw).as_deref(),
            Some("ISO-8859-1"),
            "{name}"
        );
        let las = LasFile::read_with(&path, &ReadOptions::new().autodetect_encoding(true)).unwrap();
        let text = lasio_rs::encoding::decode(&raw, "ISO-8859-1", EncodingErrors::Strict).unwrap();
        assert!(text.contains('\u{ba}'), "{name} should contain º");
        assert_eq!(las.encoding.as_deref(), Some("ISO-8859-1"));
    }
}

#[test]
fn heavy_central_european_text_is_not_forced_to_western() {
    // ~40% high bytes of Polish text in windows-1250: no tie-break.
    let polish = "Zażółć gęślą jaźń. Zażółć gęślą jaźń. Zażółć gęślą jaźń.\n";
    let repeated = polish.repeat(10);
    let (bytes, _, _) = encoding_rs::WINDOWS_1250.encode(&repeated);
    let name = detect_encoding(&bytes).unwrap();
    assert_ne!(name, "ISO-8859-1");
    assert_ne!(name, "Windows-1252");
    let text = lasio_rs::encoding::decode(&bytes, &name, EncodingErrors::Strict).unwrap();
    assert!(text.starts_with("Zażółć gęślą"), "{name}: {}", &text[..40]);
}

#[test]
fn bom_utf8_and_utf16_still_come_first() {
    assert_eq!(
        detect_encoding(b"\xEF\xBB\xBFabc").as_deref(),
        Some("UTF-8-SIG")
    );
    assert_eq!(detect_encoding(b"\xFF\xFEa\0").as_deref(), Some("UTF-16"));
    assert_eq!(detect_encoding("é€".as_bytes()).as_deref(), Some("utf-8"));
    assert_eq!(
        detect_encoding(b"a\0b\0c\0d\0").as_deref(),
        Some("UTF-16LE")
    );
}
