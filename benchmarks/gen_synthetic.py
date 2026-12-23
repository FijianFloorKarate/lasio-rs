#!/usr/bin/env python
"""Deterministic generator of SYNTHETIC LAS 2.0 files for the benchmarks.

Produces (into benchmarks/data/):
    synth_1mb.las, synth_10mb.las, synth_100mb.las   unwrapped, WRAP NO
    synth_10mb_wrapped.las                           same data as synth_10mb.las, WRAP YES
    manifest.json                                    rows / curves / bytes per file

Each file: depth + 15 curves, 4-decimal fixed-point values right-aligned in
10-char fields separated by a space, ~2% NULL (-999.2500), normal
~Version/~Well/~Curve/~Parameter/~Other/~ASCII layout.  Nothing here reads any
real log data; every value comes from a seeded numpy RNG, so output is
byte-identical for a given numpy version / seed.

Usage:  python benchmarks/gen_synthetic.py [--force] [--seed N]
Requires only numpy.
"""
import argparse
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
DATA_DIR = os.path.join(HERE, "data")

N_CURVES = 15           # excluding depth
CHUNK_ROWS = 20000      # fixed => data is independent of how files are sized
NULL = -999.25
NULL_FRACTION = 0.02
START = 500.0
STEP = 0.125            # exactly representable, prints exactly with 4 decimals
FIELD = " %10.4f"       # leading space + right-aligned 10 chars
ROW_BYTES = len(FIELD % 0.0) * (N_CURVES + 1) + 1   # + "\n"  (approximate size)

MNEMONICS = [
    ("GR", "GAPI", "Gamma Ray"), ("CALI", "IN", "Caliper"),
    ("SP", "MV", "Spontaneous Potential"), ("RILD", "OHMM", "Deep Resistivity"),
    ("RILM", "OHMM", "Medium Resistivity"), ("RLL3", "OHMM", "Shallow Resistivity"),
    ("RHOB", "G/CC", "Bulk Density"), ("DRHO", "G/CC", "Density Correction"),
    ("NPHI", "V/V", "Neutron Porosity"), ("DT", "US/F", "Sonic Transit Time"),
    ("PEF", "B/E", "Photoelectric Factor"), ("TEMP", "DEGF", "Temperature"),
    ("MUDW", "OHMM", "Mud Resistivity"), ("TENS", "LBF", "Cable Tension"),
    ("ROP", "FT/H", "Rate of Penetration"),
]
# (base, amplitude, period_rows, noise)
SHAPES = [(60, 40, 900, 5), (8.5, 1.5, 4000, 0.1), (-40, 30, 1500, 3),
          (20, 15, 700, 2), (18, 12, 800, 2), (15, 10, 650, 1.5),
          (2.45, 0.2, 500, 0.02), (0.02, 0.03, 600, 0.005), (0.25, 0.1, 450, 0.01),
          (80, 20, 1200, 3), (3.5, 1.0, 350, 0.1), (150, 40, 20000, 0.5),
          (0.1, 0.02, 3000, 0.002), (3000, 500, 2500, 30), (50, 30, 300, 5)]


def chunk(seed, idx, first_row, n):
    """Data for rows [first_row, first_row+n) as an (n, 16) float64 array."""
    rng = np.random.default_rng([seed, idx])
    rows = np.arange(first_row, first_row + n, dtype=np.float64)
    out = np.empty((n, N_CURVES + 1))
    out[:, 0] = START + STEP * rows
    for j, (base, amp, period, noise) in enumerate(SHAPES):
        phase = 0.37 * (j + 1)
        out[:, j + 1] = (base + amp * np.sin(2 * np.pi * rows / period + phase)
                         + noise * rng.standard_normal(n))
    mask = rng.random((n, N_CURVES)) < NULL_FRACTION
    out[:, 1:][mask] = NULL
    return out


