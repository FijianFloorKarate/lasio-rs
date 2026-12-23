#!/usr/bin/env python
"""Differential parity check: lasio_rs vs lasio 0.34.

Usage::

    python parity/compare_lasio.py tests/examples [more files/dirs ...]
        [--json results.json] [--quiet] [--no-synthetic] [--no-errors]

For every LAS file found, both libraries read the file (with
``ignore_header_errors=True`` and with default options) and the results are
compared field by field:

* every ``las.sections`` entry: section names and order; per item the
  original/session mnemonic, unit, value (type *and* value) and descr; curve
  data (dtype, shape, bit-for-bit equality with NaN == NaN); the ~O text;
* ``keys()``, ``index``, each ``las[mnemonic]``, ``.data``, ``df()``
  (columns, index, dtypes, values), ``index_unit``, ``index_initial``,
  ``encoding``;
* ``write(fh, version=2.0)`` and ``write(fh)`` output (byte-for-byte), plus
  the header state after writing (lasio's writer mutates the LASFile);
* app scenarios: ``index_unit="ft"``, ``ignore_data=True``, ``io.StringIO``
  input, ``las["X"] = array`` then write;
* exception type when either library fails.

Also: a synthetic ``LASFile()`` build/write scenario (the apps' write path)
and error behaviour on unreadable inputs.

A summary table is printed; every mismatch is listed as
``file | scenario | field | detail``. ``--json`` writes all results.
Exit status is 1 if there is any mismatch.
"""

import argparse
import io
import json
import math
import os
import sys
import tempfile
import time
import traceback
import warnings

import numpy as np

import lasio
import lasio_rs

LAS_EXTENSIONS = (".las",)


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


def find_las_files(paths):
    files = []
    for p in paths:
        if os.path.isdir(p):
            for root, _dirs, names in os.walk(p):
                for name in sorted(names):
                    if name.lower().endswith(LAS_EXTENSIONS):
                        files.append(os.path.join(root, name))
        else:
            files.append(p)
    return sorted(files)


def short(x, n=160):
    s = repr(x)
    return s if len(s) <= n else s[: n - 3] + "..."


def exc_name(e):
    return type(e).__name__


def same_exception(e1, e2):
    """lasio's own exception classes are compared by name; builtins by type."""
    if type(e1) is type(e2):
        return True
    return type(e1).__name__ == type(e2).__name__ and (
        type(e1).__module__.startswith("lasio") and type(e2).__module__.startswith("lasio")
    )


def scalar_equal(a, b):
    """Type-and-value equality for header values (NaN == NaN)."""
    if type(a) is not type(b):
        return False
    if isinstance(a, (float, np.floating)):
        if math.isnan(a) and math.isnan(b):
            return True
        return a == b and math.copysign(1, a) == math.copysign(1, b)
    if isinstance(a, np.ndarray):
        return array_diff(a, b) is None
    try:
        return bool(a == b)
    except Exception:
        return repr(a) == repr(b)


def array_diff(a, b):
    """None if equal (same dtype, shape, bit-for-bit, NaN == NaN), else a
    description of the first difference."""
    a = np.asarray(a)
    b = np.asarray(b)
    if a.dtype != b.dtype:
        return "dtype {} vs {}".format(a.dtype, b.dtype)
    if a.shape != b.shape:
        return "shape {} vs {}".format(a.shape, b.shape)
    if a.dtype.kind == "f":
        na, nb = np.isnan(a), np.isnan(b)
        if not np.array_equal(na, nb):
            i = np.argwhere(na != nb)[0]
            return "NaN mismatch at {}: {!r} vs {!r}".format(
                tuple(i), a[tuple(i)], b[tuple(i)])
        ab = np.ascontiguousarray(a).view(np.uint8 if a.dtype.itemsize == 1 else "u%d" % a.dtype.itemsize)
        bb = np.ascontiguousarray(b).view(ab.dtype)
        neq = (ab != bb) & ~na
        if neq.any():
            i = tuple(np.argwhere(neq)[0])
            return "value at {}: {!r} vs {!r}".format(i, a[i], b[i])
        return None
    if a.dtype.kind == "O":
        la, lb = a.tolist(), b.tolist()
        if la != lb:
            return "object values differ"
        return None
    if not np.array_equal(a, b):
        neq = a != b
        i = tuple(np.argwhere(neq)[0]) if neq.ndim else ()
        return "value at {}: {!r} vs {!r}".format(i, a[i], b[i])
    return None


