//! Excel export (`lasio.excel.ExcelConverter`), behind the `excel` cargo
//! feature (uses `rust_xlsxwriter`).
//!
//! The workbook has the same layout as lasio's:
//!
//! * sheet **Header**: row 1 is `Section, Mnemonic, Unit, Value, Description`;
//!   then one row per item of `~Version`, `~Well`, `~Parameter` and `~Curves`
//!   (in that order) with the section name (`"~Version"`, …), mnemonic, unit,
//!   value and description;
//! * sheet **Curves**: curve mnemonics on row 1, each curve's data in its own
//!   column below; NaN is written as an empty cell.
//!
//! Numbers are written as numeric cells and text as strings, as openpyxl does
//! for lasio's header values. `None`/empty values leave the cell empty.

use std::path::Path;

use rust_xlsxwriter::{Workbook, Worksheet, XlsxError};

use crate::error::{LasError, Result};
use crate::las::LasFile;
use crate::value::{CurveData, Value};

fn xerr(e: XlsxError) -> LasError {
    LasError::Value(format!("Excel export failed: {e}"))
}

fn write_value(sh: &mut Worksheet, row: u32, col: u16, v: &Value) -> Result<()> {
    match v {
        Value::None => {}
        Value::Int(i) => {
            // Excel numbers are doubles; keep integers exact where possible.
            sh.write_number(row, col, *i as f64).map_err(xerr)?;
        }
        Value::Float(f) if f.is_finite() => {
            sh.write_number(row, col, *f).map_err(xerr)?;
        }
        Value::Float(_) => {}
        Value::Str(s) => write_str(sh, row, col, s)?,
    }
    Ok(())
}

fn write_str(sh: &mut Worksheet, row: u32, col: u16, s: &str) -> Result<()> {
    if !s.is_empty() {
        sh.write_string(row, col, s).map_err(xerr)?;
    }
    Ok(())
}

impl LasFile {
    /// Build lasio's two-sheet Excel workbook (`ExcelConverter.generate_workbook`).
    pub fn to_excel_workbook(&self) -> Result<Workbook> {
        let mut wb = Workbook::new();
        let header = wb.add_worksheet();
        header.set_name("Header").map_err(xerr)?;
        for (c, title) in ["Section", "Mnemonic", "Unit", "Value", "Description"]
            .iter()
            .enumerate()
        {
            write_str(header, 0, c as u16, title)?;
        }
        let mut n: u32 = 1;
        let mut row = |sh: &mut Worksheet,
                       sect: &str,
                       mnemonic: &str,
                       unit: &str,
                       value: &Value,
                       descr: &str|
         -> Result<()> {
            write_str(sh, n, 0, sect)?;
            write_str(sh, n, 1, mnemonic)?;
            write_str(sh, n, 2, unit)?;
            write_value(sh, n, 3, value)?;
            write_str(sh, n, 4, descr)?;
            n += 1;
            Ok(())
        };
        for (name, sect) in [
            ("~Version", &self.version),
            ("~Well", &self.well),
            ("~Parameter", &self.params),
        ] {
            for item in sect.iter() {
                row(
                    header,
                    name,
                    item.mnemonic(),
                    &item.unit,
                    &item.value,
                    &item.descr,
                )?;
            }
        }
        for item in self.curves.iter() {
            row(
                header,
                "~Curves",
                item.mnemonic(),
                &item.unit,
                &item.value,
                &item.descr,
            )?;
        }

        let curves = wb.add_worksheet();
        curves.set_name("Curves").map_err(xerr)?;
        for (i, curve) in self.curves.iter().enumerate() {
            let col = u16::try_from(i)
                .map_err(|_| LasError::Value("too many curves for an Excel sheet".into()))?;
            write_str(curves, 0, col, curve.mnemonic())?;
            match &curve.data {
                CurveData::Float(v) => {
                    for (j, x) in v.iter().enumerate() {
                        if !x.is_nan() {
                            curves.write_number(j as u32 + 1, col, *x).map_err(xerr)?;
                        }
                    }
                }
                CurveData::Int(v) => {
                    for (j, x) in v.iter().enumerate() {
                        curves
                            .write_number(j as u32 + 1, col, *x as f64)
                            .map_err(xerr)?;
                    }
                }
                CurveData::Str(v) => {
                    for (j, s) in v.iter().enumerate() {
                        write_str(curves, j as u32 + 1, col, s)?;
                    }
                }
            }
        }
        Ok(wb)
    }

    /// Export to an `.xlsx` file (`las.to_excel(filename)`). Like lasio the
    /// name must end in `.xlsx` (case-insensitive); an existing file is
    /// overwritten.
    pub fn to_excel<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let is_xlsx = path
            .as_ref()
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".xlsx");
        if !is_xlsx {
            return Err(LasError::Value(
                "the Excel file name must end in .xlsx".into(),
            ));
        }
        let mut wb = self.to_excel_workbook()?;
        wb.save(path.as_ref()).map_err(xerr)
    }

    /// Export to an in-memory `.xlsx` file.
    pub fn to_excel_bytes(&self) -> Result<Vec<u8>> {
        let mut wb = self.to_excel_workbook()?;
        wb.save_to_buffer().map_err(xerr)
    }
}
