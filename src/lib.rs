//! # lasio-rs
//!
//! A Rust port of [lasio](https://github.com/kinverarity1/lasio) (v0.34) by
//! Kent Inverarity and contributors: read and write **Log ASCII Standard**
//! (LAS 1.2, 2.0 and — for reading — 3.0) well-log files.
//!
//! (Not to be confused with the LiDAR point-cloud format, which is also
//! called "LAS"; reading one of those returns [`LasError::NotLas`].)
//!
//! ```no_run
//! use lasio_rs::{LasFile, WriteOptions};
//!
//! let mut las = LasFile::read("tests/examples/sample.las")?;
//! println!("{}", las.well["WELL"].value);
//! for curve in las.curves.iter() {
//!     println!("{} [{}] {} samples", curve.mnemonic(), curve.unit, curve.data.len());
//! }
//! let dt = &las["DT"];
//! println!("first DT value: {:?}", dt.get(0));
//! let out = las.write_string(&WriteOptions::new().version(2.0))?;
//! # Ok::<(), lasio_rs::LasError>(())
//! ```
//!
//! The behaviour (header parsing, NULL/read policies, duplicate-mnemonic
//! suffixes, writer layout) follows lasio closely; see the README for a
//! feature-parity table and the documented differences.

#![warn(missing_docs)]

pub mod dataframe;
pub mod defaults;
pub mod encoding;
pub mod error;
#[cfg(feature = "excel")]
pub mod excel;
pub mod items;
pub mod json;
pub mod las;
pub mod pyfmt;
pub mod reader;
pub mod value;
pub mod writer;

pub use dataframe::DataFrame;
pub use encoding::EncodingErrors;
pub use error::{LasError, Result};
pub use items::{CurveItem, HeaderItem, SectionItem, SectionItems};
pub use las::{
    CsvHeader, CsvOptions, CurveUpdate, Engine, LasFile, ReadOptions, Section, SectionRef,
    StackSpec, UnitsLoc,
};
pub use reader::{DTypes, MnemonicCase, Policy, PolicyItem};
pub use value::{CurveData, DType, DataArray, DataValue, Value};
pub use writer::WriteOptions;

/// The version of lasio this crate is a port of.
pub const LASIO_VERSION: &str = "0.34";

/// This crate's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Read a LAS file from a URL (`lasio.read("http://...")`). Requires the
/// `url` cargo feature.
#[cfg(feature = "url")]
pub fn read_url(url: &str) -> Result<LasFile> {
    LasFile::read_url(url)
}

/// Read a LAS file from disk with default options (`lasio.read(path)`).
pub fn read<P: AsRef<std::path::Path>>(path: P) -> Result<LasFile> {
    LasFile::read(path)
}

/// Read a LAS file from disk with options (`lasio.read(path, **kwargs)`).
pub fn read_with<P: AsRef<std::path::Path>>(path: P, opts: &ReadOptions) -> Result<LasFile> {
    LasFile::read_with(path, opts)
}

/// Read LAS content held in a string (`lasio.read(string)`).
pub fn read_str(text: &str) -> Result<LasFile> {
    LasFile::from_text(text, &ReadOptions::default())
}
