//! Header values and curve data containers.
//!
//! lasio stores header values as Python objects (`str`, `numpy.int64`,
//! `numpy.float64` or `None`) and curve data as numpy arrays of either
//! `float64`, `int64` or unicode strings. [`Value`], [`DataValue`] and
//! [`CurveData`] model exactly those possibilities.

use std::fmt;

use crate::pyfmt::{float_repr, parse_float, parse_int};

/// The value of a header item (`HeaderItem.value` in lasio).
///
/// Values parsed from header sections are converted with lasio's rules:
/// integers become [`Value::Int`], other finite numbers [`Value::Float`],
/// and anything else stays a [`Value::Str`] (API/UWI are always strings in
/// the ~Well section).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    /// Python `None` (e.g. after `update_start_stop_step` on an empty file).
    #[default]
    None,
    /// An integer value.
    Int(i64),
    /// A floating-point value.
    Float(f64),
    /// A string value.
    Str(String),
}

impl Value {
    /// Python truthiness (`bool(value)`).
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::None => false,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
        }
    }

    /// Numeric value, if this is an `Int` or `Float`.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    /// String slice if this is a `Str`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// True if the value is numeric (`Int` or `Float`).
    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Float(_))
    }

    /// Python equality (`a == b`): numbers compare numerically, strings by
    /// content, `None` only equals `None`; mixed kinds are unequal.
    pub fn py_eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::None, Value::None) => true,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (a, b) if a.is_number() && b.is_number() => a.as_f64() == b.as_f64(),
            _ => false,
        }
    }
}

impl fmt::Display for Value {
    /// Python `str(value)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::None => write!(f, "None"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{}", float_repr(*x)),
            Value::Str(s) => write!(f, "{s}"),
        }
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(s)
    }
}
impl From<&String> for Value {
    fn from(s: &String) -> Self {
        Value::Str(s.clone())
    }
}
impl From<f64> for Value {
    fn from(x: f64) -> Self {
        Value::Float(x)
    }
}
impl From<i64> for Value {
    fn from(x: i64) -> Self {
        Value::Int(x)
    }
}
impl From<i32> for Value {
    fn from(x: i32) -> Self {
        Value::Int(x as i64)
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(x: Option<T>) -> Self {
        match x {
            Some(v) => v.into(),
            None => Value::None,
        }
    }
}

impl PartialEq<f64> for Value {
    fn eq(&self, other: &f64) -> bool {
        self.as_f64() == Some(*other)
    }
}
impl PartialEq<i64> for Value {
    fn eq(&self, other: &i64) -> bool {
        match self {
            Value::Int(i) => i == other,
            Value::Float(f) => *f == *other as f64,
            _ => false,
        }
    }
}
impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        matches!(self, Value::Str(s) if s == other)
    }
}
impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        matches!(self, Value::Str(s) if s == other)
    }
}

/// A single element of curve data.
#[derive(Debug, Clone, PartialEq)]
pub enum DataValue {
    /// A float element.
    Float(f64),
    /// An integer element.
    Int(i64),
    /// A string element.
    Str(String),
}

impl DataValue {
    /// Numeric value, if numeric.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            DataValue::Float(f) => Some(*f),
            DataValue::Int(i) => Some(*i as f64),
            DataValue::Str(_) => None,
        }
    }

    /// True if this is a float NaN.
    pub fn is_nan(&self) -> bool {
        matches!(self, DataValue::Float(f) if f.is_nan())
    }

    /// String content if this is a string element.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            DataValue::Str(s) => Some(s),
            _ => None,
        }
    }

    fn py_eq(&self, other: &DataValue) -> bool {
        match (self, other) {
            (DataValue::Str(a), DataValue::Str(b)) => a == b,
            (DataValue::Int(a), DataValue::Int(b)) => a == b,
            (DataValue::Str(_), _) | (_, DataValue::Str(_)) => false,
            (a, b) => a.as_f64() == b.as_f64(),
        }
    }
}

impl fmt::Display for DataValue {
    /// numpy `str(element)` (same as Python's `str()` for these types).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataValue::Float(x) => write!(f, "{}", float_repr(*x)),
            DataValue::Int(i) => write!(f, "{i}"),
            DataValue::Str(s) => write!(f, "{s}"),
        }
    }
}

impl PartialEq<f64> for DataValue {
    fn eq(&self, other: &f64) -> bool {
        self.as_f64() == Some(*other)
    }
}
impl PartialEq<&str> for DataValue {
    fn eq(&self, other: &&str) -> bool {
        matches!(self, DataValue::Str(s) if s == other)
    }
}

/// The kind of data held by a curve (numpy dtype equivalent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DType {
    /// `float64`
    Float,
    /// `int64`
    Int,
    /// unicode string
    Str,
}

/// The data of one curve (a 1-D numpy array in lasio).
#[derive(Debug, Clone, PartialEq)]
pub enum CurveData {
    /// `float64` data.
    Float(Vec<f64>),
    /// `int64` data.
    Int(Vec<i64>),
    /// String data.
    Str(Vec<String>),
}

