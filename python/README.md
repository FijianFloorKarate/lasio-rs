# lasio_rs — lasio-compatible Python bindings for lasio-rs

`lasio_rs` is a Python package that behaves like
[lasio](https://github.com/kinverarity1/lasio) 0.34 for the commonly used
API, with the slow parts (decoding the header and data sections, formatting
the ~ASCII section on write) done by the `lasio-rs` Rust crate:

```python
import lasio_rs as lasio
```

## How it is put together

* `src/lib.rs`: the native extension `lasio_rs._lasio_rs` (PyO3 0.30, numpy
  0.30). `read_las` parses LAS text into plain Python values plus numpy
  arrays. `format_header` and `format_data_*` produce the written text.
  The GIL is released while it parses and formats.
* `lasio_rs/*.py` is the object model, taken from lasio:
  - `las_items.py` (`HeaderItem`, `CurveItem`, `SectionItems`), `defaults.py`
    and `exceptions.py` are copied verbatim (MIT, credited in each file).
  - `las.py` is lasio's `LASFile` with `read()` replaced by the Rust call.
  - `writer.py` keeps lasio's side effects on the LASFile in Python, then
    hands the formatting to Rust.

  Because the classes are lasio's own, object identity, in-place mutation,
  `__getattr__`/`__setattr__` on sections, reprs and exceptions all match.
* File decoding follows lasio's `open_with_codecs` exactly: UTF-8 BOM, then
  `chardet` if installed, then the ad-hoc ascii/windows-1252/latin-1 test,
  then `io.open` text mode. So `las.encoding` and the decoded text match lasio
  in the same environment.

## Build and install

You need Rust (1.88+) and Python 3.9+ (tested with 3.12, 3.13 and 3.15).

```sh
pip install ./python                  # builds a release wheel via maturin and installs it
# or
pip install maturin
maturin build --release -m python/Cargo.toml -o dist
pip install dist/lasio_rs-*.whl
# development (editable):
cd python && maturin develop --release
```

Runtime dependency: `numpy`. `pandas` is needed only for `las.df()`.
Installing `chardet` is recommended, as it is for lasio: it makes encoding
detection identical to a lasio installation that has chardet.

On Windows (x86_64, MSVC or GNU Rust toolchain) the same commands work. For
Python 3.15, build the wheel on the target machine (`pip install ./python`).

## Supported API (parity-tested against lasio 0.34)

Module: `read(path | pathlib.Path | file-like | LAS text, **kwargs)` with
every lasio keyword argument (`ignore_header_errors`, `ignore_data`,
`index_unit`, `mnemonic_case`, `engine`, `read_policy`, `null_policy`,
`dtypes` (float/int/str), `encoding`, `encoding_errors`, `autodetect_encoding`,
…). Also `LASFile`, `HeaderItem`, `CurveItem`, `SectionItems`, `JSONEncoder`,
`exceptions` (`LASHeaderError`, `LASDataError`, `LASUnknownUnitError`),
`__version__` (`"0.34 (lasio-rs 0.1.1)"`) and `__rust_version__`.

`LASFile`: `index`, `keys()`, `values()`, `items()`, `las[mnemonic]`,
`las[i]`, `las[m] = array | CurveItem`, `well`, `curves`, `params`, `other`,
`version`, `sections`, `header`, `data` (also as a setter), `df()`,
`append_curve`, `insert_curve`, `delete_curve`, `update_curve`,
`append_curve_item`, `get_curve`, `curvesdict`, `stack_curves`, `depth_m`,
`depth_ft`, `index_unit`, `encoding`, `write(file_obj | path, **writer_kwargs)`
(all of lasio's writer options), `to_csv`, `json`.

Sections and items behave as in lasio: get/set by mnemonic, `in`,
attribute access (`las.well.NULL`, `hasattr(las.well, "STRT")`), iteration,
`len`, indexing and slicing (`las.curves[1:]` is a `SectionItems`),
case-insensitive look-ups for files read with `mnemonic_case="upper"`, and
duplicate-mnemonic suffixes (`:1`, `:2`). Header values have lasio's types:
`numpy.int64` / `numpy.float64` for numbers, `str` for API/UWI and
non-numeric values. Curve arrays have lasio's dtypes (`float64`, `int64`, or
`<U{n}` string arrays with the same width numpy gives lasio).

Exceptions match lasio's: `KeyError` for a missing mnemonic or a file with
no `~` sections, `IndexError` for a bad index, `LASHeaderError` for an
unparsable header line without `ignore_header_errors`, `ValueError` for a
~A section that cannot be reshaped, `FileNotFoundError`/`OSError` for
missing files and LiDAR files.

## Tests and parity harness

```sh
pip install pytest pandas chardet lasio==0.34
python -m pytest python/tests -q                       # run from the repo root

python python/parity/compare_lasio.py tests/examples tests/fixtures --json parity.json
python python/parity/bench_lasio.py tests/examples --repeat 5
```

`compare_lasio.py` reads every file with both libraries, both with
`ignore_header_errors=True` and with default options, and compares:
* every section item's mnemonics, unit, value (type and value) and descr;
* the curve data bit for bit (NaN == NaN), checking dtype as well;
* `index`, `data`, `df()`, `index_unit` and `encoding`;
* the bytes written by `write(fh, version=2.0)`, `write(fh)` and `version=1.2`.

It also covers the apps' scenarios: `index_unit="ft"`, `ignore_data=True`,
`StringIO`/str input, `las["X"] = array` followed by a write, writing to a
real text file, building a `LASFile()` from scratch, and the exception types
raised on unreadable inputs. It prints a summary table, lists every mismatch,
and exits 1 if there is one.

Results with lasio 0.34, numpy 2.5.5, pandas 3.1.2 and Python 3.13 on
`tests/examples` plus `tests/fixtures` (137 files): 976 cases and 309,412
field checks, **0 mismatches**. 18 cases are "lasio-err" (see below).
A second run on 708 real Kansas Geological Survey LAS files (207.5 MB) gave
4,973 cases, 1,452,967 checks and 0 mismatches.

Speed on Linux x86_64 with Python 3.13 (`bench_lasio.py`, median total time;
the machine had other load at the time):

| file set | lib | read s | read MB/s | write s | write MB/s | import s |
|---|---|---|---|---|---|---|
| tests/examples (103 files, 9.1 MB) | lasio | 1.080 | 8.4 | 1.166 | 8.0 | 0.131 |
| | lasio_rs | 0.212 | 42.7 | 0.219 | 42.7 | 0.068 |
| Kansas (708 files, 207.5 MB) | lasio | 52.13 | 4.0 | 34.67 | 6.7 | 0.092 |
| | lasio_rs | 3.35 | 61.9 | 5.74 | 40.1 | 0.080 |

On the Kansas set lasio_rs reads 15.6x and writes 6.0x faster than lasio. Part
of the remaining read time is `chardet`, which is called exactly as lasio
calls it. Part of the write time is lasio's own pre-write logic in Python
(deepcopy of ~V, STRT/STOP/STEP update, `las.data` vstack).

## Known gaps and differences

* **Files lasio cannot read.** Three LAS 3.0 example files have several `~A`
  sections. lasio's numpy engine (`genfromtxt` with `max_rows`) returns a 0-d
  array for them and lasio raises `TypeError: iteration over a 0-d array`.
  lasio_rs reads these files. The parity harness reports them as
  `lasio-err`, not as failures.
* **Text input with bare CR line endings.** lasio splits `StringIO` and
  string input on `\n` only. lasio_rs treats `\r` as a line end too
  (universal newlines). Files read from disk are not affected, because lasio
  opens them in text mode, which also uses universal newlines.
* `LASFile.to_excel()` raises `NotImplementedError`. Use lasio, or the Rust
  crate's `excel` feature.
* `dtypes` other than float/int/str (for example `datetime`) are rejected with
  `ValueError`.
* Exception *messages* can differ from lasio's. lasio puts tracebacks in some
  messages. The exception *types* match.
* lasio's import-time `logging.TRACE_LASIO` level is not registered.
* `read()` also accepts `bytes` and binary file objects (decoded like a
  file on disk). lasio does not support these.
