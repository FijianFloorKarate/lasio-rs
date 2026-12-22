# lasio-rs — port report

Rust port of lasio 0.34 (upstream commit `fbbe9dd`, MIT, Kent Inverarity and
contributors). Date: 2026-12-22. Toolchain: Rust 1.100.1 (GNU, Windows).

## What is implemented

- **Reading** LAS 1.2 / 2.0 / 3.0: wrapped and unwrapped data; SPACE, TAB and
  COMMA delimiters; sections ~V ~W ~C ~P ~O ~A plus custom sections. LAS 3.0
  `~Log_Definition`, `~Log_Parameter` and `~Log_Data` map the same way lasio
  maps them, and the other LAS 3 sections are kept as extra sections.
- **Header parsing** uses lasio's regular expressions, including the
  time-value, dotted-mnemonic and colon-in-unit/description quirks, numeric
  parsing, comma decimal marks, kept-as-string API/UWI, and
  `ignore_header_errors`.
- **SectionItems** supports access by mnemonic or position, case-insensitive
  lookup, duplicate suffixes (`:1`, `:2`), renaming, insertion, deletion,
  `dictview`, `json` and the table `Display`.
- **Read options:** `mnemonic_case`, `null_policy` / `read_policy` (named,
  custom lists and regex), `accept_regexp_sub_recommendations`,
  `ignore_comments`, `ignore_data_comments`, `ignore_data`, `dtypes`,
  `index_unit`, and the `numpy` / `normal` engines with lasio's
  engine-selection rules.
- **Encoding:** BOM handling, explicit `encoding=` and `encoding_errors`, and
  autodetection through a pure-Rust heuristic.
- **Writing** LAS 1.2 and 2.0: wrapped and unwrapped output, version
  conversion, `fmt`, `column_fmt`, `len_numeric_field`, spacers,
  `data_section_header`, `mnemonics_header`, STRT/STOP/STEP updates and
  section widths. Output is byte-identical to lasio on its example files.
- **Conveniences:** `df()` (a minimal DataFrame), `data()`, `set_data`,
  `set_data_from_df`, `depth_m` and `depth_ft`, `stack_curves`, `index`,
  curve append, insert, replace, update and delete, `to_csv`, JSON export and
  `summary`.
- **CLI** (`lasio-rs`): `info`, `header`, `json`, `csv` and `convert`.
- **Packaging:** LICENSE (MIT, with both copyright lines), README with a
  feature-parity table, GitHub Actions CI (ubuntu and windows: fmt, clippy,
  test), and a local git repository with one commit (nothing pushed).

## Test results

| check | result |
|---|---|
| `cargo test` | **261 passed, 0 failed, 0 ignored** (251 ported lasio tests + 9 unit tests + 1 doctest) |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | clean |

Of lasio's **265** test functions, **251 are ported** and **14 are not**:
- 4 in `test_examples` (they need the `lasio.examples` module or network
  access)
- 3 in `test_version` (they test the git/VCS version helper)
- 2 Excel tests
- 1 pickle test
- 2 tests of Python's own `json.dumps` behaviour
- 1 Python attribute-setter check
- 1 missing-argument `TypeError`, which is a compile error in Rust

Some tests are only partly ported: `test_emptyparam` and
`test_mmenomic_names_behavior` drop their Python-only parts. Full per-test
mapping: `tests/PORTED_TESTS.md`.

For reference, running the upstream suite with the local Python environment
gave 255 of 265 passing. The 10 failures were environment-related:
- chardet 7.7 encoding names (6)
- the examples path (2)
- git tags (2)

All LAS data used by the tests is lasio's own `tests/examples` directory,
copied unchanged into `tests/examples/`.

## Differential comparison against Python lasio

`examples/lasdump.rs` and `tools/differential/compare.py` ran over all 133
example LAS files with 5 read-option variants. Each run compares:
- parsed sections and items
- curve data and dtypes
- the detected index unit
- written LAS 2.0, LAS 1.2, wrapped LAS 2.0, and LAS 2.0 with
  `mnemonics_header`, `fmt` and `column_fmt`
- CSV
- JSON

| variant | identical | identical ignoring JSON export |
|---|---|---|
| default | 97/133 | 124/133 |
| engine=normal | 97/133 | 127/133 |
| null_policy=aggressive | 101/133 | 127/133 |
| mnemonic_case=preserve | 97/133 | 124/133 |
| ignore_header_errors | 97/133 | 124/133 |

Every remaining difference is a documented, intentional deviation:

1. **JSON export (all the JSON-only differences):** lasio stores parsed header
   integers and integer curve data as numpy integers, which its JSON encoder
   writes as `null`. lasio also raises `TypeError` for string curve data.
   lasio-rs writes the actual numbers and strings.
2. **`0-d Array #1–3 (MS).las`** (default "numpy" engine only): lasio crashes
   with `TypeError` on a data section holding a single value. lasio-rs reads
   it.
3. **`blank_line`, `header_only`, `issue79`, `missing_a_section`:** lasio
   raises `IndexError` when writing a file with no data rows. lasio-rs writes
   the headers and an empty `~A`.
4. **`encodings_cp1252`, `encodings_iso88591`:** the locally installed chardet
   7.7 guesses CP437 and decodes `0xBA` as `║`. lasio-rs follows lasio's own
   test expectation (chardet 5.x, ISO-8859-1) and decodes it as `º`, which is
   the correct character for these files.

## Known parity gaps and deviations

- No LAS 3.0 writing (lasio doesn't write it either).
- `df()` returns a small column-store struct, not pandas (`to_polars()` with
  the `polars` feature).
- Excel export, URL reading and polars conversion are optional cargo features
  (`excel`, `url` / `url-tls`, `polars`), all off by default.
- Encoding autodetection: BOM, BOM-less UTF-16, ASCII and strict UTF-8 first,
  then `chardetng` with a Western-codec tie-break for sparse high bytes. It is
  not chardet, so rare files may be named differently.
- Text wrapping splits at hyphens like Python `textwrap` (CPython 3.15 rules).
- Output newlines default to `\n`; `WriteOptions::newline("\r\n")` gives CRLF.
- Unknown string keys in a custom policy list are ignored (logged).
- The fast engine reads exactly to the section end, without lasio's
  `max_rows` off-by-one.
- `set_data(truncate=true)` works as documented. lasio's implementation
  ignores it.
- In `test_read_incorrect_shape`, lasio surfaces numpy's `ValueError`.
  lasio-rs returns `LasError::Data("Cannot reshape ...")`.

## Uncertainties

- Float formatting reimplements Python's `repr` and `%`-formatting. It is
  checked against every example file and every test, but rare edge cases,
  such as extreme exponents in `%g` with unusual precision, could still
  differ.
- The differential harness used lasio 0.34 with a recent numpy and Python.
  Other numpy versions can change lasio's own behaviour in edge cases, for
  example dtype promotion of mixed columns.
- `Cargo.toml` `repository` is left blank, and the README install snippet
  uses a `<owner>` placeholder, because no remote exists.
