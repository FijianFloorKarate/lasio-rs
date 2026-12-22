//! Shared helpers for the ported lasio test-suite.
#![allow(dead_code)]

use std::path::PathBuf;

use lasio_rs::{LasFile, ReadOptions};

/// Directory holding lasio's example files (copied from lasio/tests/examples).
pub fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("examples")
}

/// `egfn` from lasio's tests: path of an example file.
pub fn egfn(name: &str) -> PathBuf {
    examples_dir().join(name)
}

/// `stegfn(vers, fn)` from lasio's tests: path of an example in a version subdir.
pub fn stegfn(vers: &str, name: &str) -> PathBuf {
    examples_dir().join(vers).join(name)
}

/// Read an example with default options, panicking on error.
pub fn read(name: &str) -> LasFile {
    LasFile::read(egfn(name)).unwrap_or_else(|e| panic!("reading {name}: {e}"))
}

/// Read an example with options, panicking on error.
pub fn read_with(name: &str, opts: &ReadOptions) -> LasFile {
    LasFile::read_with(egfn(name), opts).unwrap_or_else(|e| panic!("reading {name}: {e}"))
}

/// Read a versioned example (`stegfn`) with default options.
pub fn read_st(vers: &str, name: &str) -> LasFile {
    LasFile::read(stegfn(vers, name)).unwrap_or_else(|e| panic!("reading {vers}/{name}: {e}"))
}

/// Approximate float equality (numpy.isclose-ish default tolerances).
pub fn close(a: f64, b: f64) -> bool {
    if a.is_nan() && b.is_nan() {
        return true;
    }
    (a - b).abs() <= 1e-8 + 1e-5 * b.abs()
}

/// Assert two float slices are element-wise close (NaN == NaN).
pub fn assert_allclose(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len(), "length mismatch: {a:?} vs {b:?}");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(close(*x, *y), "element {i}: {x} != {y}\n{a:?}\n{b:?}");
    }
}
