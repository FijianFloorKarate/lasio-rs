//! `lasio_rs._lasio_rs`: the native half of the `lasio_rs` Python package.
//!
//! The pure-Python layer (`lasio_rs/*.py`) mirrors lasio's object model
//! (`LASFile`, `SectionItems`, `HeaderItem`, `CurveItem`) so that object
//! identity, mutation and exception semantics are exactly lasio's. The work
//! that dominates run time is done here, by the `lasio-rs` crate:
//!
//! * [`read_las`] decodes and parses a LAS file (header sections, the data
//!   section with lasio's numpy/normal engines, read/null policies, index
//!   unit detection) and returns plain Python values plus numpy arrays.
//! * [`format_header`] lays out the ~V/~W/~C/~P/~O sections exactly like
//!   `lasio.writer.write` from already-stringified item fields.
//! * [`format_data_float`], [`format_data_int`] and [`format_data_str`]
//!   produce the ~ASCII data lines (printf-style formatting, NULL
//!   substitution, padding).

use std::collections::HashMap;

use lasio_rs::defaults::{self, Order};
use lasio_rs::pyfmt::{ljust_with, percent_format, py_len, FmtArg};
use lasio_rs::{
    CurveData, CurveItem, DType, DTypes, EncodingErrors, Engine, HeaderItem, LasError, LasFile,
    MnemonicCase, Policy, PolicyItem, ReadOptions, Section, SectionItems, Value,
};
use numpy::{IntoPyArray, PyReadonlyArray2};
use pyo3::exceptions::{
    PyIndexError, PyKeyError, PyOSError, PyTypeError, PyUnicodeError, PyValueError,
};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString, PyTuple};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

fn lasio_exception(py: Python<'_>, name: &str, msg: String) -> PyErr {
    let cls = py
        .import("lasio_rs.exceptions")
        .and_then(|m| m.getattr(name));
    match cls {
        Ok(cls) => match cls.call1((msg.clone(),)) {
            Ok(inst) => PyErr::from_value(inst),
            Err(e) => e,
        },
        Err(_) => PyValueError::new_err(msg),
    }
}

