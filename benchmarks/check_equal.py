#!/usr/bin/env python
"""Sanity check: do lasio and lasio-rs parse (and write) the same data?

For every synthetic file in benchmarks/data and every .las under tests/examples:
  * READ  - compare rows, curve count, mnemonics, per-curve non-NaN count / NaN count /
            sum / abs-sum (NaN-aware, rel. tol 1e-9) and first/middle/last row values
            (rel. tol 1e-12).
  * WRITE - write the parsed object with each implementation (default options), re-read both
            outputs with lasio and compare the data arrays (abs tol 1e-5, since the default
            format is %.5f).
A file that fails in only one library is reported FAIL (and is excluded from timing by
run_bench.py); a file failing in both is reported BOTH-FAIL (informational, excluded).
Synthetic-file mismatches always make the exit code non-zero; example-file WRITE mismatches
are reported as WARN (they concern lasio quirks outside the timed workloads) but are listed.

Usage: python benchmarks/check_equal.py RUST_BIN [--json OUT.json] [--skip-large-write]
RUST_BIN is the built `lasio_bench` example (target/release/examples/lasio_bench[.exe]).

List mode (used for the Kansas workloads):
  python benchmarks/check_equal.py RUST_BIN --list LIST.txt --name-base DIR --json OUT.json
checks exactly the (absolute-path) files in LIST instead of synthetic + examples.  There every
write difference (including a write failing in both libraries) makes the file FAIL, and the JSON
is SANITIZED: file names relative to --name-base, counts, and generic mismatch categories only -
no values, mnemonics or error text from the files.  (Details are still printed to the console.)
"""
import argparse
import json
import math
import os
import shutil
import subprocess
import sys

import numpy as np

import lasio

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
DATA = os.path.join(HERE, "data")
CHECK_OUT = os.path.join(DATA, "out", "check")


def rel(p):
    return os.path.relpath(p, REPO).replace("\\", "/")


def find_examples():
    out = []
    for root, _d, files in os.walk(os.path.join(REPO, "tests", "examples")):
        out += [os.path.join(root, n) for n in files if n.lower().endswith(".las")]
    return sorted(out)


def num(v):
    v = float(v)
    return v if math.isfinite(v) else None