class Recorder:
    def __init__(self):
        self.mismatches = []
        # Reads where lasio raises but lasio_rs succeeds (lasio_rs is more
        # lenient); reported separately, not counted as failures.
        self.lasio_only_errors = []
        self.checks = 0

    def check(self, ok, field, detail=""):
        self.checks += 1
        if not ok:
            self.mismatches.append((field, detail))
        return ok

    def compare_values(self, field, a, b):
        return self.check(scalar_equal(a, b), field,
                          "{} {} vs {} {}".format(type(a).__name__, short(a), type(b).__name__, short(b)))

    def compare_arrays(self, field, a, b):
        d = array_diff(a, b)
        return self.check(d is None, field, d or "")


def attempt(fn):
    """Run fn; return (result, exception)."""
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            return fn(), None
    except Exception as e:  # noqa: BLE001
        return None, e


def compare_outcomes(rec, field, ra, ea, rb, eb):
    """Compare two (result, exception) outcomes. Returns True if both
    succeeded (so the caller should compare results)."""
    if ea is not None or eb is not None:
        if ea is not None and eb is not None:
            rec.check(same_exception(ea, eb), field + " (exception type)",
                      "{} vs {}".format(exc_name(ea), exc_name(eb)))
        elif eb is None and field.startswith("read"):
            rec.checks += 1
            rec.lasio_only_errors.append(
                (field, "lasio: {}: {}".format(exc_name(ea), short(str(ea), 200))))
        else:
            rec.check(False, field, "lasio: {} / lasio_rs: {}".format(
                "ok" if ea is None else "{}: {}".format(exc_name(ea), short(str(ea), 200)),
                "ok" if eb is None else "{}: {}".format(exc_name(eb), short(str(eb), 200))))
        return False
    return True


# ---------------------------------------------------------------------------
# LASFile comparison
# ---------------------------------------------------------------------------


ITEM_FIELDS = ("original_mnemonic", "mnemonic", "unit", "value", "descr")


def compare_section(rec, name, sa, sb):
    if isinstance(sa, str) or isinstance(sb, str):
        rec.check(type(sa) is type(sb) and sa == sb, "sections[{}] text".format(name),
                  "{} vs {}".format(short(sa), short(sb)))
        return
    rec.check(type(sa).__name__ == type(sb).__name__, "sections[{}] type".format(name),
              "{} vs {}".format(type(sa).__name__, type(sb).__name__))
    if not rec.check(len(sa) == len(sb), "sections[{}] len".format(name),
                     "{} vs {}: {} vs {}".format(len(sa), len(sb), short(sa.keys()), short(sb.keys()))):
        return
    rec.check(getattr(sa, "mnemonic_transforms", None) == getattr(sb, "mnemonic_transforms", None),
              "sections[{}].mnemonic_transforms".format(name))
    for i, (ia, ib) in enumerate(zip(sa, sb)):
        rec.check(type(ia).__name__ == type(ib).__name__,
                  "sections[{}][{}] item type".format(name, i))
        for f in ITEM_FIELDS:
            rec.compare_values("sections[{}][{}].{}".format(name, i, f), getattr(ia, f), getattr(ib, f))
        if type(ia).__name__ == "CurveItem":
            rec.compare_arrays("sections[{}][{}].data".format(name, i), ia.data, ib.data)
        rec.check(repr(ia) == repr(ib), "sections[{}][{}] repr".format(name, i),
                  "{} vs {}".format(repr(ia), repr(ib)))


def compare_df(rec, field, a, b):
    try:
        import pandas as pd
    except ImportError:
        return
    ra, ea = attempt(a.df)
    rb, eb = attempt(b.df)
    if not compare_outcomes(rec, field, ra, ea, rb, eb):
        return
    rec.check(list(ra.columns) == list(rb.columns), field + ".columns",
              "{} vs {}".format(short(list(ra.columns)), short(list(rb.columns))))
    rec.check(ra.index.name == rb.index.name, field + ".index.name")
    try:
        pd.testing.assert_frame_equal(ra, rb, check_exact=True)
        ok, detail = True, ""
    except AssertionError as e:
        ok, detail = False, short(str(e), 300)
    rec.check(ok, field, detail)