def header(nrows, wrap):
    stop = START + STEP * (nrows - 1)
    w = []
    w.append("~VERSION INFORMATION")
    w.append(" VERS.                          2.0 : CWLS LOG ASCII STANDARD - VERSION 2.0")
    w.append(" WRAP.                          %s : %s" % (
        ("YES", "MULTIPLE LINES PER DEPTH STEP") if wrap else ("NO ", "ONE LINE PER DEPTH STEP")))
    w.append("~WELL INFORMATION")
    w.append(" STRT.M                  %10.4f : START DEPTH" % START)
    w.append(" STOP.M                  %10.4f : STOP DEPTH" % stop)
    w.append(" STEP.M                  %10.4f : STEP" % STEP)
    w.append(" NULL.                    -999.25 : NULL VALUE")
    w.append(" COMP.     SYNTHETIC BENCH CO     : COMPANY")
    w.append(" WELL.     SYNTHETIC #1           : WELL")
    w.append(" FLD .     BENCHMARK FIELD        : FIELD")
    w.append(" LOC .     NOWHERE                : LOCATION")
    w.append(" PROV.     NONE                   : PROVINCE")
    w.append(" SRVC.     GENERATED              : SERVICE COMPANY")
    w.append(" DATE.     2026-01-01             : LOG DATE")
    w.append(" UWI .     00-000-00000-00        : UNIQUE WELL ID")
    w.append("~CURVE INFORMATION")
    w.append(" DEPT.M                          : DEPTH")
    for i, (m, u, d) in enumerate(MNEMONICS):
        w.append(" %-4s.%-6s              %02d : %s" % (m, u, i + 1, d))
    w.append("~PARAMETER INFORMATION")
    w.append(" BHT .DEGF             150.0000 : BOTTOM HOLE TEMPERATURE")
    w.append(" BS  .IN                 8.5000 : BIT SIZE")
    w.append(" MDEN.G/CC               2.6500 : MATRIX DENSITY")
    w.append("~OTHER")
    w.append("Synthetic file generated for benchmarking. Not real data.")
    w.append("~ASCII")
    return "\n".join(w) + "\n"


def write_file(path, nrows, seed, wrap):
    import io
    tmp = path + ".tmp"
    with open(tmp, "w", newline="\n") as f:
        f.write(header(nrows, wrap))
        done, idx = 0, 0
        while done < nrows:
            n = min(CHUNK_ROWS, nrows - done)
            block = chunk(seed, idx, done, n)
            buf = io.StringIO()
            if not wrap:
                np.savetxt(buf, block, fmt=[FIELD] * (N_CURVES + 1), delimiter="", newline="\n")
            else:
                # depth on its own line, then curves 6+6+3 per line (<80 chars)
                lines = []
                for row in block:
                    lines.append(FIELD % row[0])
                    for a in (1, 7, 13):
                        lines.append("".join(FIELD % v for v in row[a:a + 6]))
                buf.write("\n".join(lines) + "\n")
            f.write(buf.getvalue())
            done += n
            idx += 1
    os.replace(tmp, path)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--force", action="store_true", help="regenerate existing files")
    ap.add_argument("--seed", type=int, default=20260101)
    ap.add_argument("--sizes-mb", default="1,10,100",
                    help="comma list of unwrapped sizes (default 1,10,100; use e.g. 1 for smoke tests)")
    ap.add_argument("--out", default=DATA_DIR)
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)

    sizes = [int(s) for s in args.sizes_mb.split(",")]
    jobs = [("synth_%dmb.las" % s, s, False) for s in sizes]
    if 10 in sizes:
        jobs.append(("synth_10mb_wrapped.las", 10, True))
    manifest = {}
    man_path = os.path.join(args.out, "manifest.json")
    if os.path.exists(man_path):
        with open(man_path) as f:
            manifest = json.load(f)
    for name, mb, wrap in jobs:
        path = os.path.join(args.out, name)
        nrows = int(mb * 1_000_000 / ROW_BYTES)
        if os.path.exists(path) and not args.force and name in manifest:
            print("exists  %-26s %10d bytes (use --force to regenerate)" % (name, os.path.getsize(path)))
            continue
        write_file(path, nrows, args.seed, wrap)
        manifest[name] = {"rows": nrows, "curves": N_CURVES + 1, "bytes": os.path.getsize(path),
                          "wrap": wrap, "seed": args.seed}
        print("wrote   %-26s %10d bytes  rows=%d  columns=%d (depth + %d curves)  wrap=%s" % (
            name, os.path.getsize(path), nrows, N_CURVES + 1, N_CURVES, "YES" if wrap else "NO"))
    with open(man_path, "w") as f:
        json.dump(manifest, f, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
