#!/usr/bin/env python
"""Speed comparison: lasio vs lasio_rs.

Usage::

    python parity/bench_lasio.py tests/examples [more files/dirs ...]
        [--repeat 5] [--json bench.json] [--libs lasio,lasio_rs]

Measures, per library:

* import time (fresh interpreter, ``import <lib>``; median of --repeat runs);
* read time: ``read(path, ignore_header_errors=True)`` over every file that
  both libraries can read; median total seconds over --repeat passes, plus
  files/s and MB/s (MB of input files on disk);
* write time: ``las.write(io.StringIO(), version=2.0)`` for every file
  (objects read once beforehand; each pass re-reads them outside the timer
  so the writer always starts from a freshly read file); MB/s is MB of
  output text.
"""

import argparse
import gc
import importlib
import io
import json
import logging
import os
import statistics
import subprocess
import sys
import time
import warnings

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from compare_lasio import find_las_files  # noqa: E402


def import_time(lib, repeat):
    code = (
        "import time; t = time.perf_counter(); import {}; "
        "print(time.perf_counter() - t)".format(lib)
    )
    times = []
    for _ in range(repeat):
        out = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=True)
        times.append(float(out.stdout.strip()))
    return statistics.median(times)


def readable_files(files, mods):
    ok = []
    for f in files:
        try:
            for m in mods.values():
                m.read(f, ignore_header_errors=True).write(io.StringIO(), version=2.0)
        except Exception:
            continue
        ok.append(f)
    return ok


def bench_read(mod, files, repeat):
    totals = []
    for _ in range(repeat):
        gc.collect()
        t0 = time.perf_counter()
        for f in files:
            mod.read(f, ignore_header_errors=True)
        totals.append(time.perf_counter() - t0)
    return statistics.median(totals), totals


def bench_write(mod, files, repeat):
    totals = []
    out_bytes = 0
    for _ in range(repeat):
        lases = [mod.read(f, ignore_header_errors=True) for f in files]
        gc.collect()
        nbytes = 0
        t0 = time.perf_counter()
        for las in lases:
            buf = io.StringIO()
            las.write(buf, version=2.0)
            nbytes += len(buf.getvalue())
        totals.append(time.perf_counter() - t0)
        out_bytes = nbytes
    return statistics.median(totals), totals, out_bytes


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("paths", nargs="+")
    ap.add_argument("--repeat", type=int, default=5)
    ap.add_argument("--libs", default="lasio,lasio_rs")
    ap.add_argument("--json")
    args = ap.parse_args(argv)
    logging.disable(logging.CRITICAL)
    warnings.simplefilter("ignore")

    libs = [x.strip() for x in args.libs.split(",") if x.strip()]
    mods = {name: importlib.import_module(name) for name in libs}
    all_files = find_las_files(args.paths)
    files = readable_files(all_files, mods)
    in_mb = sum(os.path.getsize(f) for f in files) / 1e6
    print("{} files found, {} readable and writable by all of {} ({:.2f} MB); repeat={}".format(
        len(all_files), len(files), ", ".join(libs), in_mb, args.repeat))
    print("Python {}".format(sys.version.split()[0]))

    results = {"files": len(files), "input_mb": in_mb, "repeat": args.repeat,
               "python": sys.version.split()[0], "libs": {}}
    for name, mod in mods.items():
        r = {"version": getattr(mod, "__version__", "?")}
        r["import_s"] = import_time(name, args.repeat)
        r["read_s"], r["read_runs"] = bench_read(mod, files, args.repeat)
        r["write_s"], r["write_runs"], out_bytes = bench_write(mod, files, args.repeat)
        r["output_mb"] = out_bytes / 1e6
        r["read_files_per_s"] = len(files) / r["read_s"] if r["read_s"] else float("inf")
        r["read_mb_per_s"] = in_mb / r["read_s"] if r["read_s"] else float("inf")
        r["write_files_per_s"] = len(files) / r["write_s"] if r["write_s"] else float("inf")
        r["write_mb_per_s"] = r["output_mb"] / r["write_s"] if r["write_s"] else float("inf")
        results["libs"][name] = r

    hdr = "{:<10} {:>9} {:>9} {:>9} {:>8} {:>9} {:>9} {:>8}".format(
        "library", "import s", "read s", "files/s", "MB/s", "write s", "files/s", "MB/s")
    print(hdr)
    print("-" * len(hdr))
    for name, r in results["libs"].items():
        print("{:<10} {:>9.3f} {:>9.3f} {:>9.1f} {:>8.2f} {:>9.3f} {:>9.1f} {:>8.2f}".format(
            name, r["import_s"], r["read_s"], r["read_files_per_s"], r["read_mb_per_s"],
            r["write_s"], r["write_files_per_s"], r["write_mb_per_s"]))
    if "lasio" in results["libs"] and "lasio_rs" in results["libs"]:
        a, b = results["libs"]["lasio"], results["libs"]["lasio_rs"]
        print("speed-up lasio_rs vs lasio: read x{:.1f}, write x{:.1f}, import x{:.1f}".format(
            a["read_s"] / b["read_s"], a["write_s"] / b["write_s"], a["import_s"] / b["import_s"]))
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(results, f, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