def compare_las(rec, a, b, prefix="", data=True):
    """Compare two LASFile objects (a = lasio, b = lasio_rs)."""
    p = prefix
    rec.check(list(a.sections.keys()) == list(b.sections.keys()), p + "sections.keys",
              "{} vs {}".format(list(a.sections.keys()), list(b.sections.keys())))
    for name in a.sections:
        if name in b.sections:
            compare_section(rec, p + name, a.sections[name], b.sections[name])
    rec.check(a.other == b.other, p + "other", "{} vs {}".format(short(a.other), short(b.other)))
    rec.check(a.keys() == b.keys(), p + "keys", "{} vs {}".format(short(a.keys()), short(b.keys())))
    rec.check(a.index_unit == b.index_unit, p + "index_unit", "{!r} vs {!r}".format(a.index_unit, b.index_unit))
    rec.check(getattr(a, "encoding", None) == getattr(b, "encoding", None), p + "encoding",
              "{!r} vs {!r}".format(getattr(a, "encoding", None), getattr(b, "encoding", None)))
    if a.index_initial is None or b.index_initial is None:
        rec.check(a.index_initial is None and b.index_initial is None, p + "index_initial")
    else:
        rec.compare_arrays(p + "index_initial", a.index_initial, b.index_initial)
    if not data:
        return
    ra, ea = attempt(lambda: a.index)
    rb, eb = attempt(lambda: b.index)
    if compare_outcomes(rec, p + "index", ra, ea, rb, eb):
        rec.compare_arrays(p + "index", ra, rb)
    for key in a.keys():
        ra, ea = attempt(lambda: a[key])
        rb, eb = attempt(lambda: b[key])
        if compare_outcomes(rec, p + "las[{!r}]".format(key), ra, ea, rb, eb):
            rec.compare_arrays(p + "las[{!r}]".format(key), ra, rb)
    ra, ea = attempt(lambda: a.data)
    rb, eb = attempt(lambda: b.data)
    if compare_outcomes(rec, p + "data", ra, ea, rb, eb):
        rec.compare_arrays(p + "data", ra, rb)
        ra2, ea2 = attempt(lambda: ra.astype(np.float64))
        rb2, eb2 = attempt(lambda: rb.astype(np.float64))
        if compare_outcomes(rec, p + "data.astype(float64)", ra2, ea2, rb2, eb2):
            rec.compare_arrays(p + "data.astype(float64)", ra2, rb2)
    compare_df(rec, p + "df()", a, b)
    # Attribute access used by the apps.
    for attr in ("NULL", "STRT", "STOP", "STEP"):
        ha, hb = hasattr(a.well, attr), hasattr(b.well, attr)
        rec.check(ha == hb, p + "hasattr(well, {!r})".format(attr))
        if ha and hb:
            rec.compare_values(p + "str(well.{}.value)".format(attr),
                               str(getattr(a.well, attr).value), str(getattr(b.well, attr).value))


def compare_write(rec, a, b, field, **kwargs):
    sa, sb = io.StringIO(), io.StringIO()
    ra, ea = attempt(lambda: a.write(sa, **kwargs))
    rb, eb = attempt(lambda: b.write(sb, **kwargs))
    if compare_outcomes(rec, field, ra, ea, rb, eb):
        ta, tb = sa.getvalue(), sb.getvalue()
        if ta != tb:
            la, lb = ta.splitlines(), tb.splitlines()
            for i, (x, y) in enumerate(zip(la, lb)):
                if x != y:
                    detail = "line {}: {!r} vs {!r}".format(i + 1, x, y)
                    break
            else:
                detail = "{} vs {} lines".format(len(la), len(lb))
            rec.check(False, field + " bytes", detail)
        else:
            rec.check(True, field + " bytes")
    else:
        # Partial output must also match (lasio writes the header first).
        rec.check(sa.getvalue() == sb.getvalue(), field + " partial output")
    return ea is None and eb is None


# ---------------------------------------------------------------------------
# Scenarios
# ---------------------------------------------------------------------------


def read_both(source_a, source_b, kwargs):
    ra, ea = attempt(lambda: lasio.read(source_a() if callable(source_a) else source_a, **kwargs))
    rb, eb = attempt(lambda: lasio_rs.read(source_b() if callable(source_b) else source_b, **kwargs))
    return ra, ea, rb, eb


