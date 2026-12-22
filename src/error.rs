//! Error type for lasio-rs.
//!
//! lasio raises a mix of its own exceptions (`LASHeaderError`, `LASDataError`,
//! `LASUnknownUnitError`) and built-in Python exceptions (`KeyError`,
//! `ValueError`, `TypeError`, `OSError`). Each of those has a corresponding
//! variant here so that ported tests can check for the same failure class.

use std::fmt;

/// All errors produced by lasio-rs.
#[derive(Debug)]
pub enum LasError {
    /// I/O error while reading or writing (Python `OSError`/`IOError`).
    Io(std::io::Error),
    /// A header line could not be parsed (lasio `LASHeaderError`).
    Header(String),
    /// The data section could not be parsed (lasio `LASDataError`, and the
    /// `ValueError` lasio raises when the ~A data cannot be reshaped).
    Data(String),
    /// The unit of the depth index is unknown (lasio `LASUnknownUnitError`).
    UnknownUnit(String),
    /// A mnemonic/section/key was not found (Python `KeyError`).
    Key(String),
    /// An invalid value or argument (Python `ValueError`/`AssertionError`).
    Value(String),
    /// A value had the wrong type for the operation (Python `TypeError`).
    Type(String),
    /// An index was out of range (Python `IndexError`).
    Index(String),
    /// A character-encoding problem.
    Encoding(String),
    /// The file is a LiDAR "LASF" point-cloud file, not a Log ASCII Standard file.
    NotLas(String),
}

impl fmt::Display for LasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LasError::Io(e) => write!(f, "I/O error: {e}"),
            LasError::Header(m) => write!(f, "LAS header error: {m}"),
            LasError::Data(m) => write!(f, "LAS data error: {m}"),
            LasError::UnknownUnit(m) => write!(f, "unknown unit: {m}"),
            LasError::Key(m) => write!(f, "key error: {m}"),
            LasError::Value(m) => write!(f, "value error: {m}"),
            LasError::Type(m) => write!(f, "type error: {m}"),
            LasError::Index(m) => write!(f, "index error: {m}"),
            LasError::Encoding(m) => write!(f, "encoding error: {m}"),
            LasError::NotLas(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for LasError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LasError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for LasError {
    fn from(e: std::io::Error) -> Self {
        LasError::Io(e)
    }
}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, LasError>;