impl Default for CurveData {
    fn default() -> Self {
        CurveData::Float(Vec::new())
    }
}

impl CurveData {
    /// Number of samples.
    pub fn len(&self) -> usize {
        match self {
            CurveData::Float(v) => v.len(),
            CurveData::Int(v) => v.len(),
            CurveData::Str(v) => v.len(),
        }
    }

    /// True if there are no samples.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The dtype of the data.
    pub fn dtype(&self) -> DType {
        match self {
            CurveData::Float(_) => DType::Float,
            CurveData::Int(_) => DType::Int,
            CurveData::Str(_) => DType::Str,
        }
    }

    /// Element `i` (supports Python-style negative indices).
    pub fn get(&self, i: isize) -> Option<DataValue> {
        let n = self.len() as isize;
        let idx = if i < 0 { n + i } else { i };
        if idx < 0 || idx >= n {
            return None;
        }
        let idx = idx as usize;
        Some(match self {
            CurveData::Float(v) => DataValue::Float(v[idx]),
            CurveData::Int(v) => DataValue::Int(v[idx]),
            CurveData::Str(v) => DataValue::Str(v[idx].clone()),
        })
    }

    /// Borrow the data as floats if the dtype is `Float`.
    pub fn as_f64_slice(&self) -> Option<&[f64]> {
        match self {
            CurveData::Float(v) => Some(v),
            _ => None,
        }
    }

    /// Convert to floats (`astype(float64)`): ints are widened and strings
    /// parsed with Python `float()` rules. `None` if any string fails.
    pub fn to_f64_vec(&self) -> Option<Vec<f64>> {
        match self {
            CurveData::Float(v) => Some(v.clone()),
            CurveData::Int(v) => Some(v.iter().map(|x| *x as f64).collect()),
            CurveData::Str(v) => v.iter().map(|s| parse_float(s)).collect(),
        }
    }

    /// Convert to strings (`astype(str)`), using Python `str()` formatting.
    pub fn to_string_vec(&self) -> Vec<String> {
        match self {
            CurveData::Float(v) => v.iter().map(|x| float_repr(*x)).collect(),
            CurveData::Int(v) => v.iter().map(|x| x.to_string()).collect(),
            CurveData::Str(v) => v.clone(),
        }
    }

    /// Convert to integers (`astype(int64)`): floats are truncated, strings
    /// parsed with Python `int()`. `None` if any string fails.
    pub fn to_i64_vec(&self) -> Option<Vec<i64>> {
        match self {
            CurveData::Float(v) => Some(
                v.iter()
                    .map(|x| if x.is_finite() { *x as i64 } else { i64::MIN })
                    .collect(),
            ),
            CurveData::Int(v) => Some(v.clone()),
            CurveData::Str(v) => v.iter().map(|s| parse_int(s)).collect(),
        }
    }

    /// All elements as [`DataValue`]s.
    pub fn values(&self) -> Vec<DataValue> {
        (0..self.len() as isize)
            .map(|i| self.get(i).expect("in range"))
            .collect()
    }

    /// A float array of `n` NaNs (`np.empty(n) * np.nan`).
    pub fn nan(n: usize) -> CurveData {
        CurveData::Float(vec![f64::NAN; n])
    }

    /// Element-wise equality like `numpy.array_equal` (NaN != NaN).
    pub fn array_equal(&self, other: &CurveData) -> bool {
        if self.len() != other.len() {
            return false;
        }
        match (self, other) {
            (CurveData::Float(a), CurveData::Float(b)) => a.iter().zip(b).all(|(x, y)| x == y),
            _ => self
                .values()
                .iter()
                .zip(other.values().iter())
                .all(|(a, b)| a.py_eq(b)),
        }
    }

    /// Multiply numeric data by a scalar, returning float data.
    pub fn scaled(&self, factor: f64) -> Option<CurveData> {
        self.to_f64_vec()
            .map(|v| CurveData::Float(v.into_iter().map(|x| x * factor).collect()))
    }
}

impl From<Vec<f64>> for CurveData {
    fn from(v: Vec<f64>) -> Self {
        CurveData::Float(v)
    }
}
impl From<&[f64]> for CurveData {
    fn from(v: &[f64]) -> Self {
        CurveData::Float(v.to_vec())
    }
}
impl<const N: usize> From<[f64; N]> for CurveData {
    fn from(v: [f64; N]) -> Self {
        CurveData::Float(v.to_vec())
    }
}
impl From<Vec<i64>> for CurveData {
    fn from(v: Vec<i64>) -> Self {
        CurveData::Int(v)
    }
}
impl From<Vec<i32>> for CurveData {
    fn from(v: Vec<i32>) -> Self {
        CurveData::Int(v.into_iter().map(|x| x as i64).collect())
    }
}
impl<const N: usize> From<[i64; N]> for CurveData {
    fn from(v: [i64; N]) -> Self {
        CurveData::Int(v.to_vec())
    }
}
impl From<Vec<String>> for CurveData {
    fn from(v: Vec<String>) -> Self {
        CurveData::Str(v)
    }
}
impl From<Vec<&str>> for CurveData {
    fn from(v: Vec<&str>) -> Self {
        CurveData::Str(v.into_iter().map(String::from).collect())
    }
}