def scenario_read_write(path, kwargs, write=True):
    rec = Recorder()
    a, ea, b, eb = read_both(path, path, kwargs)
    if compare_outcomes(rec, "read", a, ea, b, eb):
        compare_las(rec, a, b)
        if write:
            compare_write(rec, a, b, "write(version=2.0)", version=2.0)
            compare_las(rec, a, b, prefix="after write: ", data=False)
            compare_write(rec, a, b, "write()")
            compare_write(rec, a, b, "write(version=1.2)", version=1.2)
    status = "both-error" if (ea is not None and eb is not None) else "ok"
    return rec, status


def scenario_index_unit(path):
    rec = Recorder()
    kwargs = dict(ignore_header_errors=True, index_unit="ft")
    a, ea, b, eb = read_both(path, path, kwargs)
    if compare_outcomes(rec, "read", a, ea, b, eb):
        compare_las(rec, a, b)
        compare_write(rec, a, b, "write(version=2.0)", version=2.0)
    return rec, "both-error" if (ea is not None and eb is not None) else "ok"


def scenario_ignore_data(path):
    rec = Recorder()
    kwargs = dict(ignore_header_errors=True, ignore_data=True)
    a, ea, b, eb = read_both(path, path, kwargs)
    if compare_outcomes(rec, "read", a, ea, b, eb):
        compare_las(rec, a, b)
        compare_write(rec, a, b, "write(version=2.0)", version=2.0)
    return rec, "both-error" if (ea is not None and eb is not None) else "ok"


def _text_of(path):
    """The file's text as an app would obtain it before wrapping it in
    io.StringIO: decoded with the encoding lasio detects, universal newlines."""
    try:
        enc = lasio.read(path, ignore_header_errors=True, ignore_data=True).encoding
    except Exception:
        enc = None
    with io.open(path, "r", encoding=enc or "utf-8", errors="replace") as f:
        return f.read()


def scenario_stringio(path):
    rec = Recorder()
    text = _text_of(path)
    kwargs = dict(ignore_header_errors=True)
    a, ea, b, eb = read_both(lambda: io.StringIO(text), lambda: io.StringIO(text), kwargs)
    if compare_outcomes(rec, "read(StringIO)", a, ea, b, eb):
        compare_las(rec, a, b)
        compare_write(rec, a, b, "write(version=2.0)", version=2.0)
    # LAS text passed directly as a str.
    if len(text.splitlines()) > 1:
        a2, ea2, b2, eb2 = read_both(text, text, kwargs)
        if compare_outcomes(rec, "read(str)", a2, ea2, b2, eb2):
            compare_las(rec, a2, b2, prefix="str: ")
    return rec, "both-error" if (ea is not None and eb is not None) else "ok"


def scenario_setitem(path):
    """SubGeo-app solve_worker: las["GR"] = array, then write."""
    rec = Recorder()
    kwargs = dict(ignore_header_errors=True)
    a, ea, b, eb = read_both(path, path, kwargs)
    if not compare_outcomes(rec, "read", a, ea, b, eb):
        return rec, "both-error" if (ea is not None and eb is not None) else "ok"
    keys = a.keys()
    if not keys:
        return rec, "skipped"
    n = len(a.index)
    target = keys[-1]

    def mutate(las, mod):
        idx = las.index
        if idx.dtype.kind == "f":
            new = np.linspace(0.0, 1.0, n) * 100.0
        else:
            new = np.arange(n, dtype=np.float64)
        if n:
            new[0] = np.nan
        las[target] = new
        las["XNEW"] = np.arange(n, dtype=np.float64) * 0.5
        las.append_curve("XAPP", np.full(n, 3.25), unit="API", descr="appended")
        las.well["KB"] = mod.HeaderItem("KB", value=123.4, unit="FT", descr="KELLY BUSHING")
        las.other = "Written by parity test\nsecond line"
        return las

    ra, ea = attempt(lambda: mutate(a, lasio))
    rb, eb = attempt(lambda: mutate(b, lasio_rs))
    if compare_outcomes(rec, "mutate", ra, ea, rb, eb):
        compare_las(rec, a, b)
        compare_write(rec, a, b, "write(version=2.0)", version=2.0)
    return rec, "ok"


