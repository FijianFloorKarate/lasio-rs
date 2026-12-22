//! Dump a canonical JSON description of how lasio-rs reads (and re-writes) a
//! LAS file. Used together with `tools/differential/compare.py`, which
//! produces the same structure with the Python lasio package, to compare the
//! two implementations file by file.
//!
//! ```text
//! cargo run --example lasdump -- VARIANT FILE...
//! ```
//! VARIANT is one of: default, normal, aggressive, preserve, ignore_errors.

use lasio_rs::json::Json;
use lasio_rs::{
    CurveData, Engine, LasError, LasFile, MnemonicCase, Policy, ReadOptions, SectionRef, Value,
    WriteOptions,
};

fn err_class(e: &LasError) -> &'static str {
    match e {
        LasError::Io(_) => "OSError",
        LasError::Header(_) => "LASHeaderError",
        LasError::Data(_) => "LASDataError",
        LasError::UnknownUnit(_) => "LASUnknownUnitError",
        LasError::Key(_) => "KeyError",
        LasError::Value(_) => "ValueError",
        LasError::Type(_) => "TypeError",
        LasError::Index(_) => "IndexError",
        LasError::Encoding(_) => "UnicodeError",
        LasError::NotLas(_) => "OSError",
    }
}

fn value_json(v: &Value) -> Json {
    match v {
        Value::None => Json::Array(vec![Json::Str("none".into())]),
        Value::Int(i) => Json::Array(vec![Json::Str("int".into()), Json::Str(i.to_string())]),
        Value::Float(_) => Json::Array(vec![Json::Str("float".into()), Json::Str(v.to_string())]),
        Value::Str(s) => Json::Array(vec![Json::Str("str".into()), Json::Str(s.clone())]),
    }
}

fn data_json(d: &CurveData) -> Json {
    let (kind, vals) = match d {
        CurveData::Float(_) => ("float", d.to_string_vec()),
        CurveData::Int(_) => ("int", d.to_string_vec()),
        CurveData::Str(_) => ("str", d.to_string_vec()),
    };
    Json::Array(vec![
        Json::Str(kind.into()),
        Json::Array(vals.into_iter().map(Json::Str).collect()),
    ])
}

fn item_json(m: &str, o: &str, u: &str, v: &Value, d: &str) -> Json {
    Json::Array(vec![
        Json::Str(m.into()),
        Json::Str(o.into()),
        Json::Str(u.into()),
        value_json(v),
        Json::Str(d.into()),
    ])
}

fn dump(las: &LasFile) -> Json {
    let mut sections = Vec::new();
    for (name, s) in las.sections() {
        let body = match s {
            SectionRef::Text(t) => Json::Str(t.to_string()),
            SectionRef::Header(h) => Json::Array(
                h.iter()
                    .map(|i| {
                        item_json(
                            i.mnemonic(),
                            i.original_mnemonic(),
                            &i.unit,
                            &i.value,
                            &i.descr,
                        )
                    })
                    .collect(),
            ),
            SectionRef::Curves(c) => Json::Array(
                c.iter()
                    .map(|i| {
                        item_json(
                            i.mnemonic(),
                            i.original_mnemonic(),
                            &i.unit,
                            &i.value,
                            &i.descr,
                        )
                    })
                    .collect(),
            ),
        };
        sections.push(Json::Array(vec![Json::Str(name), body]));
    }
    let data = Json::Array(
        las.curves
            .iter()
            .map(|c| Json::Array(vec![Json::Str(c.mnemonic().into()), data_json(&c.data)]))
            .collect(),
    );
    let mut write = Vec::new();
    for (key, version) in [("v2", 2.0), ("v12", 1.2)] {
        let mut copy = las.clone();
        let res = copy.write_string(&WriteOptions::new().version(version));
        let j = match res {
            Ok(s) => Json::Str(s),
            Err(e) => Json::Str(format!("ERROR {}", err_class(&e))),
        };
        write.push((key.to_string(), j));
    }
    {
        let mut copy = las.clone();
        let j = match copy.write_string(&WriteOptions::new().version(2.0).wrap(true)) {
            Ok(s) => Json::Str(s),
            Err(e) => Json::Str(format!("ERROR {}", err_class(&e))),
        };
        write.push(("v2wrap".into(), j));
        let mut copy = las.clone();
        let j = match copy.write_string(
            &WriteOptions::new()
                .version(2.0)
                .mnemonics_header(true)
                .fmt("%.3f")
                .column_fmt(0, "%.2f"),
        ) {
            Ok(s) => Json::Str(s),
            Err(e) => Json::Str(format!("ERROR {}", err_class(&e))),
        };
        write.push(("v2mnem".into(), j));
    }
    let mut csv = Vec::new();
    let csv = match las.to_csv(&mut csv, &lasio_rs::CsvOptions::default()) {
        Ok(()) => Json::Str(String::from_utf8(csv).expect("utf8")),
        Err(e) => Json::Str(format!("ERROR {}", err_class(&e))),
    };
    write.push(("csv".into(), csv));
    write.push(("json".into(), Json::Str(las.to_json())));
    Json::Object(vec![
        ("error".into(), Json::Null),
        ("sections".into(), Json::Array(sections)),
        ("data".into(), data),
        (
            "index_unit".into(),
            las.index_unit.clone().map(Json::Str).unwrap_or(Json::Null),
        ),
        ("write".into(), Json::Object(write)),
    ])
}

fn main() {
    let mut args = std::env::args().skip(1);
    let variant = args.next().expect("variant");
    let opts = match variant.as_str() {
        "default" => ReadOptions::default(),
        "normal" => ReadOptions::default().engine(Engine::Normal),
        "aggressive" => ReadOptions::default().null_policy(Policy::named("aggressive")),
        "preserve" => ReadOptions::default().mnemonic_case(MnemonicCase::Preserve),
        "ignore_errors" => ReadOptions::default().ignore_header_errors(true),
        other => panic!("unknown variant {other}"),
    };
    let mut results = Vec::new();
    for path in args {
        let j = match LasFile::read_with(&path, &opts) {
            Ok(las) => dump(&las),
            Err(e) => Json::Object(vec![("error".into(), Json::Str(err_class(&e).into()))]),
        };
        results.push((path, j));
    }
    println!("{}", Json::Object(results).dumps(false));
}
