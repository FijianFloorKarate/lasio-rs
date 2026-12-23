//! lasio-rs side of the benchmark (mirror of benchmarks/bench_python.py).
//!
//! Run from the repository root (paths are repo-relative):
//!   lasio_bench examples [--list FILE] [--repeats N] [--warmup N]
//!   lasio_bench read  FILE        [--repeats N] [--warmup N]
//!   lasio_bench write FILE OUT    [--repeats N] [--warmup N]
//!   lasio_bench writemany LIST OUTDIR [--repeats N] [--warmup N]
//!       reads every file in LIST once (untimed, parsed objects kept in memory), then times
//!       writing all of them to OUTDIR/<index>.las (one output per input, default options).
//!
//! `--list` / LIST entries may be repo-relative (resolved against the working directory = repo
//! root) or ABSOLUTE; they are used as given and reported as given ('/' separators).
//!
//! Timing uses std::time::Instant inside the process; prints one JSON object.
//! Only default ReadOptions / WriteOptions are used (see `write_opts` for the
//! single, documented line-ending adjustment).

use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

use lasio_rs::{LasFile, ReadOptions, WriteOptions};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p
            .extension()
            .map(|x| x.to_string_lossy().eq_ignore_ascii_case("las"))
            .unwrap_or(false)
        {
            out.push(p);
        }
    }
}

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// One path per line; relative entries stay relative (cwd = repo root), absolute are used as-is.
fn read_list(l: &str) -> Vec<PathBuf> {
    fs::read_to_string(l)
        .expect("read list file")
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Touch every curve so the parsed data is demonstrably materialised.
fn touch(las: &LasFile) -> usize {
    let mut n = 0usize;
    for c in las.curves.iter() {
        n = n.wrapping_add(c.data.len());
    }
    black_box(n)
}

/// Default WriteOptions.  Python's `las.write(path)` opens the file in text
/// mode, which on Windows turns "\n" into "\r\n"; to produce the same bytes
/// (and do the same amount of I/O) we use "\r\n" on Windows only.
fn write_opts() -> WriteOptions {
    let mut o = WriteOptions::default();
    if cfg!(windows) {
        o.newline = "\r\n".to_string();
    }
    o
}

fn take(args: &mut Vec<String>, name: &str, default: usize) -> usize {
    if let Some(i) = args.iter().position(|a| a == name) {
        let v = args
            .get(i + 1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(default);
        args.drain(i..(i + 2).min(args.len()));
        v
    } else {
        default
    }
}

fn take_str(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    let v = args.get(i + 1).cloned();
    args.drain(i..(i + 2).min(args.len()));
    v
}

fn jnum(v: f64) -> String {
    if v.is_finite() {
        format!("{v:?}")
    } else {
        "null".to_string()
    }
}

/// `dump FILE... [--write-dir DIR]`: parsed-data summary used only by
/// check_equal.py (never timed).  Per file: rows, curve mnemonics, per-curve
/// count/NaN-count/sum/abs-sum, first/middle/last row values; optionally the
/// file is also written (default WriteOptions) to DIR/<index>.las.
fn dump(files: &[String], write_dir: Option<String>) {
    let mut entries = Vec::new();
    for (idx, f) in files.iter().enumerate() {
        let body = match LasFile::read(f) {
            Err(e) => format!("{{\"error\":{}}}", jstr(&e.to_string())),
            Ok(mut las) => {
                let ncur = las.curves.len();
                let rows = las.curves.at(0isize).map(|c| c.data.len()).unwrap_or(0);
                let mut mn = Vec::new();
                let mut stats = Vec::new();
                let mut cols: Vec<Option<Vec<f64>>> = Vec::new();
                for c in las.curves.iter() {
                    mn.push(jstr(c.mnemonic()));
                    let col: Option<Vec<f64>> = match &c.data {
                        lasio_rs::CurveData::Float(v) => Some(v.clone()),
                        lasio_rs::CurveData::Int(v) => Some(v.iter().map(|x| *x as f64).collect()),
                        lasio_rs::CurveData::Str(_) => None,
                    };
                    match &col {
                        Some(v) => {
                            let (mut n, mut nan, mut s, mut a) = (0usize, 0usize, 0f64, 0f64);
                            for x in v {
                                if x.is_nan() {
                                    nan += 1;
                                } else {
                                    n += 1;
                                    s += x;
                                    a += x.abs();
                                }
                            }
                            stats.push(format!(
                                "{{\"len\":{},\"n\":{n},\"nan\":{nan},\"sum\":{},\"abs\":{},\"kind\":\"num\"}}",
                                v.len(),
                                jnum(s),
                                jnum(a)
                            ));
                        }
                        None => {
                            stats.push(format!("{{\"len\":{},\"kind\":\"str\"}}", c.data.len()))
                        }
                    }
                    cols.push(col);
                }
                let sample = |r: usize| -> String {
                    let vals: Vec<String> = cols
                        .iter()
                        .map(|c| match c {
                            Some(v) if r < v.len() => jnum(v[r]),
                            _ => "null".to_string(),
                        })
                        .collect();
                    format!("[{}]", vals.join(","))
                };
                let samples = if rows > 0 {
                    format!("[{},{},{}]", sample(0), sample(rows / 2), sample(rows - 1))
                } else {
                    "[]".to_string()
                };
                let mut out_field = String::new();
                if let Some(d) = &write_dir {
                    let _ = fs::create_dir_all(d);
                    let outp = format!("{}/{:04}.las", d.trim_end_matches(['/', '\\']), idx);
                    match las.write_to_path(&outp, &write_opts()) {
                        Ok(()) => out_field = format!(",\"out\":{}", jstr(&outp)),
                        Err(e) => out_field = format!(",\"write_error\":{}", jstr(&e.to_string())),
                    }
                }
                format!(
                    "{{\"rows\":{rows},\"curves\":{ncur},\"mnemonics\":[{}],\"stats\":[{}],\"samples\":{samples}{out_field}}}",
                    mn.join(","),
                    stats.join(",")
                )
            }
        };
        entries.push(format!("{}:{}", jstr(f), body));
    }
    println!("{{{}}}", entries.join(","));
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("dump") {
        args.remove(0);
        let wd = take_str(&mut args, "--write-dir");
        dump(&args, wd);
        return;
    }
    let repeats = take(&mut args, "--repeats", 7);
    let warmup = take(&mut args, "--warmup", 1);
    let list = take_str(&mut args, "--list");
    if args.is_empty() {
        eprintln!("usage: lasio_bench examples|read|write ...");
        std::process::exit(2);
    }
    let mode = args.remove(0);
    let mut times: Vec<f64> = Vec::new();
    let mut extra = String::new();

    match mode.as_str() {
        "examples" => {
            let paths: Vec<PathBuf> = if let Some(l) = list {
                read_list(&l)
            } else {
                let mut v = Vec::new();
                walk(Path::new("tests/examples"), &mut v);
                v.sort_by_key(|p| norm(p));
                v
            };
            let (mut ok_files, mut failed) = (Vec::new(), Vec::new());
            for i in 0..(warmup + repeats) {
                let t0 = Instant::now();
                let mut sink = 0usize;
                let (mut ok, mut bad) = (Vec::new(), Vec::new());
                for p in &paths {
                    match LasFile::read(p) {
                        Ok(las) => {
                            sink = sink.wrapping_add(touch(&las));
                            ok.push(norm(p));
                        }
                        Err(e) => bad.push((norm(p), e.to_string())),
                    }
                }
                black_box(sink);
                let dt = t0.elapsed().as_secs_f64();
                if i == 0 {
                    ok_files = ok;
                    failed = bad;
                }
                if i >= warmup {
                    times.push(dt);
                }
            }
            extra.push_str(&format!(",\"n_files\":{}", paths.len()));
            extra.push_str(&format!(
                ",\"ok_files\":[{}]",
                ok_files
                    .iter()
                    .map(|s| jstr(s))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
            extra.push_str(&format!(
                ",\"failed\":[{}]",
                failed
                    .iter()
                    .map(|(f, e)| format!("{{\"file\":{},\"error\":{}}}", jstr(f), jstr(e)))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        "read" => {
            let path = args.first().expect("FILE").clone();
            let (mut rows, mut curves) = (0usize, 0usize);
            for i in 0..(warmup + repeats) {
                let t0 = Instant::now();
                let las = LasFile::read_with(&path, &ReadOptions::default()).expect("read failed");
                let s = touch(&las);
                let dt = t0.elapsed().as_secs_f64();
                black_box(s);
                if i >= warmup {
                    times.push(dt);
                }
                rows = las.curves.at(0isize).map(|c| c.data.len()).unwrap_or(0);
                curves = las.curves.len();
                drop(las);
            }
            extra.push_str(&format!(
                ",\"file\":{},\"rows\":{},\"curves\":{}",
                jstr(&path),
                rows,
                curves
            ));
        }
        "write" => {
            let path = args.first().expect("FILE").clone();
            let out = args.get(1).expect("OUT").clone();
            if let Some(parent) = Path::new(&out).parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut las = LasFile::read(&path).expect("read failed");
            black_box(touch(&las));
            let opts = write_opts();
            for i in 0..(warmup + repeats) {
                let t0 = Instant::now();
                // creates, writes via BufWriter, flushes, and closes (drop) inside the call
                las.write_to_path(&out, &opts).expect("write failed");
                let dt = t0.elapsed().as_secs_f64();
                if i >= warmup {
                    times.push(dt);
                }
            }
            let sz = fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            extra.push_str(&format!(
                ",\"file\":{},\"out\":{},\"out_bytes\":{}",
                jstr(&path),
                jstr(&out),
                sz
            ));
        }
        "writemany" => {
            let lst = args.first().expect("LIST").clone();
            let outdir = args.get(1).expect("OUTDIR").clone();
            let paths = read_list(&lst);
            let _ = fs::create_dir_all(&outdir);
            // untimed: parse everything and keep the objects alive in memory
            let mut objs: Vec<(usize, LasFile)> = Vec::new();
            let mut read_failed: Vec<String> = Vec::new();
            for (k, p) in paths.iter().enumerate() {
                match LasFile::read(p) {
                    Ok(las) => {
                        black_box(touch(&las));
                        objs.push((k, las));
                    }
                    Err(_) => read_failed.push(norm(p)),
                }
            }
            let outs: Vec<String> = objs
                .iter()
                .map(|(k, _)| format!("{}/{:04}.las", outdir.trim_end_matches(['/', '\\']), k))
                .collect();
            let opts = write_opts();
            let mut write_failed = 0usize;
            for i in 0..(warmup + repeats) {
                let t0 = Instant::now();
                let mut bad = 0usize;
                for ((_, las), out) in objs.iter_mut().zip(outs.iter()) {
                    // creates, writes via BufWriter, flushes, and closes (drop) inside the call
                    if las.write_to_path(out, &opts).is_err() {
                        bad += 1;
                    }
                }
                let dt = t0.elapsed().as_secs_f64();
                if i == 0 {
                    write_failed = bad;
                }
                if i >= warmup {
                    times.push(dt);
                }
            }
            let total: u64 = outs
                .iter()
                .map(|o| fs::metadata(o).map(|m| m.len()).unwrap_or(0))
                .sum();
            extra.push_str(&format!(
                ",\"n_files\":{},\"n_objects\":{},\"read_failed\":[{}],\"write_failed\":{},\"outdir\":{},\"out_bytes\":{}",
                paths.len(),
                objs.len(),
                read_failed.iter().map(|s| jstr(s)).collect::<Vec<_>>().join(","),
                write_failed,
                jstr(&outdir),
                total
            ));
        }
        _ => {
            eprintln!("unknown mode {mode}");
            std::process::exit(2);
        }
    }
    println!(
        "{{\"impl\":\"lasio-rs\",\"version\":{},\"mode\":{},\"repeats\":{},\"warmup\":{}{},\"seconds\":[{}]}}",
        jstr(env!("CARGO_PKG_VERSION")),
        jstr(&mode),
        repeats,
        warmup,
        extra,
        times.iter().map(|t| format!("{t:.9}")).collect::<Vec<_>>().join(",")
    );
}