def scenario_real_file_write(path):
    """Write through a real text file opened like the apps do and compare the
    bytes on disk."""
    rec = Recorder()
    kwargs = dict(ignore_header_errors=True)
    a, ea, b, eb = read_both(path, path, kwargs)
    if not compare_outcomes(rec, "read", a, ea, b, eb):
        return rec, "both-error" if (ea is not None and eb is not None) else "ok"
    with tempfile.TemporaryDirectory() as d:
        outs = []
        for i, las in enumerate((a, b)):
            p = os.path.join(d, "out%d.las" % i)
            r, e = attempt(lambda: _write_file(las, p))
            outs.append((p, e))
        (pa, ea2), (pb, eb2) = outs
        if compare_outcomes(rec, "write(file, ascii/replace/\\n)", None, ea2, None, eb2):
            with open(pa, "rb") as fa, open(pb, "rb") as fb:
                ba, bb = fa.read(), fb.read()
            rec.check(ba == bb, "written file bytes",
                      "{} vs {} bytes".format(len(ba), len(bb)))
    return rec, "ok"


def _write_file(las, p):
    with open(p, "w", encoding="ascii", errors="replace", newline="\n") as fh:
        las.write(fh, version=2.0)


def scenario_synthetic():
    """The apps' write path: LASFile(), well HeaderItems, other,
    append_curve, write(fh, version=2.0)."""
    rec = Recorder()

    def build(mod):
        las = mod.LASFile()
        las.well["WELL"] = mod.HeaderItem("WELL", value="Test Well #1")
        las.well["UWI"] = mod.HeaderItem("UWI", value="15007000080000", descr="UNIQUE WELL ID")
        las.well["COMP"] = mod.HeaderItem("COMP", value="ACME", descr="COMPANY")
        las.well["KB"] = mod.HeaderItem("KB", value=1523.5, unit="FT", descr="KELLY BUSHING")
        las.well["NULL"] = mod.HeaderItem("NULL", value=-999.25, descr="NULL VALUE")
        las.well["SRVC"] = mod.HeaderItem("SRVC", value="", unit="", descr="SERVICE")
        las.params["BHT"] = mod.HeaderItem("BHT", value=35.5, unit="DEGC", descr="BOTTOM HOLE TEMP")
        las.other = "Created by SubGeo\nLine two  "
        depth = np.arange(1000.0, 1010.0, 0.5)
        gr = np.linspace(20, 150, len(depth))
        gr[3] = np.nan
        las.append_curve("DEPT", depth, unit="FT", descr="Depth")
        las.append_curve("GR", gr, unit="API", descr="Gamma ray")
        las.append_curve("RESD", gr * 0.1 + 1, unit="OHMM", descr="Deep resistivity")
        las.append_curve("FLAG", np.arange(len(depth)), descr="integer curve")
        return las

    a, ea = attempt(lambda: build(lasio))
    b, eb = attempt(lambda: build(lasio_rs))
    if compare_outcomes(rec, "build", a, ea, b, eb):
        compare_las(rec, a, b)
        compare_write(rec, a, b, "write(version=2.0)", version=2.0)
        compare_las(rec, a, b, prefix="after write: ")
        compare_write(rec, a, b, "write() again")
        compare_write(rec, a, b, "write(wrap=True)", version=2.0, wrap=True)
        compare_write(rec, a, b, "write(fmt=%.3f, column_fmt)", version=1.2, fmt="%.3f", column_fmt={0: "%.1f"})
        compare_write(rec, a, b, "write(mnemonics_header=True)", mnemonics_header=True)
        compare_write(rec, a, b, "write(len_numeric_field=-1)", len_numeric_field=-1)
        # Section behaviour used by the apps.
        rec.check(("KB" in a.well) == ("KB" in b.well), "'KB' in well")
        rec.check(len(a.curves[1:]) == len(b.curves[1:]), "len(curves[1:])")
        rec.check([c.mnemonic for c in a.curves[1:]] == [c.mnemonic for c in b.curves[1:]], "curves[1:]")
        rec.check(a.curves["RESD"].descr == b.curves["RESD"].descr, "curves['RESD'].descr")
        rec.check(repr(a.well["KB"]) == repr(b.well["KB"]), "repr(well['KB'])")
        for key in ("NOPE", 99):
            ra, ea2 = attempt(lambda: a.curves[key])
            rb, eb2 = attempt(lambda: b.curves[key])
            compare_outcomes(rec, "curves[{!r}]".format(key), ra, ea2, rb, eb2)
            ra, ea2 = attempt(lambda: a[key])
            rb, eb2 = attempt(lambda: b[key])
            compare_outcomes(rec, "las[{!r}]".format(key), ra, ea2, rb, eb2)
    # Empty LASFile() written as-is.
    a, ea = attempt(lasio.LASFile)
    b, eb = attempt(lasio_rs.LASFile)
    if compare_outcomes(rec, "LASFile()", a, ea, b, eb):
        compare_las(rec, a, b, data=False)
        compare_write(rec, a, b, "empty write(version=2.0)", version=2.0)
    return rec, "ok"