def py_dump(path, out_path):
    try:
        las = lasio.read(path)
    except Exception as e:  # noqa: BLE001
        return {"error": "%s: %s" % (type(e).__name__, str(e)[:200])}
    cols, stats, mn = [], [], []
    for c in las.curves:
        mn.append(c.mnemonic)
        d = np.asarray(c.data)
        if d.dtype.kind in "fiu":
            f = d.astype(np.float64)
            nan = np.isnan(f)
            stats.append({"len": int(f.size), "n": int((~nan).sum()), "nan": int(nan.sum()),
                          "sum": num(f[~nan].sum()), "abs": num(np.abs(f[~nan]).sum()), "kind": "num"})
            cols.append(f)
        else:
            stats.append({"len": int(d.size), "kind": "str"})
            cols.append(None)
    rows = int(len(las.curves[0].data)) if len(las.curves) else 0
    samples = []
    if rows:
        for r in (0, rows // 2, rows - 1):
            samples.append([num(c[r]) if c is not None and r < len(c) else None for c in cols])
    res = {"rows": rows, "curves": len(las.curves), "mnemonics": mn, "stats": stats, "samples": samples}
    if out_path:
        try:
            las.write(out_path)
            res["out"] = out_path
        except Exception as e:  # noqa: BLE001
            res["write_error"] = "%s: %s" % (type(e).__name__, str(e)[:200])
    return res


def rs_dump(rust_bin, files, out_dir):
    res = {}
    for i in range(0, len(files), 40):
        chunk = files[i:i + 40]
        sub = os.path.join(out_dir, "c%03d" % (i // 40))
        p = subprocess.run([rust_bin, "dump"] + chunk + ["--write-dir", sub], cwd=REPO,
                           capture_output=True, text=True)
        if p.returncode != 0:
            raise RuntimeError("rust dump failed: " + p.stderr[-500:])
        d = json.loads(p.stdout)
        res.update(d)
    return res


def close(a, b, rtol, atol=0.0):
    if a is None or b is None:
        return a is None and b is None
    return abs(a - b) <= atol + rtol * max(abs(a), abs(b))


def compare_read(py, rs):
    errs = []
    for k in ("rows", "curves"):
        if py[k] != rs[k]:
            errs.append("%s: lasio=%s lasio-rs=%s" % (k, py[k], rs[k]))
    if py["mnemonics"] != rs["mnemonics"]:
        errs.append("mnemonics differ: %s vs %s" % (py["mnemonics"][:6], rs["mnemonics"][:6]))
    if errs:
        return errs
    for i, (a, b) in enumerate(zip(py["stats"], rs["stats"])):
        nm = py["mnemonics"][i]
        if a["kind"] != b["kind"]:
            errs.append("curve %s kind %s vs %s" % (nm, a["kind"], b["kind"]))
        elif a["kind"] == "num":
            if a["n"] != b["n"] or a["nan"] != b["nan"]:
                errs.append("curve %s counts n/nan lasio=%s/%s rs=%s/%s" % (nm, a["n"], a["nan"], b["n"], b["nan"]))
            tol = 1e-9 * max(a["abs"] or 0, 1.0)
            if a["sum"] is not None and b["sum"] is not None and abs(a["sum"] - b["sum"]) > tol:
                errs.append("curve %s sum lasio=%r rs=%r" % (nm, a["sum"], b["sum"]))
    for si, (ra, rb) in enumerate(zip(py["samples"], rs["samples"])):
        for ci, (x, y) in enumerate(zip(ra, rb)):
            if not close(x, y, 1e-12):
                errs.append("sample row#%d curve %s lasio=%r rs=%r" % (si, py["mnemonics"][ci], x, y))
    return errs[:8]


def reread(path):
    d = lasio.read(path).data
    return np.atleast_2d(d)


def compare_write(py_out, rs_out):
    try:
        a, b = reread(py_out), reread(rs_out)
    except Exception as e:  # noqa: BLE001
        return ["re-read of written output failed: %s: %s" % (type(e).__name__, str(e)[:160])]
    if a.shape != b.shape:
        return ["written shapes differ: lasio=%s lasio-rs=%s" % (a.shape, b.shape)]
    try:
        ok = np.allclose(a.astype(float), b.astype(float), rtol=0, atol=1e-5, equal_nan=True)
    except (ValueError, TypeError):
        ok = bool(np.array_equal(a, b))
    return [] if ok else ["written data differ (abs tol 1e-5)"]


def categorize(msg):
    """Generic, content-free category of a mismatch message (for sanitized output)."""
    for pre, cat in (("rows", "row count differs"), ("curves:", "curve count differs"),
                     ("mnemonics", "mnemonics differ"), ("curve ", "curve data differs"),
                     ("sample", "sample rows differ"), ("written shapes", "written shapes differ"),
                     ("written data", "written data differ"), ("re-read", "re-read of written output failed"),
                     ("write failed in both", "write failed in both libraries"),
                     ("write failed", "write failed in one library only"),
                     ("only one", "parsed by only one library")):
        if msg.startswith(pre):
            return cat
    return "other"


def err_type(s):
    return s.split(":", 1)[0] if s else "error"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("rust_bin")
    ap.add_argument("--json")
    ap.add_argument("--skip-large-write", action="store_true",
                    help="skip the write comparison for files over 50 MB")
    ap.add_argument("--list", help="check exactly the files listed here (absolute paths, one per line)")
    ap.add_argument("--name-base", help="list mode: directory that file names in the JSON are relative to")
    a = ap.parse_args()
    rust_bin = os.path.abspath(a.rust_bin)
    list_mode = bool(a.list)

    synth = []
    if list_mode:
        with open(a.list, encoding="utf-8") as f:
            files = [l.strip() for l in f if l.strip()]
        synth_rel = set()
        check_out = os.path.join(DATA, "out", "check_list")
        name_base = a.name_base or os.path.commonpath([os.path.dirname(p) for p in files])
    else:
        mpath = os.path.join(DATA, "manifest.json")
        if os.path.exists(mpath):
            with open(mpath) as f:
                synth = [os.path.join(DATA, n) for n in json.load(f) if os.path.exists(os.path.join(DATA, n))]
        else:
            print("WARNING: no synthetic data found (run gen_synthetic.py)")
        examples = find_examples()
        files = [rel(p) for p in synth + examples]
        synth_rel = {rel(p) for p in synth}
        check_out = CHECK_OUT
        name_base = None

    py_dir = os.path.join(check_out, "py")
    rs_dir = os.path.join(check_out, "rs")
    os.makedirs(py_dir, exist_ok=True)
    rs_files = [f for f in files]
    # write step is skipped for big files by omitting --write-dir? simpler: dump all, writes are cheap
    # except 100MB; handle by dumping large files separately without writing.
    large = {f for f in files if a.skip_large_write and os.path.getsize(os.path.join(REPO, f)) > 50e6}
    rs = rs_dump(rust_bin, [f for f in files if f not in large], rs_dir)
    if large:
        tmp = subprocess.run([rust_bin, "dump"] + sorted(large), cwd=REPO, capture_output=True, text=True)
        rs.update(json.loads(tmp.stdout))

    results, n_pass, n_fail, n_both, n_warn = [], 0, 0, 0, 0
    for i, f in enumerate(files):
        outp = os.path.join(py_dir, "%04d.las" % i) if f not in large else None
        py = py_dump(os.path.join(REPO, f), outp)
        r = rs[f]
        entry = {"file": f, "synthetic": f in synth_rel}
        if "error" in py and "error" in r:
            entry.update(status="BOTH-FAIL", detail=["lasio: " + py["error"], "lasio-rs: " + r["error"]],
                         cats=["lasio failed (%s)" % err_type(py["error"]), "lasio-rs failed"])
            n_both += 1
        elif "error" in py or "error" in r:
            entry.update(status="FAIL", detail=["only one library failed: lasio=%s lasio-rs=%s" % (
                py.get("error", "ok"), r.get("error", "ok"))],
                cats=["parsed by only one library (%s failed)" % ("lasio" if "error" in py else "lasio-rs")])
            n_fail += 1
        else:
            errs = compare_read(py, r)
            werrs = []
            if f not in large:
                if "write_error" in py or "write_error" in r:
                    if ("write_error" in py) != ("write_error" in r):
                        werrs = ["write failed in one library only: lasio=%s lasio-rs=%s" % (
                            py.get("write_error", "ok"), r.get("write_error", "ok"))]
                    elif list_mode:
                        werrs = ["write failed in both libraries"]
                elif "out" in py and "out" in r:
                    werrs = compare_write(py["out"], os.path.join(REPO, r["out"]) if not os.path.isabs(r["out"]) else r["out"])
            if errs or (werrs and (f in synth_rel or list_mode)):
                entry.update(status="FAIL", detail=errs + werrs)
                n_fail += 1
            elif werrs:
                entry.update(status="WARN", detail=werrs)
                n_warn += 1
            else:
                entry.update(status="PASS", detail=[])
                n_pass += 1
            entry["rows"], entry["curves"] = py["rows"], py["curves"]
            entry["cats"] = sorted({categorize(m) for m in entry["detail"]})
        results.append(entry)
        if not list_mode or entry["status"] != "PASS":      # list mode: only print problems
            print("%-9s %s%s" % (entry["status"], f, ("   <- " + "; ".join(entry["detail"])) if entry["detail"] else ""))
        elif i % 100 == 99:
            print("  ... %d/%d checked" % (i + 1, len(files)), flush=True)

    print("\nSUMMARY: %d PASS, %d WARN, %d FAIL, %d BOTH-FAIL (of %d files; %d synthetic)" % (
        n_pass, n_warn, n_fail, n_both, len(files), len(synth)))
    if list_mode:
        # sanitized: names relative to name_base, counts and generic categories only
        for e in results:
            e["file"] = os.path.relpath(e["file"], name_base).replace("\\", "/")
            e["detail"] = e.pop("cats")
        shutil.rmtree(check_out, ignore_errors=True)       # written copies are not kept
    else:
        for e in results:
            e.pop("cats", None)
    if a.json:
        with open(a.json, "w") as fh:
            json.dump({"results": results, "pass": n_pass, "warn": n_warn, "fail": n_fail,
                       "both_fail": n_both}, fh, indent=1)
    synth_bad = [e for e in results if e["synthetic"] and e["status"] != "PASS"]
    return 1 if synth_bad else 0


if __name__ == "__main__":
    sys.exit(main())
