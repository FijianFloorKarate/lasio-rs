//! `lasio-rs` command-line tool.
//!
//! ```text
//! lasio-rs info FILE                      summary of headers and curves
//! lasio-rs convert IN OUT [--version 1.2|2.0] [--wrap yes|no] [--overwrite]
//!                         [--ignore-header-errors] [--fmt %.5f]
//! lasio-rs json FILE                      lasio-style JSON on stdout
//! lasio-rs csv FILE [--units line|brackets|parentheses|none]
//! lasio-rs header FILE [SECTION]          print header section tables
//! ```

use std::process::ExitCode;

use lasio_rs::{CsvOptions, LasFile, ReadOptions, UnitsLoc, WriteOptions};

const USAGE: &str = "usage:
  lasio-rs info FILE
  lasio-rs convert IN OUT [--version 1.2|2.0] [--wrap yes|no] [--overwrite] [--ignore-header-errors] [--fmt FMT]
  lasio-rs json FILE
  lasio-rs csv FILE [--units line|brackets|parentheses|none]
  lasio-rs header FILE [SECTION]
  lasio-rs --version";

fn take_opt(args: &mut Vec<String>, name: &str) -> Option<String> {
    let pos = args.iter().position(|a| a == name)?;
    if pos + 1 < args.len() {
        let v = args.remove(pos + 1);
        args.remove(pos);
        Some(v)
    } else {
        args.remove(pos);
        None
    }
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    match args.iter().position(|a| a == name) {
        Some(p) => {
            args.remove(p);
            true
        }
        None => false,
    }
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    if args.is_empty() {
        return Err(USAGE.into());
    }
    let cmd = args.remove(0);
    let ignore_header_errors = take_flag(&mut args, "--ignore-header-errors");
    let opts = ReadOptions::default().ignore_header_errors(ignore_header_errors);
    let read = |p: &str| LasFile::read_with(p, &opts).map_err(|e| format!("{p}: {e}"));
    match cmd.as_str() {
        "--version" | "-V" => {
            println!(
                "lasio-rs {} (port of lasio {})",
                lasio_rs::VERSION,
                lasio_rs::LASIO_VERSION
            );
            Ok(())
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        "info" => {
            let path = args.first().ok_or(USAGE)?;
            let las = read(path)?;
            print!("{}", las.summary());
            Ok(())
        }
        "header" => {
            let path = args.first().ok_or(USAGE)?;
            let las = read(path)?;
            let wanted = args.get(1);
            for (name, section) in las.sections() {
                if wanted.map(|w| w != &name).unwrap_or(false) {
                    continue;
                }
                println!("~{name}");
                match section {
                    lasio_rs::SectionRef::Header(s) => println!("{s}"),
                    lasio_rs::SectionRef::Curves(s) => println!("{s}"),
                    lasio_rs::SectionRef::Text(t) => println!("{t}"),
                }
                println!();
            }
            Ok(())
        }
        "json" => {
            let path = args.first().ok_or(USAGE)?;
            let las = read(path)?;
            println!("{}", las.to_json());
            Ok(())
        }
        "csv" => {
            let units = take_opt(&mut args, "--units");
            let path = args.first().ok_or(USAGE)?;
            let las = read(path)?;
            let units_loc = match units.as_deref() {
                None | Some("line") => UnitsLoc::Line,
                Some("brackets") => UnitsLoc::Brackets,
                Some("parentheses") => UnitsLoc::Parentheses,
                Some("none") => UnitsLoc::None,
                Some(other) => return Err(format!("unknown --units value {other}")),
            };
            let copts = CsvOptions {
                units_loc,
                ..Default::default()
            };
            let stdout = std::io::stdout();
            let mut lock = stdout.lock();
            las.to_csv(&mut lock, &copts).map_err(|e| e.to_string())
        }
        "convert" => {
            let version = take_opt(&mut args, "--version");
            let wrap = take_opt(&mut args, "--wrap");
            let fmt = take_opt(&mut args, "--fmt");
            let overwrite = take_flag(&mut args, "--overwrite");
            if args.len() != 2 {
                return Err(USAGE.into());
            }
            let (input, output) = (&args[0], &args[1]);
            if std::path::Path::new(output).exists() && !overwrite {
                return Err(format!(
                    "{output}: output file already exists (use --overwrite)"
                ));
            }
            let mut las = read(input)?;
            let version = Some(match version.as_deref() {
                None => 2.0,
                Some(v) => v
                    .parse::<f64>()
                    .map_err(|_| format!("invalid --version {v}"))?,
            });
            let wrap = match wrap.as_deref() {
                None => Some(false),
                Some("yes") | Some("YES") | Some("true") => Some(true),
                Some("no") | Some("NO") | Some("false") => Some(false),
                Some(other) => return Err(format!("invalid --wrap {other}")),
            };
            let mut wopts = WriteOptions {
                version,
                wrap,
                ..Default::default()
            };
            if let Some(f) = fmt {
                wopts.fmt = f;
            }
            las.write_to_path(output, &wopts)
                .map_err(|e| format!("{output}: {e}"))
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