def scenario_errors(tmpdir):
    """Unreadable inputs: both libraries should raise the same exception type."""
    cases = {}
    cases["missing file"] = os.path.join(tmpdir, "does-not-exist.las")
    p = os.path.join(tmpdir, "empty.las")
    open(p, "wb").close()
    cases["empty file"] = p
    p = os.path.join(tmpdir, "lidar.las")
    with open(p, "wb") as f:
        f.write(b"LASF" + bytes(range(256)) * 4)
    cases["LiDAR LASF file"] = p
    p = os.path.join(tmpdir, "notlas.las")
    with open(p, "w", encoding="utf-8") as f:
        f.write("hello\nthis is not a LAS file\n")
    cases["text without sections"] = p
    p = os.path.join(tmpdir, "garbage.las")
    with open(p, "wb") as f:
        f.write(bytes((i * 37) % 256 for i in range(5000)))
    cases["binary garbage"] = p
    p = os.path.join(tmpdir, "badheader.las")
    with open(p, "w", encoding="utf-8") as f:
        f.write("~V\nVERS. 2.0 : v\nWRAP. NO : w\n~W\nSTRT.M 1 : start\nthis line has no period\n"
                "~C\nDEPT.M : depth\nGR.API : gr\n~A\n1 2\n2 3\n")
    cases["bad header line (default options)"] = p
    p = os.path.join(tmpdir, "baddata.las")
    with open(p, "w", encoding="utf-8") as f:
        f.write("~V\nVERS. 2.0 : v\nWRAP. NO : w\n~W\nSTRT.M 1 : start\n"
                "~C\nDEPT.M : depth\nGR.API : gr\n~A\n1 2 3\n2 3\n")
    cases["ragged data"] = p
    cases["directory"] = tmpdir
    results = []
    for name, src in cases.items():
        for kwargs in ({}, {"ignore_header_errors": True}):
            rec = Recorder()
            a, ea, b, eb = read_both(src, src, kwargs)
            if compare_outcomes(rec, "read", a, ea, b, eb):
                compare_las(rec, a, b)
            status = "both-error" if (ea is not None and eb is not None) else "ok"
            label = "{} {}".format(name, "ignore_header_errors" if kwargs else "default")
            results.append((label, rec, status, (exc_name(ea) if ea else None, exc_name(eb) if eb else None)))
    return results


# ---------------------------------------------------------------------------
# Driver
# ---------------------------------------------------------------------------

FILE_SCENARIOS = [
    ("read+write ignore_header_errors=True", lambda p: scenario_read_write(p, dict(ignore_header_errors=True))),
    ("read+write default options", lambda p: scenario_read_write(p, {})),
    ("index_unit='ft'", scenario_index_unit),
    ("ignore_data=True", scenario_ignore_data),
    ("StringIO / str input", scenario_stringio),
    ("las[X] = array, append_curve, write", scenario_setitem),
    ("write to real text file", scenario_real_file_write),
]