/// Map a lasio-rs error to the Python exception lasio raises in the same
/// situation.
fn to_pyerr(py: Python<'_>, e: LasError) -> PyErr {
    match e {
        LasError::Io(err) => match err.kind() {
            std::io::ErrorKind::NotFound => {
                pyo3::exceptions::PyFileNotFoundError::new_err(err.to_string())
            }
            std::io::ErrorKind::PermissionDenied => {
                pyo3::exceptions::PyPermissionError::new_err(err.to_string())
            }
            _ => PyOSError::new_err(err.to_string()),
        },
        LasError::Header(m) => lasio_exception(py, "LASHeaderError", m),
        // lasio's normal data engine is a generator that is consumed outside
        // the try/except converting errors to LASDataError, so a ~A section
        // that cannot be reshaped surfaces as the plain ValueError.
        LasError::Data(m) => PyValueError::new_err(m),
        LasError::UnknownUnit(m) => lasio_exception(py, "LASUnknownUnitError", m),
        LasError::Key(m) => PyKeyError::new_err(m),
        LasError::Value(m) => PyValueError::new_err(m),
        LasError::Type(m) => PyTypeError::new_err(m),
        LasError::Index(m) => PyIndexError::new_err(m),
        LasError::Encoding(m) => PyUnicodeError::new_err(m),
        LasError::NotLas(m) => PyOSError::new_err(m),
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

fn extract_policy(obj: &Bound<'_, PyAny>) -> PyResult<Policy> {
    if let Ok(s) = obj.cast::<PyString>() {
        return Ok(Policy::Named(s.to_str()?.to_string()));
    }
    if obj.is_none() {
        return Ok(Policy::none());
    }
    let mut items = Vec::new();
    for item in obj.try_iter()? {
        let item = item?;
        if let Ok(s) = item.cast::<PyString>() {
            items.push(PolicyItem::Key(s.to_str()?.to_string()));
        } else if let Ok(t) = item.cast::<PyTuple>() {
            if t.len() != 2 {
                return Err(PyValueError::new_err(
                    "regex substitutions must be (pattern, replacement) pairs",
                ));
            }
            let pat: String = t.get_item(0)?.extract()?;
            let rep: String = t.get_item(1)?.extract()?;
            items.push(PolicyItem::Regex(pat, python_repl_to_rust(&rep)));
        } else {
            let x: f64 = item.extract()?;
            items.push(PolicyItem::Number(x));
        }
    }
    Ok(Policy::Items(items))
}

/// Translate a Python `re.sub` replacement (`\1`, `\g<1>`) into the
/// `regex` crate's syntax (`${1}`); literal `$` is escaped.
fn python_repl_to_rust(rep: &str) -> String {
    let chars: Vec<char> = rep.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            if n.is_ascii_digit() {
                let mut j = i + 1;
                let mut num = String::new();
                while j < chars.len() && chars[j].is_ascii_digit() && num.len() < 2 {
                    num.push(chars[j]);
                    j += 1;
                }
                out.push_str(&format!("${{{num}}}"));
                i = j;
                continue;
            }
            if n == 'g' && i + 2 < chars.len() && chars[i + 2] == '<' {
                if let Some(end) = chars[i + 3..].iter().position(|&ch| ch == '>') {
                    let name: String = chars[i + 3..i + 3 + end].iter().collect();
                    out.push_str(&format!("${{{name}}}"));
                    i = i + 4 + end;
                    continue;
                }
            }
            match n {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            i += 2;
            continue;
        }
        if c == '$' {
            out.push_str("$$");
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

fn dtype_code(code: &str) -> PyResult<DType> {
    match code {
        "float" => Ok(DType::Float),
        "int" => Ok(DType::Int),
        "str" => Ok(DType::Str),
        other => Err(PyValueError::new_err(format!(
            "lasio_rs only supports the dtypes float, int and str (got {other})"
        ))),
    }
}

/// `dtypes` arrives normalised by the Python layer: `"auto"`, `False`, a
/// list of `"float"/"int"/"str"` codes or a dict of mnemonic -> code.
fn extract_dtypes(obj: &Bound<'_, PyAny>) -> PyResult<DTypes> {
    if let Ok(s) = obj.cast::<PyString>() {
        let s = s.to_str()?;
        return if s == "auto" {
            Ok(DTypes::Auto)
        } else {
            Err(PyValueError::new_err(format!("unsupported dtypes {s:?}")))
        };
    }
    if let Ok(b) = obj.extract::<bool>() {
        if !b {
            return Ok(DTypes::NoConversion);
        }
    }
    if let Ok(d) = obj.cast::<PyDict>() {
        let mut map = HashMap::new();
        for (k, v) in d.iter() {
            let k: String = k.extract()?;
            let v: String = v.extract()?;
            map.insert(k, dtype_code(&v)?);
        }
        return Ok(DTypes::Map(map));
    }
    let mut list = Vec::new();
    for item in obj.try_iter()? {
        let code: String = item?.extract()?;
        list.push(dtype_code(&code)?);
    }
    Ok(DTypes::List(list))
}

fn value_to_py(py: Python<'_>, v: &Value) -> PyResult<Py<PyAny>> {
    Ok(match v {
        Value::None => py.None(),
        Value::Int(i) => i.into_pyobject(py)?.into_any().unbind(),
        Value::Float(f) => f.into_pyobject(py)?.into_any().unbind(),
        Value::Str(s) => s.into_pyobject(py)?.into_any().unbind(),
    })
}

fn header_section_to_py(py: Python<'_>, s: &SectionItems<HeaderItem>) -> PyResult<Py<PyAny>> {
    let items = PyList::empty(py);
    for it in s.iter() {
        items.append((
            it.original_mnemonic(),
            it.mnemonic(),
            it.unit.as_str(),
            value_to_py(py, &it.value)?,
            it.descr.as_str(),
        ))?;
    }
    Ok(("header", s.mnemonic_transforms, items)
        .into_pyobject(py)?
        .into_any()
        .unbind())
}

/// numpy's string dtype width for the string curves of a data section read
/// by lasio's normal engine: `np.array` over the mixed float/str tokens of
/// the whole section gives `<U{max(32 if any float, max len(str))}`.
fn string_width(curves: &SectionItems<CurveItem>) -> usize {
    let mut width = 0usize;
    let mut any_number = false;
    for c in curves.iter() {
        match &c.data {
            CurveData::Str(v) => {
                for s in v {
                    if lasio_rs::pyfmt::parse_float(s).is_some() {
                        any_number = true;
                    } else {
                        width = width.max(py_len(s));
                    }
                }
            }
            CurveData::Float(v) => any_number |= !v.is_empty(),
            CurveData::Int(v) => any_number |= !v.is_empty(),
        }
    }
    if any_number {
        width = width.max(32);
    }
    width.max(1)
}

fn curve_data_to_py(py: Python<'_>, data: CurveData) -> PyResult<Py<PyAny>> {
    Ok(match data {
        CurveData::Float(v) => v.into_pyarray(py).into_any().unbind(),
        CurveData::Int(v) => v.into_pyarray(py).into_any().unbind(),
        CurveData::Str(v) => PyList::new(py, v)?.into_any().unbind(),
    })
}

fn curves_section_to_py(py: Python<'_>, s: SectionItems<CurveItem>) -> PyResult<Py<PyAny>> {
    let width = string_width(&s);
    let transforms = s.mnemonic_transforms;
    let items = PyList::empty(py);
    for it in s.into_vec() {
        let orig = it.original_mnemonic().to_string();
        let session = it.mnemonic().to_string();
        let value = value_to_py(py, &it.value)?;
        let data = curve_data_to_py(py, it.data)?;
        items.append((orig, session, it.unit, value, it.descr, data))?;
    }
    Ok(("curves", transforms, items, width)
        .into_pyobject(py)?
        .into_any()
        .unbind())
}

/// True if `a` is the untouched default section `b` (NaN equals NaN; the
/// value kind must match). Used to tell the Python layer which sections
/// were absent from the file, so it can give them lasio's default
/// (Python-typed) items.
fn is_default_section(a: &SectionItems<HeaderItem>, b: &SectionItems<HeaderItem>) -> bool {
    if a.len() != b.len() || a.mnemonic_transforms != b.mnemonic_transforms {
        return false;
    }
    a.iter().zip(b.iter()).all(|(x, y)| {
        x.original_mnemonic() == y.original_mnemonic()
            && x.mnemonic() == y.mnemonic()
            && x.unit == y.unit
            && x.descr == y.descr
            && std::mem::discriminant(&x.value) == std::mem::discriminant(&y.value)
            && x.value.to_string() == y.value.to_string()
    })
}

/// lasio parses a LAS 3.0 `~Log_Definition` section with its "metadata"
/// parser, so `las.curves` then holds `HeaderItem`s (with a `.data`
/// attribute) rather than `CurveItem`s. lasio-rs always builds curve items;
/// work out from the section titles whether lasio would have header items.
fn curves_are_header_items(text: &str, las: &LasFile) -> bool {
    let v3 = las
        .version
        .get("VERS")
        .and_then(|i| i.value.as_f64())
        .map(|v| v == 3.0)
        .unwrap_or(false);
    if !v3 {
        return false;
    }
    let lines = lasio_rs::reader::split_lines(text);
    let mut result = false;
    for pos in lasio_rs::reader::find_sections(&lines) {
        let title = &pos.title;
        if lasio_rs::reader::determine_section_type(title)
            != lasio_rs::reader::SectionType::HeaderItems
        {
            continue;
        }
        let second = title.chars().nth(1);
        if (second == Some('C') && !title.contains('_')) || title.contains("~Log_Definition") {
            let upper = title.to_uppercase();
            result = ["_DATA", "_PARAMETER", "_DEFINITION"]
                .iter()
                .any(|s| upper.contains(s));
        }
    }
    result
}

fn las_to_py(py: Python<'_>, las: LasFile, curves_as_header: bool) -> PyResult<Py<PyDict>> {
    let out = PyDict::new(py);
    out.set_item("curves_are_header_items", curves_as_header)?;
    out.set_item(
        "version_is_default",
        is_default_section(&las.version, &defaults::default_version_section()),
    )?;
    out.set_item(
        "well_is_default",
        is_default_section(&las.well, &defaults::default_well_section()),
    )?;
    out.set_item("index_unit", las.index_unit.clone())?;
    out.set_item("encoding", las.encoding.clone())?;

    let LasFile {
        version,
        well,
        curves,
        params,
        other,
        extra_sections,
        ..
    } = las;
    let sections = PyList::empty(py);
    sections.append(("Version", header_section_to_py(py, &version)?))?;
    sections.append(("Well", header_section_to_py(py, &well)?))?;
    sections.append(("Curves", curves_section_to_py(py, curves)?))?;
    sections.append(("Parameter", header_section_to_py(py, &params)?))?;
    sections.append(("Other", ("text", other)))?;
    for (name, section) in extra_sections {
        let payload = match section {
            Section::Header(h) => header_section_to_py(py, &h)?,
            Section::Curves(c) => curves_section_to_py(py, c)?,
            Section::Text(t) => ("text", t).into_pyobject(py)?.into_any().unbind(),
        };
        sections.append((name, payload))?;
    }
    out.set_item("sections", sections)?;
    Ok(out.unbind())
}

/// Parse LAS content (`bytes` are decoded like a file read from disk, `str`
/// is used as-is) and return its sections as plain Python objects.
#[pyfunction]
#[pyo3(signature = (
    source,
    *,
    ignore_header_errors = false,
    ignore_comments = vec!["#".to_string()],
    ignore_data_comments = "#".to_string(),
    mnemonic_case = "upper",
    ignore_data = false,
    engine = "numpy",
    use_normal_engine_for_wrapped = true,
    read_policy = None,
    null_policy = None,
    accept_regexp_sub_recommendations = true,
    index_unit = None,
    dtypes = None,
    encoding = None,
    encoding_errors = "replace",
    autodetect_encoding = true,
    autodetect_encoding_chars = Some(4000),
))]
#[allow(clippy::too_many_arguments)]
fn read_las(
    py: Python<'_>,
    source: &Bound<'_, PyAny>,
    ignore_header_errors: bool,
    ignore_comments: Vec<String>,
    ignore_data_comments: String,
    mnemonic_case: &str,
    ignore_data: bool,
    engine: &str,
    use_normal_engine_for_wrapped: bool,
    read_policy: Option<&Bound<'_, PyAny>>,
    null_policy: Option<&Bound<'_, PyAny>>,
    accept_regexp_sub_recommendations: bool,
    index_unit: Option<String>,
    dtypes: Option<&Bound<'_, PyAny>>,
    encoding: Option<String>,
    encoding_errors: &str,
    autodetect_encoding: bool,
    autodetect_encoding_chars: Option<usize>,
) -> PyResult<Py<PyDict>> {
    let defaults = ReadOptions::default();
    let opts = ReadOptions {
        ignore_header_errors,
        ignore_comments,
        ignore_data_comments,
        mnemonic_case: match mnemonic_case {
            "upper" => MnemonicCase::Upper,
            "lower" => MnemonicCase::Lower,
            "preserve" => MnemonicCase::Preserve,
            other => {
                return Err(PyValueError::new_err(format!(
                    "mnemonic_case must be upper, lower or preserve, not {other:?}"
                )))
            }
        },
        ignore_data,
        engine: if engine == "normal" {
            Engine::Normal
        } else {
            Engine::Numpy
        },
        use_normal_engine_for_wrapped,
        read_policy: match read_policy {
            Some(p) => extract_policy(p)?,
            None => defaults.read_policy.clone(),
        },
        null_policy: match null_policy {
            Some(p) => extract_policy(p)?,
            None => defaults.null_policy.clone(),
        },
        accept_regexp_sub_recommendations,
        index_unit,
        dtypes: match dtypes {
            Some(d) => extract_dtypes(d)?,
            None => DTypes::Auto,
        },
        encoding,
        encoding_errors: match encoding_errors {
            "strict" => EncodingErrors::Strict,
            "ignore" => EncodingErrors::Ignore,
            _ => EncodingErrors::Replace,
        },
        autodetect_encoding,
        autodetect_encoding_chars,
    };

    let result = if let Ok(b) = source.cast::<PyBytes>() {
        let bytes: &[u8] = b.as_bytes();
        py.detach(|| {
            LasFile::from_bytes(bytes, &opts).map(|las| {
                // (Approximate for non-UTF-8 bytes; the Python layer decodes
                // files itself and passes str.)
                let flag = curves_are_header_items(&String::from_utf8_lossy(bytes), &las);
                (las, flag)
            })
        })
    } else if let Ok(s) = source.cast::<PyString>() {
        let text: &str = s.to_str()?;
        py.detach(|| {
            LasFile::from_text(text, &opts).map(|las| {
                let flag = curves_are_header_items(text, &las);
                (las, flag)
            })
        })
    } else {
        return Err(PyTypeError::new_err("source must be str or bytes"));
    };
    let (las, curves_as_header) = result.map_err(|e| to_pyerr(py, e))?;
    las_to_py(py, las, curves_as_header)
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// One header item with every field already converted with `str()`:
/// `(original_mnemonic, session_mnemonic, unit, value_for_width, value,
/// descr)`. lasio computes the section widths *before* it standardizes the
/// ~W/~P values in place, so the value used for the width can differ from
/// the value written on the line.
type ItemStrings = (String, String, String, String, String, String);

fn order_lookup(version: f64, section: &str) -> PyResult<impl Fn(&str) -> Order> {
    let (default, exceptions) = defaults::section_orders(version, section)
        .ok_or_else(|| PyKeyError::new_err(section.to_string()))?;
    let map: HashMap<&'static str, Order> = exceptions.into_iter().collect();
    Ok(move |m: &str| map.get(m).copied().unwrap_or(default))
}

fn format_section(lines: &mut Vec<String>, items: &[ItemStrings], order: &dyn Fn(&str) -> Order) {
    // lasio.writer.get_section_widths: the width uses the order of the
    // *session* mnemonic, the line layout the order of the original one.
    let (left, middle) = if items.is_empty() {
        (10, 40)
    } else {
        let left = items.iter().map(|i| py_len(&i.0)).max().unwrap_or(0);
        let middle = items
            .iter()
            .map(|i| {
                let rhs = match order(&i.1) {
                    Order::ValueDescr => &i.3,
                    Order::DescrValue => &i.5,
                };
                py_len(&i.2) + 1 + py_len(rhs)
            })
            .max()
            .unwrap_or(0);
        (left, middle)
    };
    for (orig, _session, unit, _width_value, value, descr) in items {
        let (mid, last) = match order(orig) {
            Order::DescrValue => (descr, value),
            Order::ValueDescr => (value, descr),
        };
        let pad = middle.saturating_sub(py_len(unit) + py_len(mid));
        let mut line = ljust_with(orig, left, ' ');
        line.push('.');
        line.push_str(unit);
        line.extend(std::iter::repeat_n(' ', pad));
        line.push_str(mid);
        line.push_str(" : ");
        line.push_str(last);
        lines.push(line);
    }
}

/// Header part of `lasio.writer.write`: the ~Version, ~Well, ~Curve
/// Information, ~Params and ~Other sections, joined with `\n` and followed
/// by a final `\n`.
#[pyfunction]
#[pyo3(signature = (version, version_items, well_items, curve_items, param_items, other_lines, header_width = 60))]
fn format_header(
    version: f64,
    version_items: Vec<ItemStrings>,
    well_items: Vec<ItemStrings>,
    curve_items: Vec<ItemStrings>,
    param_items: Vec<ItemStrings>,
    other_lines: Vec<String>,
    header_width: usize,
) -> PyResult<String> {
    let mut lines: Vec<String> = Vec::new();
    let sections: [(&str, &str, &[ItemStrings]); 4] = [
        ("~Version ", "Version", &version_items),
        ("~Well ", "Well", &well_items),
        ("~Curve Information ", "Curves", &curve_items),
        ("~Params ", "Parameter", &param_items),
    ];
    for (title, name, items) in sections {
        lines.push(ljust_with(title, header_width, '-'));
        let order = order_lookup(version, name)?;
        format_section(&mut lines, items, &order);
    }
    lines.push(ljust_with("~Other ", header_width, '-'));
    lines.extend(other_lines);
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

struct DataLayout<'a> {
    fmts: &'a [String],
    len_numeric_field: i64,
    lhs_spacer: &'a str,
    spacer: &'a str,
}

impl DataLayout<'_> {
    fn push_field(&self, row: &mut String, j: usize, value: &str) {
        row.push_str(if j == 0 { self.lhs_spacer } else { self.spacer });
        if self.len_numeric_field != -1 {
            let w = self.len_numeric_field.max(0) as usize;
            let n = py_len(value);
            row.extend(std::iter::repeat_n(' ', w.saturating_sub(n)));
        }
        row.push_str(value);
    }
}

/// Assemble rows: either one string of `\n`-terminated lines, or (for
/// wrapped output, which the Python layer wraps with `textwrap`) a list of
/// row strings.
fn finish_rows(py: Python<'_>, rows: Vec<String>, as_list: bool) -> PyResult<Py<PyAny>> {
    if as_list {
        return Ok(PyList::new(py, rows)?.into_any().unbind());
    }
    let total: usize = rows.iter().map(|r| r.len() + 1).sum();
    let mut out = String::with_capacity(total);
    for r in rows {
        out.push_str(&r);
        out.push('\n');
    }
    Ok(PyString::new(py, &out).into_any().unbind())
}

fn fmt_err(py: Python<'_>, e: LasError) -> PyErr {
    match e {
        LasError::Value(m) | LasError::Type(m) => {
            PyValueError::new_err(format!("unsupported format: {m}"))
        }
        other => to_pyerr(py, other),
    }
}

/// Data lines for a float64 2-D array (`las.data`); NaN is written as
/// `null` (`str(las.well["NULL"].value)`). If `null` is `None` and a NaN
/// is met, `KeyError(null_error)` is raised as lasio would.
#[pyfunction]
#[pyo3(signature = (data, fmts, len_numeric_field, lhs_spacer, spacer, null, null_error, as_list))]
#[allow(clippy::too_many_arguments)]
fn format_data_float(
    py: Python<'_>,
    data: PyReadonlyArray2<'_, f64>,
    fmts: Vec<String>,
    len_numeric_field: i64,
    lhs_spacer: &str,
    spacer: &str,
    null: Option<String>,
    null_error: String,
    as_list: bool,
) -> PyResult<Py<PyAny>> {
    let arr = data.as_array();
    let (nrows, ncols) = arr.dim();
    if fmts.len() < ncols {
        return Err(PyValueError::new_err("one format per column is required"));
    }
    let layout = DataLayout {
        fmts: &fmts,
        len_numeric_field,
        lhs_spacer,
        spacer,
    };
    let result: Result<Vec<String>, PyErr> = py
        .detach(|| {
            let mut rows = Vec::with_capacity(nrows);
            for i in 0..nrows {
                let mut row = String::with_capacity(ncols * 12);
                for j in 0..ncols {
                    let x = arr[(i, j)];
                    if x.is_nan() {
                        match &null {
                            Some(s) => layout.push_field(&mut row, j, s),
                            None => return Err(Err(null_error.clone())),
                        }
                    } else {
                        let v = percent_format(&layout.fmts[j], FmtArg::Float(x)).map_err(Ok)?;
                        layout.push_field(&mut row, j, &v);
                    }
                }
                rows.push(row);
            }
            Ok(rows)
        })
        .map_err(|e: Result<LasError, String>| match e {
            Ok(le) => fmt_err(py, le),
            Err(msg) => PyKeyError::new_err(msg),
        });
    finish_rows(py, result?, as_list)
}

/// Data lines for an int64 2-D array.
#[pyfunction]
#[pyo3(signature = (data, fmts, len_numeric_field, lhs_spacer, spacer, as_list))]
fn format_data_int(
    py: Python<'_>,
    data: PyReadonlyArray2<'_, i64>,
    fmts: Vec<String>,
    len_numeric_field: i64,
    lhs_spacer: &str,
    spacer: &str,
    as_list: bool,
) -> PyResult<Py<PyAny>> {
    let arr = data.as_array();
    let (nrows, ncols) = arr.dim();
    if fmts.len() < ncols {
        return Err(PyValueError::new_err("one format per column is required"));
    }
    let layout = DataLayout {
        fmts: &fmts,
        len_numeric_field,
        lhs_spacer,
        spacer,
    };
    let rows = py
        .detach(|| -> Result<Vec<String>, LasError> {
            let mut rows = Vec::with_capacity(nrows);
            for i in 0..nrows {
                let mut row = String::with_capacity(ncols * 12);
                for j in 0..ncols {
                    let v = percent_format(&layout.fmts[j], FmtArg::Int(arr[(i, j)]))?;
                    layout.push_field(&mut row, j, &v);
                }
                rows.push(row);
            }
            Ok(rows)
        })
        .map_err(|e| fmt_err(py, e))?;
    finish_rows(py, rows, as_list)
}

/// Data lines from already-formatted values (string arrays, object arrays
/// formatted in Python): only padding and spacing are applied.
#[pyfunction]
#[pyo3(signature = (rows, len_numeric_field, lhs_spacer, spacer, as_list))]
fn format_data_str(
    py: Python<'_>,
    rows: Vec<Vec<String>>,
    len_numeric_field: i64,
    lhs_spacer: &str,
    spacer: &str,
    as_list: bool,
) -> PyResult<Py<PyAny>> {
    let layout = DataLayout {
        fmts: &[],
        len_numeric_field,
        lhs_spacer,
        spacer,
    };
    let out: Vec<String> = rows
        .iter()
        .map(|r| {
            let mut row = String::new();
            for (j, v) in r.iter().enumerate() {
                layout.push_field(&mut row, j, v);
            }
            row
        })
        .collect();
    finish_rows(py, out, as_list)
}

/// `fmt % value` with lasio-rs's printf implementation (used by tests).
#[pyfunction]
fn percent_format_float(py: Python<'_>, fmt: &str, value: f64) -> PyResult<String> {
    percent_format(fmt, FmtArg::Float(value)).map_err(|e| fmt_err(py, e))
}

#[pymodule]
fn _lasio_rs(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__rust_version__", lasio_rs::VERSION)?;
    m.add("LASIO_VERSION", lasio_rs::LASIO_VERSION)?;
    m.add_function(wrap_pyfunction!(read_las, m)?)?;
    m.add_function(wrap_pyfunction!(format_header, m)?)?;
    m.add_function(wrap_pyfunction!(format_data_float, m)?)?;
    m.add_function(wrap_pyfunction!(format_data_int, m)?)?;
    m.add_function(wrap_pyfunction!(format_data_str, m)?)?;
    m.add_function(wrap_pyfunction!(percent_format_float, m)?)?;
    Ok(())
}
