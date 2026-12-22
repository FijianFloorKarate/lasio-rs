//! LAS writer (`lasio.writer`). Produces output byte-identical to lasio for
//! the same inputs (LAS 1.2 and 2.0 layout; like lasio there is no LAS 3.0
//! writer — a 3.0 file is written with its VERS value but 2.0-style sections).

use std::collections::HashMap;
use std::io::Write;

use crate::defaults::{self, Order};
use crate::error::{LasError, Result};
use crate::items::{HeaderItem, SectionItem, SectionItems};
use crate::las::LasFile;
use crate::pyfmt::{ljust_with, percent_format, py_len, rjust, wrap_text, FmtArg};
use crate::value::{DataValue, Value};

/// Options for [`LasFile::write`] (the keyword arguments of
/// `lasio.writer.write`).
#[derive(Debug, Clone, PartialEq)]
pub struct WriteOptions {
    /// Output version: `Some(1.2)`, `Some(2.0)`, or `None` to use the file's
    /// VERS value.
    pub version: Option<f64>,
    /// `Some(true)`/`Some(false)` force wrapping on/off and replace the WRAP
    /// item. `None` keeps the WRAP item but — exactly like lasio — does
    /// **not** wrap the data (lasio's `las.version["WRAP"] == "YES"` check
    /// always evaluates false). It still requires a WRAP item to exist.
    pub wrap: Option<bool>,
    /// STRT to use when the header needs updating (default: from the index).
    pub strt: Option<Value>,
    /// STOP to use when the header needs updating.
    pub stop: Option<Value>,
    /// STEP to use when the header needs updating.
    pub step: Option<Value>,
    /// printf-style format for numeric data (default `"%.5f"`).
    pub fmt: String,
    /// Per-column formats overriding `fmt`.
    pub column_fmt: HashMap<usize, String>,
    /// Width of each numeric field. `None` computes it from `fmt`; `Some(-1)`
    /// disables padding.
    pub len_numeric_field: Option<i64>,
    /// String before the first column (default `" "`).
    pub lhs_spacer: String,
    /// String between columns (default `" "`).
    pub spacer: String,
    /// Line width for wrapped data (default 79).
    pub data_width: usize,
    /// Width of the `~Section ----` title lines (default 60).
    pub header_width: usize,
    /// Data section title (default `"~ASCII"`).
    pub data_section_header: String,
    /// Put the curve mnemonics on the data section title line.
    pub mnemonics_header: bool,
    /// Line ending written for every `\n` (default `"\n"`). Python's
    /// `las.write()` uses text mode, so on Windows lasio writes `os.linesep`
    /// (`"\r\n"`); use `.newline("\r\n")` to get that.
    pub newline: String,
}

impl Default for WriteOptions {
    fn default() -> Self {
        WriteOptions {
            version: None,
            wrap: None,
            strt: None,
            stop: None,
            step: None,
            fmt: "%.5f".to_string(),
            column_fmt: HashMap::new(),
            len_numeric_field: None,
            lhs_spacer: " ".to_string(),
            spacer: " ".to_string(),
            data_width: 79,
            header_width: 60,
            data_section_header: "~ASCII".to_string(),
            mnemonics_header: false,
            newline: "\n".to_string(),
        }
    }
}

