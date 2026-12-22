//! The README quick-start example (kept here so it is compiled by `cargo test`).
//! Writes `out.las` and `out.csv` into the current directory when run.

use lasio_rs::{LasFile, MnemonicCase, Policy, ReadOptions, WriteOptions};

fn main() -> lasio_rs::Result<()> {
    // lasio.read("sample.las")
    let mut las = LasFile::read("tests/examples/sample.las")?;

    // Header sections are SectionItems: access by mnemonic or position.
    println!("well name: {}", las.well["WELL"].value);
    println!("null value: {}", las.well["NULL"].value);
    for item in las.params.iter() {
        println!(
            "{:<6} {:<6} {:<12} {}",
            item.mnemonic(),
            item.unit,
            item.value,
            item.descr
        );
    }

    // Curves carry their data.
    for curve in las.curves.iter() {
        println!(
            "{} [{}] {} samples",
            curve.mnemonic(),
            curve.unit,
            curve.data.len()
        );
    }
    let dt = las.curve_data("DT")?; // las["DT"]
    let depth_m = las.depth_m()?; // las.depth_m
    println!("{:?} {:?}", dt.get(0), depth_m.first());

    // Reading options mirror lasio's keyword arguments.
    let opts = ReadOptions::new()
        .mnemonic_case(MnemonicCase::Preserve)
        .null_policy(Policy::named("aggressive"))
        .ignore_header_errors(true);
    let _las2 = LasFile::read_with("tests/examples/sample.las", &opts)?;

    // Add / update / delete curves.
    let rhob = las.curve_data("RHOB")?.as_f64_slice().unwrap_or(&[]);
    let rhob_x2: Vec<f64> = rhob.iter().map(|v| v * 2.0).collect();
    las.append_curve("RHOB_X2", rhob_x2, "g/cm3", "doubled density", "");
    las.delete_curve(Some("NPHI"), None)?;

    // Write LAS 2.0 (or 1.2), optionally wrapped.
    let text = las.write_string(&WriteOptions::new().version(2.0))?;
    las.write_to_path("out.las", &WriteOptions::new().version(1.2).wrap(true))?;

    // DataFrame-like view, CSV and JSON.
    let df = las.df(false)?;
    println!("{} rows, columns {:?}", df.len(), df.columns);
    las.to_csv_path("out.csv", &Default::default())?;
    let json = las.to_json();
    println!("{} bytes of LAS, {} bytes of JSON", text.len(), json.len());
    Ok(())
}
