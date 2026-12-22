//! Tests for the parity-gap work: CRLF output, unknown policy keys and
//! hyphen wrapping of written data.

mod common;
use common::*;

use lasio_rs::{LasFile, Policy, PolicyItem, ReadOptions, WriteOptions};

#[test]
fn newline_default_is_lf_and_unchanged() {
    let mut las = read("sample.las");
    let a = las.write_string(&WriteOptions::new()).unwrap();
    let b = las
        .write_string(&WriteOptions::new().newline("\n"))
        .unwrap();
    assert_eq!(a, b);
    assert!(!a.contains('\r'));
    assert_eq!(WriteOptions::new().newline, "\n");
}

#[test]
fn newline_crlf_translates_every_line_ending() {
    for wrap in [false, true] {
        let mut las = read("sample.las");
        let lf = las.write_string(&WriteOptions::new().wrap(wrap)).unwrap();
        let crlf = las
            .write_string(&WriteOptions::new().wrap(wrap).newline("\r\n"))
            .unwrap();
        assert_eq!(crlf, lf.replace('\n', "\r\n"));
        // no bare LF
        assert_eq!(crlf.matches('\n').count(), crlf.matches("\r\n").count());
        assert_eq!(WriteOptions::new().crlf().newline, "\r\n");
    }
}

#[test]
fn newline_crlf_to_path_and_roundtrip() {
    let mut las = read("sample.las");
    let path = std::env::temp_dir().join(format!("lasio_rs_crlf_{}.las", std::process::id()));
    las.write_to_path(&path, &WriteOptions::new().newline("\r\n"))
        .unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.windows(2).any(|w| w == b"\r\n"));
    assert!(!bytes
        .iter()
        .enumerate()
        .any(|(i, b)| *b == b'\n' && (i == 0 || bytes[i - 1] != b'\r')));
    let back = LasFile::read(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(back.curves.len(), las.curves.len());
    assert_eq!(back["DT"].len(), las["DT"].len());
    assert_eq!(back.well["WELL"].value, las.well["WELL"].value);
}

#[test]
fn unknown_policy_keys_are_ignored() {
    let base = read("sample.las");
    for typ in ["null", "read"] {
        let items = Policy::Items(vec![
            PolicyItem::Key("no-such-key".into()),
            PolicyItem::Key("NULL".into()),
        ]);
        let opts = if typ == "null" {
            ReadOptions::new().null_policy(items)
        } else {
            ReadOptions::new().read_policy(items)
        };
        let las = LasFile::read_with(egfn("sample.las"), &opts)
            .unwrap_or_else(|e| panic!("{typ} policy with unknown key must not fail: {e}"));
        assert_eq!(las.curves.len(), base.curves.len());
    }
    // Only unknown keys == an empty policy for null handling.
    let only_unknown =
        ReadOptions::new().null_policy(Policy::Items(vec![PolicyItem::Key("bogus".into())]));
    let a = LasFile::read_with(egfn("sample.las"), &only_unknown).unwrap();
    let b = LasFile::read_with(
        egfn("sample.las"),
        &ReadOptions::new().null_policy(Policy::none()),
    )
    .unwrap();
    assert_eq!(a["DT"].get(0), b["DT"].get(0));
}

#[test]
fn unknown_named_policy_still_errors() {
    let r = LasFile::read_with(
        egfn("sample.las"),
        &ReadOptions::new().null_policy("no-such-policy"),
    );
    assert!(r.is_err());
}

#[test]
fn wrapped_output_breaks_string_data_at_hyphens() {
    let text = "~V\n VERS. 2.0 : v\n WRAP. NO : w\n~W\n STRT.M 1.0 : s\n STOP.M 1.0 : e\n STEP.M 0.0 : st\n NULL. -999.25 : n\n~C\n DEPT.M : d\n MINERAL. : m\n~A\n 1.0 sandstone-shale-limestone-dolomite\n";
    let mut las = lasio_rs::read_str(text).unwrap();
    let out = las
        .write_string(&WriteOptions {
            data_width: 20,
            ..WriteOptions::new().wrap(true)
        })
        .unwrap();
    let data: Vec<&str> = out
        .lines()
        .skip_while(|l| !l.starts_with("~ASCII"))
        .skip(1)
        .collect();
    assert!(data.iter().all(|l| l.chars().count() <= 20), "{data:?}");
    assert_eq!(
        data.concat().replace(' ', ""),
        "1.0sandstone-shale-limestone-dolomite"
    );
    // python: textwrap.wrap("        1.0 sandstone-shale-limestone-dolomite", 20)
    assert_eq!(
        data,
        vec!["        1.0", "sandstone-shale-", "limestone-dolomite"]
    );
}
