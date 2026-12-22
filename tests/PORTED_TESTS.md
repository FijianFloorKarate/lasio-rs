# Ported lasio tests

Mapping of every test function in lasio 0.34's `tests/test_*.py` (upstream
commit fbbe9dd) to the Rust integration tests in this directory. Rust tests
keep the Python function names (hence some `#[allow(non_snake_case)]`).

**Summary:** 265 lasio test functions; **251 ported** (all passing, none
ignored), **14 not ported** for the reasons given below.

| lasio file | lasio tests | ported | not ported |
|---|---|---|---|
| test_api.py | 13 | 13 | 0 |
| test_encoding.py | 20 | 20 | 0 |
| test_enhancements.py | 21 | 21 | 0 |
| test_examples.py | 4 | 0 | 4 (need the `lasio.examples` module / network) |
| test_header_items.py | 5 | 4 | 1 (Python attribute-setter check) |
| test_json.py | 5 | 3 | 2 (test Python's `json.dumps` behaviour) |
| test_null_policy.py | 24 | 24 | 0 |
| test_open_file.py | 5 | 5 | 0 |
| test_read.py | 73 | 73 | 0 |
| test_read_30.py | 4 | 4 | 0 |
| test_read_header_line.py | 13 | 13 | 0 |
| test_sectionitems.py | 22 | 22 | 0 |
| test_serialization.py | 1 | 0 | 1 (pickle) |
| test_speed.py | 0 | 0 | 0 (benchmark commented out upstream) |
| test_stack_curves.py | 14 | 13 | 1 (missing-argument `TypeError` is a compile error in Rust) |
| test_version.py | 3 | 0 | 3 (`git describe` / VCS version helper) |
| test_wrapped.py | 3 | 3 | 0 |
| test_write.py | 35 | 33 | 2 (Excel export not implemented) |
| **total** | **265** | **251** | **14** |

Shared helpers: `tests/common/mod.rs` (`egfn`, `stegfn`, read helpers,
`assert_allclose`) and `tests/misc1_jsonparse/mod.rs` (a tiny `json.loads`
stand-in so the crate needs no JSON dev-dependency).



### test_read.py (73 tests) -> tests/test_read.rs

| lasio test | Rust test | notes |
|---|---|---|
| test_read_v12_sample | test_read_v12_sample |  |
| test_read_v12_sample_curve_api | test_read_v12_sample_curve_api |  |
| test_read_v12_sample_minimal | test_read_v12_sample_minimal |  |
| test_read_v12_sample_wrapped | test_read_v12_sample_wrapped |  |
| test_read_v2_sample | test_read_v2_sample |  |
| test_read_v2_sample_based | test_read_v2_sample_based |  |
| test_read_v2_sample_minimal | test_read_v2_sample_minimal |  |
| test_read_v2_sample_wrapped | test_read_v2_sample_wrapped |  |
| test_read_v2_1_sample | test_read_v2_1_sample |  |
| test_dodgy_param_sect | test_dodgy_param_sect | LASHeaderError -> LasError::Header |
| test_ignore_header_errors | test_ignore_header_errors |  |
| test_mnemonic_good | test_mnemonic_good |  |
| test_mnemonic_duplicate | test_mnemonic_duplicate |  |
| test_mnemonic_leading_period | test_mnemonic_leading_period |  |
| test_mnemonic_missing | test_mnemonic_missing |  |
| test_mnemonic_missing_multiple | test_mnemonic_missing_multiple |  |
| test_multi_curve_mnemonics | test_multi_curve_mnemonics |  |
| test_multi_missing_curve_mnemonics | test_multi_missing_curve_mnemonics |  |
| test_multi_curve_mnemonics_gr | test_multi_curve_mnemonics_gr |  |
| test_inf_uwi | test_inf_uwi |  |
| test_v12_inf_uwi_leading_zero_value | test_v12_inf_uwi_leading_zero_value | isinstance(Number) -> Value::is_number() |
| test_v12_inf_api_leading_zero_value | test_v12_inf_api_leading_zero_value | isinstance(Number) -> Value::is_number() |
| test_v2_inf_uwi_leading_zero_value | test_v2_inf_uwi_leading_zero_value | isinstance(Number) -> Value::is_number() |
| test_v2_inf_api_leading_zero_value | test_v2_inf_api_leading_zero_value | isinstance(Number) -> Value::is_number() |
| test_missing_vers_loads | test_missing_vers_loads |  |
| test_missing_vers_missing_headeritem | test_missing_vers_missing_headeritem |  |
| test_missing_vers_write_version_none_fails | test_missing_vers_write_version_none_fails | KeyError -> LasError::Key; writes to String instead of sys.stdout |
| test_missing_vers_write_version_specified_works | test_missing_vers_write_version_specified_works |  |
| test_missing_wrap_loads | test_missing_wrap_loads |  |
| test_missing_wrap_missing_headeritem | test_missing_wrap_missing_headeritem |  |
| test_missing_wrap_write_wrap_none_fails | test_missing_wrap_write_wrap_none_fails | KeyError -> LasError::Key; writes to String instead of sys.stdout |
| test_missing_wrap_write_wrap_specified_works | test_missing_wrap_write_wrap_specified_works |  |
| test_missing_null_loads | test_missing_null_loads |  |
| test_missing_null_missing_headeritem | test_missing_null_missing_headeritem |  |
| test_barebones | test_barebones |  |
| test_barebones_missing_all_sections | test_barebones_missing_all_sections |  |
| test_not_a_las_file | test_not_a_las_file | KeyError -> LasError::Key |
| test_comma_decimal_mark_data | test_comma_decimal_mark_data |  |
| test_comma_decimal_mark_params | test_comma_decimal_mark_params |  |
| test_missing_a_section | test_missing_a_section |  |
| test_blank_line_in_header | test_blank_line_in_header |  |
| test_duplicate_step | test_duplicate_step |  |
| test_blank_line_at_start | test_blank_line_at_start |  |
| test_missing_STRT_STOP | test_missing_STRT_STOP | #[allow(non_snake_case)] |
| test_UWI_API_leading_zero | test_UWI_API_leading_zero | #[allow(non_snake_case)] |
| test_sparse_curves | test_sparse_curves |  |
| test_issue92 | test_issue92 |  |
| test_emptyparam | test_emptyparam | capsys check (message not printed to stdout) not portable; header assertion ported |
| test_data_characters_1 | test_data_characters_1 |  |
| test_data_characters_2 | test_data_characters_2 |  |
| test_data_characters_numeric | test_data_characters_numeric |  |
| test_data_characters_types | test_data_characters_types | pandas is_string_dtype/is_float_dtype mapped to DataFrame CurveData::dtype() |
| test_strip_square_brackets | test_strip_square_brackets |  |
| test_index_unit_equals_f | test_index_unit_equals_f |  |
| test_index_unit_equals_m | test_index_unit_equals_m |  |
| test_read_incorrect_shape | test_read_incorrect_shape | lasio raises ValueError (re-raised numpy reshape error); crate maps this to LasError::Data per src/error.rs docs — test asserts Data + 'Cannot reshape' message |
| test_dot_delimiter_issue_264 | test_dot_delimiter_issue_264 |  |
| test_issue_201_non_delimiter_colon_start | test_issue_201_non_delimiter_colon_start |  |
| test_issue_201_non_delimiter_colon_end | test_issue_201_non_delimiter_colon_end |  |
| test_header_only_file | test_header_only_file |  |
| test_read_cyrillic_depth_unit | test_read_cyrillic_depth_unit |  |
| test_section_parser_num_except_pass | test_section_parser_num_except_pass | SectionParser.num(None) -> reader::num_value(&Value::None) == Value::None |
| test_skip_comments_in_data_section | test_skip_comments_in_data_section |  |
| test_quoted_substrings_in_data_section | test_quoted_substrings_in_data_section |  |
| test_read_v2_sample_empty_other_section | test_read_v2_sample_empty_other_section |  |
| test_sample_dtypes_specified | test_sample_dtypes_specified | lasio.examples.open -> tests/examples; read_policy=[] -> Policy::none(); isinstance checks -> DataValue variants |
| test_sample_dtypes_specified_as_dict | test_sample_dtypes_specified_as_dict | lasio.examples.open -> tests/examples; read_policy=[] -> Policy::none(); isinstance checks -> DataValue variants |
| test_sample_dtypes_specified_as_false | test_sample_dtypes_specified_as_false | lasio.examples.open -> tests/examples; read_policy=[] -> Policy::none(); isinstance checks -> DataValue variants |
| test_index_null_issue227 | test_index_null_issue227 |  |
| test_excess_curves | test_excess_curves | df() via crate DataFrame |
| test_tab_dlm_normal_engine | test_tab_dlm_normal_engine |  |
| test_tab_dlm_numpy_engine | test_tab_dlm_numpy_engine |  |
| test_df_include_units | test_df_include_units | df() via crate DataFrame |

### test_read_30.py (4 tests) -> tests/test_read_30.rs

| lasio test | Rust test | notes |
|---|---|---|
| test_read_v30_sample | test_read_v30_sample |  |
| test_read_v30_sample_standard_sections | test_read_v30_sample_standard_sections | las.sections[...] -> las.section(name)/section_names() |
| test_read_v30_tab_dlm_normal_engine | test_read_v30_tab_dlm_normal_engine |  |
| test_read_v30_tab_dlm_numpy_engine | test_read_v30_tab_dlm_numpy_engine |  |

### test_read_header_line.py (13 tests) -> tests/test_read_header_line.rs

| lasio test | Rust test | notes |
|---|---|---|
| test_time_str_and_colon_in_desc | test_time_str_and_colon_in_desc | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_time_str_and_colon_in_desc_2 | test_time_str_and_colon_in_desc_2 | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_cyrillic_depth_unit | test_cyrillic_depth_unit | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_unit_stat_with_dot | test_unit_stat_with_dot | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_value_field_with_num_colon | test_value_field_with_num_colon | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_non_delimiter_colon_in_desc | test_non_delimiter_colon_in_desc | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_dot_in_name | test_dot_in_name | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_pattern_arg | test_pattern_arg | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_unit_with_space | test_unit_with_space | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_line_without_period | test_line_without_period | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_line_without_period_with_space | test_line_without_period_with_space | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_line_without_period_with_colon | test_line_without_period_with_colon | read_header_line(line, pattern, section_name) returns HeaderLine struct |
| test_line_without_period_with_decimal_value | test_line_without_period_with_decimal_value | read_header_line(line, pattern, section_name) returns HeaderLine struct |

Totals: 90 python tests, 90 rust tests, 90 passing, 0 ignored, 0 not ported.

### tests/test_write.py (35 tests) → tests/test_write.rs (33 tests)

| lasio test | Rust test | notes |
|---|---|---|
| test_write_sect_widths_12 | test_write_sect_widths_12 | capsys/sys.stdout replaced by an in-memory buffer; compared exactly to `test_write_sect_widths_12.txt` (CRLF normalised like Python text mode) |
| test_write_to_filename | test_write_to_filename | writes to a unique file in `std::env::temp_dir()` |
| test_write_sect_widths_12_curves | test_write_sect_widths_12_curves | |
| test_write_sect_widths_20_narrow | test_write_sect_widths_20_narrow | |
| test_write_sect_widths_20_wide | test_write_sect_widths_20_wide | |
| test_write_sample_empty_params | test_write_sample_empty_params | |
| test_df_curve_addition_on_export | test_df_curve_addition_on_export | pandas df replaced by `lasio_rs::DataFrame` (`df(false)`, `set_column`, `set_data_from_df`) |
| test_write_xlsx | not ported: Excel export (ExcelConverter/openpyxl) not in the port | |
| test_export_xlsx | not ported: `las.to_excel` (Excel) not in the port | |
| test_multi_curve_mnemonics_rewrite | test_multi_curve_mnemonics_rewrite | |
| test_multi_curve_missing_mnemonics_rewrite | test_multi_curve_missing_mnemonics_rewrite | |
| test_write_units | test_write_units | |
| test_to_csv_units_None | test_to_csv_units_None | `#[allow(non_snake_case)]` to keep the Python name; CSV written to temp dir |
| test_to_csv_units_line | test_to_csv_units_line | |
| test_to_csv_units_parentheses | test_to_csv_units_parentheses | |
| test_to_csv_units_brackets | test_to_csv_units_brackets | |
| test_to_csv_specify_mnemonics | test_to_csv_specify_mnemonics | `CsvHeader::Custom` |
| test_to_csv_specify_units | test_to_csv_specify_units | `CsvHeader::Custom` |
| test_rename_and_write_curve_mnemonic | test_rename_and_write_curve_mnemonic | debug `print` loop omitted |
| test_write_large_depths | test_write_large_depths | `data *= 10.5 + 0.1` → `CurveData::scaled`; exact equality after round-trip via temp file |
| test_write_single_step | test_write_single_step | |
| test_write_12_to_20_ver_in_mem_is_12 | test_write_12_to_20_ver_in_mem_is_12 | expected text shared with next test via a const (identical in lasio) |
| test_write_12_to_20_ver | test_write_12_to_20_ver | `VERS.value = 2` → `Value::Int(2)` |
| test_write_20_to_12_ver_in_mem_is_20 | test_write_20_to_12_ver_in_mem_is_20 | |
| test_write_empty_text_value | test_write_empty_text_value | temp-dir file |
| test_step_unchanged_by_write | test_step_unchanged_by_write | temp-dir file |
| test_step_unchanged_by_write_2 | test_step_unchanged_by_write_2 | `np.arange` reimplemented as `start + i*step`, n = ceil((stop-start)/step) |
| test_wrong_stop_value | test_wrong_stop_value | temp-dir file |
| test_write_empty_las | test_write_empty_las | |
| test_write_data_section_header_default | test_write_data_section_header_default | header/rows text shared via consts with the next two tests (identical in lasio) |
| test_write_data_section_header_with_curve_names | test_write_data_section_header_with_curve_names | |
| test_write_data_section_header_renamed_with_curve_names | test_write_data_section_header_renamed_with_curve_names | |
| test_data_section_format_default | test_data_section_format_default | `s.seek(1665)` → `&s[1665..]` (output is ASCII) |
| test_data_section_format_combined_parameters | test_data_section_format_combined_parameters | |
| test_write_changed_file | test_write_changed_file | `df.drop(last row)` → `DataFrame::filter_rows`; `np.allclose(new_df, las2.df(), equal_nan=True)` → `assert_allclose` per data column; pytest `tmp_path` → temp dir |

### tests/test_wrapped.py (3 tests) → tests/test_wrapped.rs (3 tests)

| lasio test | Rust test | notes |
|---|---|---|
| test_wrapped | test_wrapped | `isinstance(las, LASFile)` → successful read typed as `LasFile` |
| test_write_wrapped | test_write_wrapped | header text shared with next test via a helper (only the WRAP line differs) |
| test_write_unwrapped | test_write_unwrapped | |



Shared helper: `tests/misc1_jsonparse/mod.rs` (tiny `json.loads` stand-in parsing into `lasio_rs::json::Json`), used by test_json.rs and test_header_items.rs.

### test_api.py (13 tests) → tests/test_api.rs (13)

| lasio test | Rust test | notes |
|---|---|---|
| test_version | test_version | checks `VERSION` and `LASIO_VERSION` contain "." |
| test_keys_curve_mnemonics | test_keys_curve_mnemonics | |
| test_LASFile_getitem | test_LASFile_getitem | `#[allow(non_snake_case)]` |
| test_LASFile_getitem_int | test_LASFile_getitem_int | `las[1]` and `curve_data_at(1)` |
| test_LASFile_getitem_int_negative | test_LASFile_getitem_int_negative | `curve_data_at(-2)` |
| test_data_array_slice | test_data_array_slice | `las.data().column(1)` |
| test_curves_attribute | test_curves_attribute | isinstance → static type annotation |
| test_get_curves_method | test_get_curves_method | |
| test_missing_lasfile_mnemonic | test_missing_lasfile_mnemonic | `curve_data` → `LasError::Key` |
| test_append_curve_and_item | test_append_curve_and_item | |
| test_data_attr | test_data_attr | int data → `CurveData::Int` row-major |
| test_update_curve | test_update_curve | `lasio.examples.open` → local example file; `set_curve_data` |
| test_replace_curve | test_replace_curve | `CurveItem("NPHI","%","Porosity",data)` → 3rd positional is `value`, mirrored; `set_curve_item` |

### test_encoding.py (20 tests) → tests/test_encoding.rs (20)

| lasio test | Rust test | notes |
|---|---|---|
| test_encoding_attr | test_encoding_attr | `autodetect_encoding="chardet"` → `autodetect_encoding(true)` |
| test_utf8_chardet | test_utf8_chardet | |
| test_utf8wbom_chardet | test_utf8wbom_chardet | |
| test_utf16lebom_chardet | test_utf16lebom_chardet | |
| test_utf16le_specified_ok | test_utf16le_specified_ok | |
| test_utf16le_chardet | test_utf16le_chardet | |
| test_utf16bebom_chardet | test_utf16bebom_chardet | |
| test_iso88591_chardet | test_iso88591_chardet | |
| test_cp1252_chardet | test_cp1252_chardet | |
| test_pathlib_utf8_chardet | test_pathlib_utf8_chardet | non-pathlib variants pass a `String`, pathlib ones a `PathBuf` |
| test_pathlib_utf8wbom_chardet | test_pathlib_utf8wbom_chardet | |
| test_pathlib_utf16lebom_chardet | test_pathlib_utf16lebom_chardet | |
| test_pathlib_utf16le_specified_ok | test_pathlib_utf16le_specified_ok | |
| test_pathlib_utf16le_chardet | test_pathlib_utf16le_chardet | |
| test_pathlib_utf16bebom_chardet | test_pathlib_utf16bebom_chardet | |
| test_pathlib_iso88591_chardet | test_pathlib_iso88591_chardet | |
| test_pathlib_cp1252_chardet | test_pathlib_cp1252_chardet | |
| test_adhoc_test_encoding | test_adhoc_test_encoding | `encoding::adhoc_test_encoding(&bytes)` |
| test_open_with_codecs_no_autodetect | test_open_with_codecs_no_autodetect | `encoding::decode_file_bytes` with `autodetect_encoding: false` |
| test_open_with_codecs_no_autodetect_chars | test_open_with_codecs_no_autodetect_chars | `autodetect_encoding_chars: Some(0)` (= whole file) |

### test_enhancements.py (21 tests) → tests/test_enhancements.rs (21)

| lasio test | Rust test | notes |
|---|---|---|
| test_autodepthindex | test_autodepthindex | |
| test_autodepthindex_inconsistent | test_autodepthindex_inconsistent | `depth_m()` → `LasError::UnknownUnit` |
| test_autodepthindex_m | test_autodepthindex_m | exact float equality kept |
| test_autodepthindex_m_lower | test_autodepthindex_m_lower | |
| test_autodepthindex_f | test_autodepthindex_f | |
| test_autodepthindex_ft | test_autodepthindex_ft | |
| test_autodepthindex_feet | test_autodepthindex_feet | |
| test_autodepthindex_point_one_inch | test_autodepthindex_point_one_inch | |
| test_df_indexing | test_df_indexing | pandas `df()["GAMN"][9.05]` → `DataFrame::loc` |
| test_df_reverse | test_df_reverse | Python float `//` → `(a/b).floor()` |
| test_df_curve_names | test_df_curve_names | |
| test_non_standard_section | test_non_standard_section | `sections.keys()` → `section_names()` |
| test_non_standard_sections | test_non_standard_sections | |
| test_repr | test_repr | `pformat(h)` == `repr(h)` → `repr()` vs `Display`; also checks the literal repr |
| test_mnemonic_case_preserved | test_mnemonic_case_preserved | |
| test_mnemonic_case_upper | test_mnemonic_case_upper | |
| test_mnemonic_case_lower | test_mnemonic_case_lower | |
| test_duplicate_append_curve | test_duplicate_append_curve | |
| test_lasfile_setitem_data | test_lasfile_setitem_data | `set_curve_data` |
| test_lasfile_setitem_curveitem | test_lasfile_setitem_curveitem | `set_curve_item` |
| test_lasfile_setitem_curveitem_mnemonic_mismatch | test_lasfile_setitem_curveitem_mnemonic_mismatch | `LasError::Key` |

### test_examples.py (4 tests) → no Rust file (nothing portable)

| lasio test | Rust test | notes |
|---|---|---|
| test_local_path | — | not ported: `lasio.examples` module (installed example path) has no Rust equivalent |
| test_local | — | not ported: `lasio.examples.open_local_example` / private `_text` are Python-only |
| test_github | — | not ported: requires network access (GitHub download) |
| test_open | — | not ported: `lasio.examples.open` (local-or-GitHub fetch) is Python-only |

### test_header_items.py (5 tests) → tests/test_header_items.rs (4)

| lasio test | Rust test | notes |
|---|---|---|
| test_repr | test_repr | `repr()` vs `Display` |
| test_useful_mnemonic_setter_not_allowed | — | not ported: Rust API has no `useful_mnemonic` setter, so writing it is a compile-time impossibility (Python-only property behaviour) |
| test_mmenomic_names_behavior | test_mmenomic_names_behavior | partial: `h["mnemonic"] = "ZZZ"` (OrderedDict item assignment) has no Rust equivalent; remaining assertions + `set_mnemonic` ported |
| test_getitem | test_getitem | `h[key]` → `field(key)`; missing key → `LasError::Key` |
| test_header_json | test_header_json | parses `h.json()` with test parser; `h.json = …` raising is compile-time in Rust (no setter) |

### test_json.py (5 tests) → tests/test_json.rs (3)

| lasio test | Rust test | notes |
|---|---|---|
| test_json_encoder_direct | — | not ported: Python `json.dumps(las)` without encoder raising TypeError is Python-only |
| test_json_encoder_default | — | not ported: Python `json.dumps(..., default=lambda x: None)` behaviour is Python-only |
| test_json_encoder_cls_specify | test_json_encoder_cls_specify | `to_json()` |
| test_json_headers | test_json_headers | numeric comparisons via f64 (Python `2.0 == 2`) |
| test_json_null | test_json_null | `to_json_sorted()` compared byte-exactly with tests/examples/sample_null.json |



### test_null_policy.py (24 Python tests → 24 Rust tests in `tests/test_null_policy.rs`)

| lasio test | Rust test | notes |
|---|---|---|
| test_null_policy_NULL_default | test_null_policy_NULL_default | |
| test_null_policy_NULL_strict | test_null_policy_NULL_strict | |
| test_null_policy_NULL_none | test_null_policy_NULL_none | |
| test_null_policy_9999_none | test_null_policy_9999_none | |
| test_null_policy_9999_strict | test_null_policy_9999_strict | |
| test_null_policy_9999_common | test_null_policy_9999_common | |
| test_null_policy_9999_aggressive | test_null_policy_9999_aggressive | |
| test_null_policy_9999_all | test_null_policy_9999_all | |
| test_null_policy_custom_1_caught_9998 | test_null_policy_custom_1_caught_9998 | `Policy::Items([Number(9998), Key("NULL")])` |
| test_null_policy_custom_1_caught_NULL | test_null_policy_custom_1_caught_NULL | |
| test_null_policy_custom_2 | test_null_policy_custom_2 | |
| test_null_policy_ERR_strict | test_null_policy_ERR_strict | |
| test_null_policy_ERR_custom | test_null_policy_ERR_custom | regex item `("ERR", " NaN ")` |
| test_null_policy_text_all_subs_ERR | test_null_policy_text_all_subs_ERR | |
| test_null_policy_text_all_keeps_data | test_null_policy_text_all_keeps_data | |
| test_null_policy_text_all_subs_null | test_null_policy_text_all_subs_null | |
| test_null_policy_text_dashes_1 | test_null_policy_text_dashes_1 | |
| test_null_policy_text_dashes_2 | test_null_policy_text_dashes_2 | |
| test_null_policy_text_dashes_3 | test_null_policy_text_dashes_3 | |
| test_null_policy_runon_replaced_1 | test_null_policy_runon_replaced_1 | |
| test_null_policy_runon_replaced_2 | test_null_policy_runon_replaced_2 | |
| test_null_policy_runon_ok_1 | test_null_policy_runon_ok_1 | |
| test_null_policy_runon_ok_2 | test_null_policy_runon_ok_2 | |
| test_null_policy_small_non_zero_neg_nums | test_null_policy_small_non_zero_neg_nums | |

### test_open_file.py (5 Python tests → 5 Rust tests in `tests/test_open_file.rs`)

| lasio test | Rust test | notes |
|---|---|---|
| test_open_pathlib_object | test_open_pathlib_object | `PathBuf` stands in for `pathlib.Path`; `isinstance(LASFile)` is guaranteed by the type, so the test asserts curves were read |
| test_open_file_object | test_open_file_object | `LasFile::from_reader(File)` |
| test_open_filename | test_open_filename | `lasio_rs::read(&str)` |
| test_open_incorrect_filename | test_open_incorrect_filename | `OSError` → `LasError::Io` |
| test_open_string | test_open_string | `lasio_rs::read_str`; asserts 8 curves |

### test_sectionitems.py (22 Python tests → 22 Rust tests in `tests/test_sectionitems.rs`)

| lasio test | Rust test | notes |
|---|---|---|
| test_delete_curve | test_delete_curve | `del curves["DT"]` → `curves.remove("DT")` |
| test_delete_section_item_by_index | test_delete_section_item_by_index | `remove_at(1)` |
| test_delete_section_item_by_mnemonic | test_delete_section_item_by_mnemonic | |
| test_section_items_slice | test_section_items_slice | `slice(1..4)` |
| test_section_items_indices | test_section_items_indices | same as above in Rust (`[1:4]` and `slice(1,4)` both map to `slice(1..4)`) |
| test_append_curve_duplicate | test_append_curve_duplicate | |
| test_insert_curve_1 | test_insert_curve_1 | |
| test_insert_curve_2 | test_insert_curve_2 | |
| test_delete_curve_ix | test_delete_curve_ix | |
| test_delete_curve_mnemonic | test_delete_curve_mnemonic | |
| test_mnemonic_case_comparison_preserve_1 | test_mnemonic_case_comparison_preserve_1 | |
| test_mnemonic_case_comparison_preserve_2 | test_mnemonic_case_comparison_preserve_2 | |
| test_mnemonic_case_comparison_upper | test_mnemonic_case_comparison_upper | |
| test_mnemonic_case_comparison_lower | test_mnemonic_case_comparison_lower | `las.well.null` → `las.well["null"]` (case-insensitive lookup) |
| test_missing_sectionitems_mnemonic | test_missing_sectionitems_mnemonic | `KeyError` → `try_get` → `LasError::Key` |
| test_mnemonic_rename_1 | test_mnemonic_rename_1 | `at_mut(-1).set_mnemonic("")` |
| test_get_exists | test_get_exists | `get(m, default=str)` → `get_or_default` |
| test_get_missing_default_str | test_get_missing_default_str | |
| test_get_missing_default_int | test_get_missing_default_int | Rust takes the default as a string; passes `2.to_string()` (lasio does `str(default)`) |
| test_get_missing_default_item | test_get_missing_default_item | `get_or_item` |
| test_get_missing_curveitem | test_get_missing_curveitem | checks result is a `CurveItem` (by type) with 3 NaN values |
| test_get_missing_add | test_get_missing_add | `get_or_insert`; `isinstance(HeaderItem)` is guaranteed by the type |

### test_serialization.py (1 Python test → 0 Rust tests)

| lasio test | Rust test | notes |
|---|---|---|
| test_pickle_default_wb | not ported: Python `pickle` serialisation has no Rust equivalent (no assertions beyond pickle round-trip not raising) | |

### test_speed.py (0 Python tests → 0 Rust tests)

No `def test_` functions: the only benchmark (`test_read_v12_sample_big`) is commented out upstream, and `read_file` is a helper (not collected by pytest). No Rust file created.

### test_stack_curves.py (14 Python tests → 13 Rust tests in `tests/test_stack_curves.rs`)

| lasio test | Rust test | notes |
|---|---|---|
| test_stack_curves_with_stub | test_stack_curves_with_stub | Python's default `sort_curves=True` passed explicitly |
| test_stack_unordered_curves_with_stub | test_stack_unordered_curves_with_stub | |
| test_stack_unordered_natural_sorting_with_stub | test_stack_unordered_natural_sorting_with_stub | |
| test_stack_curves_with_list | test_stack_curves_with_list | |
| test_stack_curves_with_ndarray | test_stack_curves_with_ndarray | numpy string array → `Vec<String>` |
| test_stack_unordered_curves_with_list | test_stack_unordered_curves_with_list | |
| test_stack_unordered_natural_sorting_with_list | test_stack_unordered_natural_sorting_with_list | |
| test_stack_unordered_natural_no_sort_with_list | test_stack_unordered_natural_no_sort_with_list | |
| test_stack_empty_string | test_stack_empty_string | `ValueError` → `LasError::Value` |
| test_stack_empty_list | test_stack_empty_list | |
| test_stack_nothing | not ported: calling `stack_curves()` with no argument is a Python `TypeError`; in Rust it is a compile-time error | |
| test_stack_list_with_empty_element | test_stack_list_with_empty_element | |
| test_stack_mnemonic_not_in_LAS | test_stack_mnemonic_not_in_LAS | exact message checked |
| test_stack_mnemonics_in_list_not_in_LAS | test_stack_mnemonics_in_list_not_in_LAS | either order of names accepted, as upstream |

### test_version.py (3 Python tests → 0 Rust tests)

| lasio test | Rust test | notes |
|---|---|---|
| test_non_existent_vcs_tool | not ported: tests `lasio.las_version._get_vcs_version` (spawning a VCS command); no equivalent in the port (version is `env!("CARGO_PKG_VERSION")`) | |
| test_verify_default_vcs_tool | not ported: needs `git describe` / git tags and the `GITHUB_WORKFLOW` env var | |
| test_explicit_existent_vcs_tool | not ported: needs `git describe` / git tags | |

