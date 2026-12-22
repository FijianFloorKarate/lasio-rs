//! Convert a LAS file to .xlsx (needs `--features excel`):
//! `cargo run --features excel --example las2xlsx -- in.las out.xlsx`
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: las2xlsx IN.las OUT.xlsx");
        std::process::exit(2);
    }
    let las = lasio_rs::LasFile::read(&args[0])?;
    las.to_excel(&args[1])?;
    Ok(())
}
