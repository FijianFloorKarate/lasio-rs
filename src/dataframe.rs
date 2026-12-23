//! A minimal, dependency-free stand-in for the pandas `DataFrame` returned by
//! `LASFile.df()`: an index (the first curve) plus named columns.

use crate::value::{CurveData, DataValue};

/// Tabular view of LAS data, indexed by the first curve.
#[derive(Debug, Clone, PartialEq)]
pub struct DataFrame {
    /// Name of the index (the first curve's mnemonic).
    pub index_name: String,
    /// Index values.
    pub index: CurveData,
    /// Column names.
    pub columns: Vec<String>,
    /// Column data, parallel to `columns`.
    pub data: Vec<CurveData>,
}

impl DataFrame {
    /// Number of rows.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// True if there are no rows.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Column by name (`df["GAMN"]`).
    pub fn column(&self, name: &str) -> Option<&CurveData> {
        self.columns
            .iter()
            .position(|c| c == name)
            .map(|i| &self.data[i])
    }

    /// Label-based look-up (`df[column][label]`): the value in `column` at
    /// the first row whose index equals `label`.
    pub fn loc(&self, column: &str, label: f64) -> Option<DataValue> {
        let col = self.column(column)?;
        let row = (0..self.index.len() as isize)
            .find(|&r| self.index.get(r).and_then(|v| v.as_f64()) == Some(label))?;
        col.get(row)
    }

    /// Label-based look-up with a string index label.
    pub fn loc_str(&self, column: &str, label: &str) -> Option<DataValue> {
        let col = self.column(column)?;
        let row = (0..self.index.len() as isize)
            .find(|&r| self.index.get(r).as_ref().and_then(|v| v.as_str()) == Some(label))?;
        col.get(row)
    }

    /// Add (or replace) a column (`df["NEW"] = values`).
    pub fn set_column(&mut self, name: &str, data: impl Into<CurveData>) {
        let data = data.into();
        match self.columns.iter().position(|c| c == name) {
            Some(i) => self.data[i] = data,
            None => {
                self.columns.push(name.to_string());
                self.data.push(data);
            }
        }
    }

    /// A copy keeping only the rows for which `keep(row_index)` is true
    /// (e.g. `df.drop([df.index[-1]])`).
    pub fn filter_rows(&self, keep: impl Fn(usize) -> bool) -> DataFrame {
        let filter = |d: &CurveData| -> CurveData {
            let idx: Vec<usize> = (0..d.len()).filter(|i| keep(*i)).collect();
            match d {
                CurveData::Float(v) => CurveData::Float(idx.iter().map(|i| v[*i]).collect()),
                CurveData::Int(v) => CurveData::Int(idx.iter().map(|i| v[*i]).collect()),
                CurveData::Str(v) => CurveData::Str(idx.iter().map(|i| v[*i].clone()).collect()),
            }
        };
        DataFrame {
            index_name: self.index_name.clone(),
            index: filter(&self.index),
            columns: self.columns.clone(),
            data: self.data.iter().map(filter).collect(),
        }
    }

    /// Rows of floats: index followed by columns (`df.reset_index().values`).
    /// `None` if any value is non-numeric.
    pub fn to_f64_rows(&self) -> Option<Vec<Vec<f64>>> {
        let mut cols = vec![self.index.to_f64_vec()?];
        for d in &self.data {
            cols.push(d.to_f64_vec()?);
        }
        Some(
            (0..self.len())
                .map(|r| cols.iter().map(|c| c[r]).collect())
                .collect(),
        )
    }
}

#[cfg(feature = "polars")]
mod polars_impl {
    use super::DataFrame;
    use crate::error::{LasError, Result};
    use crate::value::CurveData;
    use polars::prelude::{Column, NamedFrom, PlSmallStr, Series};

    fn series(name: &str, data: &CurveData) -> Series {
        match data {
            CurveData::Float(v) => Series::new(PlSmallStr::from_str(name), v.as_slice()),
            CurveData::Int(v) => Series::new(PlSmallStr::from_str(name), v.as_slice()),
            CurveData::Str(v) => Series::new(PlSmallStr::from_str(name), v.as_slice()),
        }
    }

    impl DataFrame {
        /// Convert to a polars `DataFrame` (needs the `polars` cargo feature).
        ///
        /// polars has no row index, so the index (the first curve) becomes
        /// the first column, named [`DataFrame::index_name`]. Float NaN is
        /// kept as NaN (as in pandas); integer and string columns keep their
        /// types. A column that has the same name as the index is an error.
        pub fn to_polars(&self) -> Result<polars::prelude::DataFrame> {
            let mut cols: Vec<Column> = Vec::with_capacity(self.columns.len() + 1);
            cols.push(series(&self.index_name, &self.index).into());
            for (name, data) in self.columns.iter().zip(&self.data) {
                cols.push(series(name, data).into());
            }
            polars::prelude::DataFrame::new(self.len(), cols)
                .map_err(|e| LasError::Value(format!("polars conversion failed: {e}")))
        }
    }
}
