# Changelog

All notable changes to `lasio-rs` are recorded here.

## 0.1.1 - 2026-12-23

Documentation and metadata only; no code changes.

- README: install instructions now use crates.io (`cargo add lasio-rs`,
  `lasio-rs = "0.1"`) instead of a git dependency.
- README: added crates.io, docs.rs, CI and license badges, a short
  quick-start read/write example, and a "Compatibility with lasio" summary.
- README: benchmarks section adds the tiny-file cold-start figure and a peak
  memory table, with caveats (measured under background load; the memory
  saving depends on the workload).
- README: links to repository files are absolute, so they work on crates.io.
- Cargo.toml: added `documentation` and `homepage`.

## 0.1.0 - 2026-12-22

- First release on crates.io: Rust port of Python lasio 0.34, reading LAS
  1.2/2.0/3.0 and writing LAS 1.2/2.0.