impl WriteOptions {
    /// Default options.
    pub fn new() -> Self {
        Self::default()
    }
    /// Set the output version (1.2 or 2.0).
    pub fn version(mut self, v: f64) -> Self {
        self.version = Some(v);
        self
    }
    /// Force wrapping on or off.
    pub fn wrap(mut self, w: bool) -> Self {
        self.wrap = Some(w);
        self
    }
    /// Set the numeric format.
    pub fn fmt(mut self, f: impl Into<String>) -> Self {
        self.fmt = f.into();
        self
    }
    /// Set a per-column numeric format.
    pub fn column_fmt(mut self, col: usize, f: impl Into<String>) -> Self {
        self.column_fmt.insert(col, f.into());
        self
    }
    /// Set the numeric field width (-1 for no padding).
    pub fn len_numeric_field(mut self, n: i64) -> Self {
        self.len_numeric_field = Some(n);
        self
    }
    /// Set the left-hand spacer.
    pub fn lhs_spacer(mut self, s: impl Into<String>) -> Self {
        self.lhs_spacer = s.into();
        self
    }
    /// Set the column spacer.
    pub fn spacer(mut self, s: impl Into<String>) -> Self {
        self.spacer = s.into();
        self
    }
    /// Set the data section title.
    pub fn data_section_header(mut self, s: impl Into<String>) -> Self {
        self.data_section_header = s.into();
        self
    }
    /// Include mnemonics on the data section title line.
    pub fn mnemonics_header(mut self, b: bool) -> Self {
        self.mnemonics_header = b;
        self
    }
    /// Set the line ending (e.g. `"\r\n"` for CRLF). Default `"\n"`.
    pub fn newline(mut self, s: impl Into<String>) -> Self {
        self.newline = s.into();
        self
    }
    /// Use CRLF (`"\r\n"`) line endings.
    pub fn crlf(self) -> Self {
        self.newline("\r\n")
    }
}

/// `standardize_value`: write `0` instead of an empty value for items with a
/// unit, and `""` instead of `None`.
pub fn standardize_value(value: &Value, unit: &str) -> Value {
    let mut v = value.clone();
    let falsy_non_zero = matches!(v, Value::None) || matches!(&v, Value::Str(s) if s.is_empty());
    if !unit.is_empty() && falsy_non_zero {
        v = Value::Int(0);
    }
    if v == Value::None {
        v = Value::Str(String::new());
    }
    v
}

fn order_func(version: f64, section: &str) -> Result<impl Fn(&str) -> Order> {
    let (default, exceptions) = defaults::section_orders(version, section)
        .ok_or_else(|| LasError::Key(format!("no order definition for {section}")))?;
    let map: HashMap<String, Order> = exceptions
        .into_iter()
        .map(|(m, o)| (m.to_string(), o))
        .collect();
    Ok(move |m: &str| map.get(m).copied().unwrap_or(default))
}

struct Widths {
    left: usize,
    middle: usize,
}

fn section_widths<T: SectionItem>(items: &[T], order: &dyn Fn(&str) -> Order) -> Widths {
    if items.is_empty() {
        return Widths {
            left: 10,
            middle: 40,
        };
    }
    let left = items
        .iter()
        .map(|i| py_len(i.original_mnemonic()))
        .max()
        .unwrap_or(0);
    let middle = items
        .iter()
        .map(|i| {
            let rhs = match order(i.mnemonic()) {
                Order::ValueDescr => i.value().to_string(),
                Order::DescrValue => i.descr().to_string(),
            };
            py_len(i.unit()) + 1 + py_len(&rhs)
        })
        .max()
        .unwrap_or(0);
    Widths { left, middle }
}

fn format_item(
    original_mnemonic: &str,
    unit: &str,
    value: &Value,
    descr: &str,
    order: Order,
    w: &Widths,
) -> String {
    let (middle_rhs, last) = match order {
        Order::DescrValue => (descr.to_string(), value.to_string()),
        Order::ValueDescr => (value.to_string(), descr.to_string()),
    };
    let pad = w.middle.saturating_sub(py_len(unit) + py_len(&middle_rhs));
    format!(
        "{}.{}{}{} : {}",
        ljust_with(original_mnemonic, w.left, ' '),
        unit,
        " ".repeat(pad),
        middle_rhs,
        last
    )
}

fn header_line(title: &str, width: usize) -> String {
    ljust_with(title, width, '-')
}

/// Write `las` to `out` (`lasio.writer.write`).
///
/// With a non-default [`WriteOptions::newline`] every `\n` of the output is
/// translated to that string, as Python's text-mode file objects do.
pub fn write<W: Write>(las: &mut LasFile, out: &mut W, opts: &WriteOptions) -> Result<()> {
    if opts.newline == "\n" {
        return write_lf(las, out, opts);
    }
    let mut buf: Vec<u8> = Vec::new();
    write_lf(las, &mut buf, opts)?;
    let text = String::from_utf8(buf).map_err(|e| LasError::Encoding(e.to_string()))?;
    out.write_all(text.replace('\n', &opts.newline).as_bytes())?;
    Ok(())
}