impl PartialEq<[f64]> for CurveData {
    fn eq(&self, other: &[f64]) -> bool {
        match self {
            CurveData::Float(v) => v.as_slice() == other,
            CurveData::Int(v) => {
                v.len() == other.len() && v.iter().zip(other).all(|(a, b)| *a as f64 == *b)
            }
            CurveData::Str(_) => false,
        }
    }
}
impl<const N: usize> PartialEq<[f64; N]> for CurveData {
    fn eq(&self, other: &[f64; N]) -> bool {
        self == &other[..]
    }
}
impl<const N: usize> PartialEq<[&str; N]> for CurveData {
    fn eq(&self, other: &[&str; N]) -> bool {
        match self {
            CurveData::Str(v) => v.len() == N && v.iter().zip(other).all(|(a, b)| a == b),
            _ => false,
        }
    }
}

/// A 2-D data array (`LASFile.data` in lasio), stored row-major.
///
/// Like `numpy.vstack`, mixing curve dtypes promotes the whole array:
/// int + float gives float, and any string curve makes every element a
/// string (floats rendered with Python `str()`).
#[derive(Debug, Clone, PartialEq)]
pub struct DataArray {
    /// Number of rows (samples).
    pub nrows: usize,
    /// Number of columns (curves).
    pub ncols: usize,
    /// Row-major elements.
    pub values: CurveData,
}

impl DataArray {
    /// Number of elements.
    pub fn size(&self) -> usize {
        self.nrows * self.ncols
    }

    /// `(nrows, ncols)`.
    pub fn shape(&self) -> (usize, usize) {
        (self.nrows, self.ncols)
    }

    /// Element at `(row, col)`.
    pub fn get(&self, row: usize, col: usize) -> Option<DataValue> {
        if row >= self.nrows || col >= self.ncols {
            return None;
        }
        self.values.get((row * self.ncols + col) as isize)
    }

    /// One row as data values.
    pub fn row(&self, row: usize) -> Vec<DataValue> {
        (0..self.ncols).filter_map(|c| self.get(row, c)).collect()
    }

    /// One column as curve data.
    pub fn column(&self, col: usize) -> CurveData {
        let idx = |r: usize| r * self.ncols + col;
        match &self.values {
            CurveData::Float(v) => CurveData::Float((0..self.nrows).map(|r| v[idx(r)]).collect()),
            CurveData::Int(v) => CurveData::Int((0..self.nrows).map(|r| v[idx(r)]).collect()),
            CurveData::Str(v) => {
                CurveData::Str((0..self.nrows).map(|r| v[idx(r)].clone()).collect())
            }
        }
    }

    /// The array as rows of floats (strings parsed with Python `float()`).
    pub fn to_f64_rows(&self) -> Option<Vec<Vec<f64>>> {
        let flat = self.values.to_f64_vec()?;
        Some(
            (0..self.nrows)
                .map(|r| flat[r * self.ncols..(r + 1) * self.ncols].to_vec())
                .collect(),
        )
    }

    /// Stack columns like `np.vstack(columns).T`.
    pub fn from_columns(columns: &[&CurveData]) -> Option<DataArray> {
        let ncols = columns.len();
        if ncols == 0 {
            return None;
        }
        let nrows = columns[0].len();
        if columns.iter().any(|c| c.len() != nrows) {
            return None;
        }
        let any_str = columns.iter().any(|c| c.dtype() == DType::Str);
        let all_int = columns.iter().all(|c| c.dtype() == DType::Int);
        let values = if any_str {
            let cols: Vec<Vec<String>> = columns.iter().map(|c| c.to_string_vec()).collect();
            let mut out = Vec::with_capacity(nrows * ncols);
            for r in 0..nrows {
                for col in &cols {
                    out.push(col[r].clone());
                }
            }
            CurveData::Str(out)
        } else if all_int {
            let cols: Vec<Vec<i64>> = columns
                .iter()
                .map(|c| c.to_i64_vec().expect("int"))
                .collect();
            let mut out = Vec::with_capacity(nrows * ncols);
            for r in 0..nrows {
                for col in &cols {
                    out.push(col[r]);
                }
            }
            CurveData::Int(out)
        } else {
            let cols: Vec<Vec<f64>> = columns
                .iter()
                .map(|c| c.to_f64_vec().expect("numeric"))
                .collect();
            let mut out = Vec::with_capacity(nrows * ncols);
            for r in 0..nrows {
                for col in &cols {
                    out.push(col[r]);
                }
            }
            CurveData::Float(out)
        };
        Some(DataArray {
            nrows,
            ncols,
            values,
        })
    }
}