def run(paths, synthetic=True, errors=True, quiet=False, scenarios=None):
    files = find_las_files(paths)
    rows = []  # dicts
    summary = {}
    t0 = time.time()

    def add(scenario, file, rec, status, extra=None):
        s = summary.setdefault(scenario, {"cases": 0, "pass": 0, "fail": 0, "both_error": 0,
                                          "lasio_only_error": 0, "checks": 0})
        s["cases"] += 1
        s["checks"] += rec.checks
        if rec.mismatches:
            s["fail"] += 1
            status = "fail"
        elif rec.lasio_only_errors:
            s["lasio_only_error"] += 1
            status = "lasio-only-error"
        else:
            s["pass"] += 1
            if status == "both-error":
                s["both_error"] += 1
        rows.append({
            "scenario": scenario, "file": file, "status": status,
            "checks": rec.checks,
            "mismatches": [{"field": f, "detail": d} for f, d in rec.mismatches],
            "lasio_only_errors": [{"field": f, "detail": d} for f, d in rec.lasio_only_errors],
            "extra": extra,
        })

    selected = [s for s in FILE_SCENARIOS if scenarios is None or s[0] in scenarios]
    for i, f in enumerate(files):
        if not quiet:
            print("[{}/{}] {}".format(i + 1, len(files), f), file=sys.stderr)
        for name, fn in selected:
            try:
                rec, status = fn(f)
            except Exception:  # harness bug or unexpected crash
                rec, status = Recorder(), "crash"
                rec.check(False, "harness", traceback.format_exc(limit=3))
            add(name, f, rec, status)
    if synthetic:
        rec, status = scenario_synthetic()
        add("synthetic LASFile() build + write", "<synthetic>", rec, status)
    if errors:
        with tempfile.TemporaryDirectory() as d:
            for label, rec, status, excs in scenario_errors(d):
                add("error behaviour", label, rec, status, {"lasio": excs[0], "lasio_rs": excs[1]})
    return {
        "lasio_version": lasio.__version__,
        "lasio_rs_version": lasio_rs.__version__,
        "numpy_version": np.__version__,
        "python": sys.version.split()[0],
        "files": len(files),
        "elapsed_s": round(time.time() - t0, 2),
        "summary": summary,
        "results": rows,
    }


def print_report(report, out=sys.stdout):
    print("lasio {} vs lasio_rs {} (numpy {}, Python {}) - {} files, {:.1f}s".format(
        report["lasio_version"], report["lasio_rs_version"], report["numpy_version"],
        report["python"], report["files"], report["elapsed_s"]), file=out)
    fmt = "{:<42} {:>6} {:>6} {:>6} {:>10} {:>9} {:>9}"
    hdr = fmt.format("scenario", "cases", "pass", "FAIL", "both-error", "lasio-err", "checks")
    print(hdr, file=out)
    print("-" * len(hdr), file=out)
    keys = ("cases", "pass", "fail", "both_error", "lasio_only_error", "checks")
    tot = {k: 0 for k in keys}
    for name, s in report["summary"].items():
        print(fmt.format(name, *[s[k] for k in keys]), file=out)
        for k in keys:
            tot[k] += s[k]
    print("-" * len(hdr), file=out)
    print(fmt.format("TOTAL", *[tot[k] for k in keys]), file=out)
    print("(pass includes both-error = both libraries raised the same exception type;\n"
          " lasio-err = lasio raised while reading but lasio_rs read the file - not a failure)",
          file=out)
    lasio_errs = [r for r in report["results"] if r["lasio_only_errors"]]
    if lasio_errs:
        print("\nFiles lasio cannot read but lasio_rs can (file | scenario | lasio error):", file=out)
        for r in lasio_errs:
            m = r["lasio_only_errors"][0]
            print("  {} | {} | {}".format(r["file"], r["scenario"], m["detail"]), file=out)
    fails = [r for r in report["results"] if r["mismatches"]]
    if fails:
        print("\nMismatches (file | scenario | field | detail):", file=out)
        for r in fails:
            for m in r["mismatches"]:
                print("  {} | {} | {} | {}".format(r["file"], r["scenario"], m["field"], m["detail"]), file=out)
    else:
        print("\nNo mismatches.", file=out)
    return tot


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("paths", nargs="+", help="LAS files or directories (searched recursively for *.las)")
    ap.add_argument("--json", help="write full results to this JSON file")
    ap.add_argument("--quiet", action="store_true", help="no per-file progress")
    ap.add_argument("--no-synthetic", action="store_true")
    ap.add_argument("--no-errors", action="store_true")
    args = ap.parse_args(argv)
    logging_off()
    report = run(args.paths, synthetic=not args.no_synthetic, errors=not args.no_errors, quiet=args.quiet)
    tot = print_report(report)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=1, default=str)
    return 1 if tot["fail"] else 0


def logging_off():
    import logging
    logging.disable(logging.CRITICAL)


if __name__ == "__main__":
    sys.exit(main())