fn write_lf<W: Write>(las: &mut LasFile, out: &mut W, opts: &WriteOptions) -> Result<()> {
    // Wrap handling (see WriteOptions::wrap for the lasio quirk).
    let wrap = match opts.wrap {
        None => {
            las.version.try_get("WRAP")?;
            false
        }
        Some(true) => {
            las.version.set_item(
                "WRAP",
                HeaderItem::new("WRAP", "", "YES", "Multiple lines per depth step"),
            );
            true
        }
        Some(false) => {
            las.version.set_item(
                "WRAP",
                HeaderItem::new("WRAP", "", "NO", "One line per depth step"),
            );
            false
        }
    };

    let mut version_section: SectionItems<HeaderItem> = las.version.clone();

    let version: Value = match opts.version {
        Some(v) => {
            if v != 1.2 && v != 2.0 {
                return Err(LasError::Value(format!(
                    "can only write LAS version 1.2 or 2.0, not {v}"
                )));
            }
            Value::Float(v)
        }
        None => las.version.try_get("VERS")?.value.clone(),
    };
    if version == 1.2 {
        version_section.set_item(
            "VERS",
            HeaderItem::new("VERS", "", 1.2, "CWLS LOG ASCII STANDARD - VERSION 1.2"),
        );
    } else if version == 2.0 {
        version_section.set_item(
            "VERS",
            HeaderItem::new("VERS", "", 2.0, "CWLS log ASCII Standard -VERSION 2.0"),
        );
    }
    let vkey = defaults::version_key(&version)
        .ok_or_else(|| LasError::Key(format!("LAS version {version:?} is not supported")))?;

    // Decide whether STRT/STOP/STEP need updating.
    let (index_changed, stop_is_different) = match &las.index_initial {
        Some(initial) => {
            let changed = match las.curves.at(0) {
                Some(c) => !initial.array_equal(&c.data),
                None => true,
            };
            let stop = &las.well.try_get("STOP")?.value;
            let different = match initial.get(-1) {
                Some(DataValue::Float(f)) => !(*stop == f),
                Some(DataValue::Int(i)) => !(*stop == i),
                Some(DataValue::Str(s)) => *stop != Value::Str(s),
                // lasio raises IndexError here (empty index); treat as changed.
                None => true,
            };
            (changed, different)
        }
        None => (true, false),
    };
    if index_changed || stop_is_different {
        las.update_start_stop_step(
            opts.strt.clone(),
            opts.stop.clone(),
            opts.step.clone(),
            "%.5f",
        )?;
    }
    las.update_units_from_index_curve()?;

    let mut lines: Vec<String> = Vec::new();

    // ~Version
    lines.push(header_line("~Version ", opts.header_width));
    let of = order_func(vkey, "Version")?;
    let w = section_widths(version_section.values(), &of);
    for item in version_section.iter() {
        let order = of(item.original_mnemonic());
        lines.push(format_item(
            item.original_mnemonic(),
            &item.unit,
            &item.value,
            &item.descr,
            order,
            &w,
        ));
    }

    // ~Well
    lines.push(header_line("~Well ", opts.header_width));
    let of = order_func(vkey, "Well")?;
    let w = section_widths(las.well.values(), &of);
    for item in las.well.iter_mut() {
        item.value = standardize_value(&item.value, &item.unit);
        let order = of(item.original_mnemonic());
        lines.push(format_item(
            item.original_mnemonic(),
            &item.unit,
            &item.value,
            &item.descr,
            order,
            &w,
        ));
    }

    // ~Curves
    lines.push(header_line("~Curve Information ", opts.header_width));
    let of = order_func(vkey, "Curves")?;
    let w = section_widths(las.curves.values(), &of);
    for item in las.curves.iter() {
        let order = of(item.original_mnemonic());
        lines.push(format_item(
            item.original_mnemonic(),
            &item.unit,
            &item.value,
            &item.descr,
            order,
            &w,
        ));
    }

    // ~Params
    lines.push(header_line("~Params ", opts.header_width));
    let of = order_func(vkey, "Parameter")?;
    let w = section_widths(las.params.values(), &of);
    for item in las.params.iter_mut() {
        item.value = standardize_value(&item.value, &item.unit);
        let order = of(item.original_mnemonic());
        lines.push(format_item(
            item.original_mnemonic(),
            &item.unit,
            &item.value,
            &item.descr,
            order,
            &w,
        ));
    }

    // ~Other
    lines.push(header_line("~Other ", opts.header_width));
    lines.extend(las.other.lines().map(String::from));

    out.write_all(lines.join("\n").as_bytes())?;
    out.write_all(b"\n")?;

    // Data
    let data = las.data().ok();
    let (nrows, ncols) = data.as_ref().map(|d| d.shape()).unwrap_or((0, 0));

    let len_numeric_field: i64 = match opts.len_numeric_field {
        Some(n) => n,
        None => {
            let mut n: i64 = 10;
            let test = percent_format(&opts.fmt, FmtArg::Float(std::f64::consts::PI))?;
            while py_len(&test) as i64 > n - 1 {
                n += 1;
            }
            n
        }
    };

    let null_str = || -> Result<String> { Ok(las.well.try_get("NULL")?.value.to_string()) };
    let format_value = |v: &DataValue, fmt: &str, spacing: &str| -> Result<String> {
        let value = match v {
            DataValue::Float(f) if f.is_nan() => null_str()?,
            DataValue::Float(f) => percent_format(fmt, FmtArg::Float(*f))?,
            DataValue::Int(i) => percent_format(fmt, FmtArg::Int(*i))?,
            DataValue::Str(s) => s.clone(),
        };
        let result = if len_numeric_field != -1 {
            rjust(&value, len_numeric_field.max(0) as usize)
        } else {
            value
        };
        Ok(format!("{spacing}{result}"))
    };
    let col_fmt = |j: usize| -> &str {
        opts.column_fmt
            .get(&j)
            .map(|s| s.as_str())
            .unwrap_or(opts.fmt.as_str())
    };
    let left_spacing = |j: usize| -> &str {
        if j == 0 {
            opts.lhs_spacer.as_str()
        } else {
            opts.spacer.as_str()
        }
    };

    if opts.mnemonics_header {
        let mut header_col_widths = Vec::new();
        for j in 0..ncols {
            let v = data
                .as_ref()
                .and_then(|d| d.get(0, j))
                .ok_or_else(|| LasError::Index("index 0 is out of bounds for axis 0".into()))?;
            header_col_widths.push(py_len(&format_value(&v, col_fmt(j), left_spacing(j))?));
        }
        let mut header_values: Vec<String> = Vec::new();
        for (j, curve) in las.curves.iter().enumerate() {
            let col_width = *header_col_widths
                .get(j)
                .ok_or_else(|| LasError::Index("list index out of range".into()))?;
            let m = curve.mnemonic();
            let width = if py_len(m) > col_width.saturating_sub(1) {
                py_len(m) + 1
            } else {
                col_width
            };
            header_values.push(rjust(m, width));
        }
        let section_header = format!("{} ", opts.data_section_header);
        if !header_values.is_empty() {
            let mut hv = header_values[0].clone();
            for k in 0..py_len(&section_header) {
                if k < py_len(&hv) && hv.starts_with(' ') {
                    hv.remove(0);
                }
            }
            header_values[0] = hv;
        }
        out.write_all(format!("{}{}\n", section_header, header_values.concat()).as_bytes())?;
    } else {
        out.write_all(
            format!(
                "{}\n",
                ljust_with(
                    &format!("{} ", opts.data_section_header),
                    opts.header_width,
                    '-'
                )
            )
            .as_bytes(),
        )?;
    }

    if let Some(d) = &data {
        for i in 0..nrows {
            let mut depth_slice = String::new();
            for j in 0..ncols {
                let v = d.get(i, j).expect("in range");
                depth_slice.push_str(&format_value(&v, col_fmt(j), left_spacing(j))?);
            }
            let out_lines = if wrap {
                wrap_text(&depth_slice, opts.data_width)
            } else {
                vec![depth_slice]
            };
            for line in out_lines {
                out.write_all(line.as_bytes())?;
                out.write_all(b"\n")?;
            }
        }
    }
    Ok(())
}
