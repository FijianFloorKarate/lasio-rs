# lasio-rs

[![crates.io](https://img.shields.io/crates/v/lasio-rs.svg)](https://crates.io/crates/lasio-rs)
[![docs.rs](https://img.shields.io/docsrs/lasio-rs)](https://docs.rs/lasio-rs)
[![CI](https://github.com/FijianFloorKarate/lasio-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/FijianFloorKarate/lasio-rs/actions/workflows/ci.yml)
[![license: MIT](https://img.shields.io/crates/l/lasio-rs.svg)](https://github.com/FijianFloorKarate/lasio-rs/blob/main/LICENSE)

Rust port of lasio (https://github.com/kinverarity1/lasio).

`lasio-rs` reads and writes **Log ASCII Standard** (LAS) well-log files —
LAS 1.2, 2.0 and (read-only) 3.0 — and mirrors the behaviour of the Python
[lasio](https://github.com/kinverarity1/lasio) package (version 0.34) as
closely as practical: header parsing quirks, NULL and read policies,
duplicate-mnemonic handling, encoding detection and the exact text layout of
written files.

All credit for the design, the parsing rules and the test suite goes to
**Kent Inverarity and the lasio contributors**. This crate is an independent
port and is not affiliated with or endorsed by the lasio project.

> **Not LiDAR.** "LAS" here means the Canadian Well Logging Society's *Log
> ASCII Standard* for well logs. The ASPRS LiDAR point-cloud format also uses
> the `.las` extension; it is a binary format and is **not** supported. Opening
> a LiDAR file (it starts with the `LASF` signature) returns
> `LasError::NotLas`.

## Installation

`lasio-rs` is published on [crates.io](https://crates.io/crates/lasio-rs).
Add it with:

```sh
cargo add lasio-rs
```

or put this in your `Cargo.toml`:

```toml
[dependencies]
lasio-rs = "0.1"
```

The library is imported as `lasio_rs` (for example `use lasio_rs::LasFile;`).
API documentation is on [docs.rs/lasio-rs](https://docs.rs/lasio-rs).
Minimum Rust version: 1.88 (the `excel` and `polars` features pull in
dependencies that need 1.89).

To install the command-line tool (see [Command-line tool](#command-line-tool)):

```sh
cargo install lasio-rs
```

### Optional cargo features

All of these are off by default (the default build has no HTTP, Excel or
polars dependency):

| Feature | What it adds | Dependency |
|---|---|---|
| `url` | `LasFile::read_url(url)` / `read_url_with`, `lasio_rs::read_url`, and `LasFile::read("http://…")` fetches over plain HTTP (blocking). | `ureq` (no TLS) |
| `url-tls` | Also `https://` URLs (implies `url`). | `ureq` + `rustls` |
| `excel` | `LasFile::to_excel(path)`, `to_excel_bytes()`, `to_excel_workbook()`: lasio's `ExcelConverter` layout (sheets `Header` and `Curves`). | `rust_xlsxwriter` |
| `polars` | `LasFile::to_polars()` and `DataFrame::to_polars()`; the index is the first column. | `polars` (default features off) |

```toml
lasio-rs = { version = "0.1", features = ["url", "excel", "polars"] }
```

## Python bindings

The [`python/`](python/) directory contains `lasio_rs`, a Python package
(PyO3 + maturin) that is a drop-in for the commonly used part of lasio 0.34:

```python
import lasio_rs as lasio

las = lasio.read("well.las", ignore_header_errors=True)
gr = las["GR"]                       # numpy array, same dtype as lasio
with open("out.las", "w") as fh:
    las.write(fh, version=2.0)       # byte-identical to lasio
```

Build/install with `pip install ./python` (needs a Rust toolchain) or
`maturin build --release -m python/Cargo.toml`. It is a separate crate with
its own workspace, so the `lasio-rs` crate itself never depends on PyO3. See
[python/README.md](python/README.md) for the supported API, the parity
harness against lasio and the known differences.

## Quick start

```rust
use lasio_rs::{LasFile, WriteOptions};

fn main() -> lasio_rs::Result<()> {
    // Read a LAS file (lasio.read("sample.las")).
    let mut las = LasFile::read("tests/examples/sample.las")?;

    // Header items by mnemonic, curves by mnemonic.
    println!("well: {}", las.well["WELL"].value);
    for curve in las.curves.iter() {
        println!("{} [{}] {} samples", curve.mnemonic(), curve.unit, curve.data.len());
    }
    println!("first DT value: {:?}", las["DT"].get(0));

    // Write LAS 2.0 as text, or to a file.
    let text = las.write_string(&WriteOptions::new().version(2.0))?;
    println!("{} characters written", text.len());
    las.write_to_path("out.las", &WriteOptions::new().version(2.0))?;
    Ok(())
}
```

`tests/examples/sample.las` is one of lasio's example files, included in this
repository; point the path at your own `.las` file. A longer walkthrough
follows, and the full example is in
[`examples/quickstart.rs`](https://github.com/FijianFloorKarate/lasio-rs/blob/main/examples/quickstart.rs)
(`cargo run --example quickstart`).

## Library usage

```rust
use lasio_rs::{LasFile, ReadOptions, WriteOptions, MnemonicCase, Policy};

fn main() -> lasio_rs::Result<()> {
    // lasio.read("sample.las")
    let mut las = LasFile::read("tests/examples/sample.las")?;

    // Header sections are SectionItems: access by mnemonic or position.
    println!("well name: {}", las.well["WELL"].value);
    println!("null value: {}", las.well["NULL"].value);
    for item in las.params.iter() {
        println!("{:<6} {:<6} {:<12} {}", item.mnemonic(), item.unit, item.value, item.descr);
    }

    // Curves carry their data.
    for curve in las.curves.iter() {
        println!("{} [{}] {} samples", curve.mnemonic(), curve.unit, curve.data.len());
    }
    let dt = las.curve_data("DT")?;           // las["DT"]
    let depth_m = las.depth_m()?;             // las.depth_m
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
```

Other conveniences: `las.data()` (2-D array of all curves),
`las.set_data(...)` / `set_data_from_df`, `las.stack_curves("CBP", true)`,
`las.depth_ft()`, `las.index()`, `las.keys()/values()/items()`,
`las.update_start_stop_step(...)`, `las.summary()`, and
`SectionItems` methods for case-insensitive lookup, renaming
(`item.set_mnemonic`), insertion, deletion and duplicate suffixes (`DEPT:1`,
`DEPT:2`).

## Command-line tool

A small CLI is included (`cargo install --path .` or `cargo run --bin lasio-rs --`):

```text
lasio-rs info FILE                          summary of headers and curves
lasio-rs header FILE [SECTION]              print header section tables
lasio-rs json FILE                          lasio-style JSON on stdout
lasio-rs csv FILE [--units line|brackets|parentheses|none]
lasio-rs convert IN OUT [--version 1.2|2.0] [--wrap yes|no] [--overwrite]
                        [--ignore-header-errors] [--fmt %.5f]
lasio-rs --version
```

Example: `lasio-rs convert old_12.las new_20.las --version 2.0 --wrap no`.

## Compatibility with lasio

- Ported from Python [lasio](https://github.com/kinverarity1/lasio) 0.34.
  251 of lasio's 265 test functions are ported and pass; the 14 that are not
  mostly test Python-only behaviour (pickle, the `git describe` version
  helper, the `lasio.examples` module, Python's `json.dumps`, and similar),
  plus two Excel-export tests. See
  [`tests/PORTED_TESTS.md`](https://github.com/FijianFloorKarate/lasio-rs/blob/main/tests/PORTED_TESTS.md).
- Written LAS output is byte-identical to lasio on lasio's example files
  (see [REPORT.md](https://github.com/FijianFloorKarate/lasio-rs/blob/main/REPORT.md)).
- lasio's 133 example files: 105 are parsed by both libraries. 7 more are
  read by lasio-rs but not by lasio 0.34 in the benchmark environment: the
  three LAS 3.0 "0-d Array" files (lasio raises `TypeError`) and the four
  UTF-16 encoded files (lasio cannot find the sections or fails in the
  header). One further file, `encodings_utf8.las`, is read by both, but one
  non-ASCII curve mnemonic is decoded differently. See
  [benchmarks/results/table.md](https://github.com/FijianFloorKarate/lasio-rs/blob/main/benchmarks/results/table.md).
- Known differences from lasio are listed under
  [Documented differences](#documented-differences) below.

## Feature parity with lasio 0.34

| Feature | lasio | lasio-rs | Notes |
|---|---|---|---|
| Read LAS 1.2 / 2.0 | yes | yes | |
| Read LAS 3.0 (`~Log_Definition`, `~Log_Data`, `~Log_Parameter`, other sections) | partial | partial | Same mapping as lasio; other LAS 3 sections are kept as raw/extra sections. |
| Wrapped data (`WRAP. YES`) | yes | yes | |
| Delimiters SPACE / TAB / COMMA (`DLM`) | yes | yes | |
| Sections ~V ~W ~C ~P ~O ~A, custom sections | yes | yes | |
| Header-line parsing quirks (colons in units/descr, times, dots in mnemonics) | yes | yes | Same regular expressions. |
| `mnemonic_case` upper/lower/preserve | yes | yes | |
| Duplicate mnemonics → `:1`, `:2` suffixes; rename; delete | yes | yes | |
| `ignore_header_errors`, `ignore_comments`, `ignore_data_comments`, `ignore_data` | yes | yes | |
| `null_policy` / `read_policy` (named + custom lists + regex) | yes | yes | Unknown string keys in a custom list are ignored (logged), like lasio; an unknown *named* policy is an error (lasio: `KeyError`). |
| `accept_regexp_sub_recommendations` | yes | yes | |
| `dtypes` (auto / per-curve / dict / none) | yes | yes | |
| `engine="numpy"` / `"normal"` | yes | yes | Fast engine is bounded by the section end (see below). |
| Encodings: BOM, explicit `encoding=`, `encoding_errors` | yes | yes | Via `encoding_rs` + hand-written codecs for latin-1 / cp1252 / UTF-16. Python codec names (`cp1252`, `iso8859-2`, `mac-roman`, …) are accepted. |
| Encoding autodetection | chardet / cchardet | BOM / UTF-16 / UTF-8 checks, then `chardetng` | Pure Rust. Reports chardet-style names (`ISO-8859-1`, `Windows-1252`, `Windows-1251`, `UTF-16LE`, …). Results may differ from whichever chardet version is installed. |
| Read from path / string / bytes / reader / URL | yes | yes | URLs need the `url` feature (`url-tls` for https). |
| Write LAS 1.2 / 2.0, wrapped/unwrapped, `fmt`, `column_fmt`, `len_numeric_field`, spacers, `data_section_header`, `mnemonics_header` | yes | yes | Byte-identical output on lasio's example files (see [REPORT.md](https://github.com/FijianFloorKarate/lasio-rs/blob/main/REPORT.md)). Wrapped output breaks at hyphens like `textwrap`. `WriteOptions::newline("\r\n")` writes CRLF (what text-mode `write()` produces on Windows). |
| Write LAS 3.0 | no | no | |
| `las.df()` / `set_data_from_df` | pandas | `DataFrame` struct | Minimal column-store, not pandas. |
| `to_excel` / `to_csv` | yes / yes | `excel` feature / yes | Same sheets and cells as lasio (checked cell by cell against openpyxl output); string curve data is written as text (lasio raises `TypeError`). |
| polars `DataFrame` | no | `polars` feature | `LasFile::to_polars()`. |
| JSON export | yes | yes | Integers (header values and curve data) exported as numbers — lasio emits `null` for numpy integers; string curve data supported (lasio raises `TypeError`). |
| `depth_m` / `depth_ft`, `stack_curves`, `update_curve`, `append/insert/delete_curve` | yes | yes | |
| Pickling / `copy.deepcopy` | yes | `Clone` | |
| Command-line tools | `lasio` scripts | `lasio-rs` binary | Different commands. |

### Documented differences

- **Fast engine row count.** lasio's numpy engine passes `max_rows` computed
  from line numbers and can drop the last data row or crash on single-value
  data sections ("0-d array"). lasio-rs reads exactly to the end of the data
  section.
- **Writing with an empty index.** lasio raises `IndexError` when writing a
  file that has no data rows; lasio-rs writes the headers and an empty `~A`
  section.
- **JSON.** Integer values — parsed header values such as `STEP.  -1` and
  integer curve data, which lasio holds as numpy integers and serialises as
  `null` — are written as numbers; string curves are written instead of
  raising `TypeError`.
- **Encoding detection** is staged: BOM (UTF-8/16/32), BOM-less UTF-16,
  ASCII and strict UTF-8 are recognised first; any other 8-bit text goes to
  Mozilla's `chardetng`. chardetng is statistical and not chardet, so names
  and edge-case results can differ. One tie-break is added: when chardetng
  picks a Latin-script single-byte codec (windows-1250, ISO-8859-2, …) but the
  sample has only a handful of high bytes (≤ 8, or ≤ 1% of the sample), the
  Western codec is reported instead — `ISO-8859-1`, or `Windows-1252` if a
  byte in `0x80..0x9F` occurs — matching chardet 5 and lasio's own
  `encodings_cp1252.las` / `encodings_iso88591.las` tests (a lone `0xBA` is
  `º`, not `ş`).
- **Text wrapping** follows `textwrap.TextWrapper` including
  `break_on_hyphens=True`, using CPython 3.15's `wordsep_re` and
  `_handle_long_word` (older CPythons do not break long words at hyphens).
- **Output newlines** default to `\n` (also on Windows). Python's text-mode
  `write()` emits `os.linesep`; pass `WriteOptions::newline("\r\n")` for
  CRLF.
- **URLs**: only strings starting with `http://` or `https://` are treated as
  URLs (lasio uses `startswith("http")`), and only with the `url` feature.
- **Excel**: header values `NaN`/`inf` are left empty; string curve data is
  written as text.
- **Unknown policy keys.** An unknown string in a custom `null_policy` /
  `read_policy` list is ignored with a warning. (In lasio it is appended to
  the substitution list and, being a string, would later be unpacked as a
  regexp pattern/replacement pair; ignoring it is the documented intent.)
- `set_data(..., truncate=true)` truncates as documented (lasio's
  implementation has a bug that ignores it).

## Tests

`cargo test` runs the port of lasio's own test suite (see
[`tests/PORTED_TESTS.md`](https://github.com/FijianFloorKarate/lasio-rs/blob/main/tests/PORTED_TESTS.md) for the mapping of every
lasio test function) plus unit tests. All LAS files used are lasio's own
example files, copied into `tests/examples/`.

Run the feature-gated tests with `cargo test --features url,excel,polars`
(`--all-features` also enables `url-tls`, which needs a C toolchain for
rustls).

A differential harness (`examples/lasdump.rs` + `tools/differential/compare.py`)
compares parsing, data and written output against Python lasio for every
example file; it requires a local Python environment with lasio installed.


## Benchmarks

Speed and memory comparison of lasio-rs against Python lasio 0.34, measured on Windows
(AMD Ryzen 9 5900HS, 16 logical cores, 15.4 GB RAM), **under background load** (total CPU
load about 78-80 % at the start, about 1-2 % at the end), power plan "Silent" on AC.
Inputs: the 708 real public KGS Kansas LAS files (read in place), lasio's own example files,
and seeded synthetic LAS 2.0 files (depth + 15 curves). Default options on both sides.
3 repeats x 2 interleaved rounds (6 samples each); speedup = lasio median / lasio-rs median.
Harness, method and full details: [benchmarks/README.md](https://github.com/FijianFloorKarate/lasio-rs/blob/main/benchmarks/README.md);
results: [benchmarks/results/table.md](https://github.com/FijianFloorKarate/lasio-rs/blob/main/benchmarks/results/table.md).

| Workload | lasio median (s) | lasio-rs median (s) | Speedup |
|---|---:|---:|---:|
| read Kansas (708 files, 207.5 MB) | 71.44 | 5.64 | **12.7x** |
| write Kansas (708 files) | 55.23 | 19.76 | 2.8x |
| read lasio examples (105 files, 9.1 MB) | 2.12 | 0.27 | 8.0x |
| read synthetic 1 MB | 0.076 | 0.023 | 3.3x |
| read synthetic 10 MB | 0.84 | 0.26 | 3.2x |
| read synthetic 100 MB | 9.59 | 4.05 | 2.4x |
| read synthetic 10 MB wrapped | 3.62 | 0.81 | 4.5x |
| write synthetic 1 MB | 0.34 | 0.12 | 2.9x |
| write synthetic 10 MB | 3.41 | 1.15 | 3.0x |
| write synthetic 100 MB | 33.99 | 11.93 | 2.8x |
| cold process, read synthetic 10 MB (incl. startup) | 0.95 | 0.24 | 3.9x |
| cold process, read tiny `sample.las` (startup baseline) | 0.267 | 0.017 | 15.7x |

| Peak memory | lasio | lasio-rs | lasio-rs uses |
|---|---:|---:|---:|
| tiny `sample.las` (baseline) | 33 MB | 7 MB | about 1/5 |
| read synthetic 100 MB | 1036 MB | 518 MB | about half |
| read Kansas (708 files, one pass) | 62 MB | 19 MB | about 1/3 |

Written files were byte-identical between the two libraries for all synthetic
writes and all 708 Kansas writes.

Caveats: single machine, single run **under background load** (about 78-80 %
CPU at the start), so absolute seconds are slower and noisier than on an idle
machine; the speedup ratios are the more robust figure. The memory saving
depends on the workload: about two thirds less on the Kansas files, about half
on the 100 MB file.

## License

MIT — see [LICENSE](https://github.com/FijianFloorKarate/lasio-rs/blob/main/LICENSE).
Original lasio code copyright (c) 2013-2020 Kent Inverarity and contributors;
Rust port copyright (c) 2026 Preston Cook. Thanks to Kent Inverarity and the
lasio contributors for lasio.

Links: [crates.io](https://crates.io/crates/lasio-rs) ·
[docs.rs](https://docs.rs/lasio-rs) ·
[GitHub](https://github.com/FijianFloorKarate/lasio-rs) ·
[lasio (Python)](https://github.com/kinverarity1/lasio) ·
[changelog](https://github.com/FijianFloorKarate/lasio-rs/blob/main/CHANGELOG.md)
