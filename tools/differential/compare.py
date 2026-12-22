"""Differential comparison of lasio-rs against the Python lasio package.

Runs both implementations over every LAS file in tests/examples (which are
lasio's own test files) with several read-option variants, and compares the
parsed headers, curve data, detected index unit and the text written back out
as LAS 2.0 and LAS 1.2.

Usage (from the repository root, with lasio + numpy installed in the Python
environment used to run this script):

    cargo build --example lasdump
    python tools/differential/compare.py target/debug/examples/lasdump[.exe]

Optional: --verbose prints the first differing field for every mismatch,
--json FILE writes a machine-readable summary.
"""

import io
import json
import math
import os
import subprocess
import sys

import numpy as np
import lasio

VARIANTS = {
    "default": {},
    "normal": {"engine": "normal"},
    "aggressive": {"null_policy": "aggressive"},
    "preserve": {"mnemonic_case": "preserve"},
    "ignore_errors": {"ignore_header_errors": True},
}


def err_class(e):
    name = type(e).__name__
    if name == "ValueError" and "Cannot reshape" in str(e):
        return "LASDataError"
    if name in ("UnicodeDecodeError", "UnicodeError"):
        return "UnicodeError"
    if name in ("FileNotFoundError", "IOError"):
        return "OSError"
    if name == "AttributeError":
        return "KeyError"
    return name


def value_json(v):
    if v is None:
        return ["none"]
    if isinstance(v, (bool, np.bool_)):
        return ["str", str(v)]
    if isinstance(v, (int, np.integer)):
        return ["int", str(int(v))]
    if isinstance(v, (float, np.floating)):
        return ["float", repr(float(v))]
    return ["str", str(v)]


def data_json(arr):
    arr = np.asarray(arr)
    if arr.dtype.kind == "f":
        return ["float", [repr(float(x)) for x in arr]]
    if arr.dtype.kind in "iu":
        return ["int", [str(int(x)) for x in arr]]
    return ["str", [str(x) for x in arr]]


def item_json(i):
    return [i.mnemonic, i.original_mnemonic, i.unit, value_json(i.value), i.descr]


def dump(las, reread=None):
    sections = []
    for name, s in las.sections.items():
        if isinstance(s, str):
            sections.append([name, s])
        else:
            sections.append([name, [item_json(i) for i in s]])
    data = [[c.mnemonic, data_json(c.data)] for c in las.curves]
    write = {}
    for key, version in (("v2", 2.0), ("v12", 1.2)):
        # Re-read rather than copy.deepcopy: lasio items pickle/deepcopy via
        # __reduce__ with the *session* mnemonic, which renames duplicates.
        las2 = reread()
        s = io.StringIO()
        try:
            las2.write(s, version=version)
            write[key] = s.getvalue()
        except Exception as e:  # noqa
            write[key] = "ERROR " + err_class(e)
    for key, kw in (
        ("v2wrap", dict(version=2.0, wrap=True)),
        (
            "v2mnem",
            dict(version=2.0, mnemonics_header=True, fmt="%.3f", column_fmt={0: "%.2f"}),
        ),
    ):
        las2 = reread()
        s = io.StringIO()
        try:
            las2.write(s, **kw)
            write[key] = s.getvalue()
        except Exception as e:  # noqa
            write[key] = "ERROR " + err_class(e)
    s = io.StringIO()
    try:
        reread().to_csv(s)
        write["csv"] = s.getvalue().replace("\r\n", "\n")
    except Exception as e:  # noqa
        write["csv"] = "ERROR " + err_class(e)
    try:
        write["json"] = reread().json
    except Exception as e:  # noqa
        write["json"] = "ERROR " + err_class(e)
    return {
        "error": None,
        "sections": sections,
        "data": data,
        "index_unit": las.index_unit,
        "write": write,
    }


def py_dump(path, kwargs):
    try:
        las = lasio.read(path, **kwargs)
    except Exception as e:  # noqa
        return {"error": err_class(e)}
    return dump(las, reread=lambda: lasio.read(path, **kwargs))


def first_diff(a, b, path=""):
    if type(a) is not type(b):
        return f"{path}: {a!r} != {b!r}"
    if isinstance(a, dict):
        for k in list(a.keys()) + [k for k in b.keys() if k not in a]:
            if k not in a or k not in b:
                return f"{path}/{k}: missing on one side"
            d = first_diff(a[k], b[k], f"{path}/{k}")
            if d:
                return d
        return None
    if isinstance(a, list):
        if len(a) != len(b):
            return f"{path}: length {len(a)} != {len(b)}"
        for i, (x, y) in enumerate(zip(a, b)):
            d = first_diff(x, y, f"{path}[{i}]")
            if d:
                return d
        return None
    if a != b:
        if isinstance(a, str) and "\n" in a:
            la, lb = a.splitlines(), b.splitlines()
            for n, (x, y) in enumerate(zip(la, lb)):
                if x != y:
                    return f"{path} line {n + 1}: py={x!r} rs={y!r}"
            return f"{path}: line count {len(la)} != {len(lb)}"
        return f"{path}: py={a!r} rs={b!r}"
    return None


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(2)
    exe = sys.argv[1]
    verbose = "--verbose" in sys.argv
    json_out = None
    if "--json" in sys.argv:
        json_out = sys.argv[sys.argv.index("--json") + 1]
    files = []
    for root, _, names in os.walk(os.path.join("tests", "examples")):
        for n in sorted(names):
            if n.lower().endswith(".las"):
                files.append(os.path.join(root, n).replace("\\", "/"))
    files.sort()
    summary = {}
    for variant, kwargs in VARIANTS.items():
        out = subprocess.run(
            [exe, variant] + files, capture_output=True, check=True
        ).stdout.decode("utf-8")
        rs = json.loads(out)
        same, diffs = 0, []
        for f in files:
            py = py_dump(f, kwargs)
            d = first_diff(py, rs[f])
            if d is None:
                same += 1
            else:
                diffs.append((f, d))
        # Also count files that are identical apart from the JSON export,
        # where lasio-rs intentionally differs (integers are exported as
        # numbers, lasio emits null for numpy integers / raises on strings).
        no_json = 0
        for f in files:
            py = py_dump(f, kwargs) if any(f == d[0] for d in diffs) else None
            if py is None:
                no_json += 1
                continue
            r = json.loads(json.dumps(rs[f]))
            for side in (py, r):
                if isinstance(side.get("write"), dict):
                    side["write"].pop("json", None)
            if first_diff(py, r) is None:
                no_json += 1
        summary[variant] = {
            "files": len(files),
            "identical": same,
            "identical_ignoring_json": no_json,
            "diffs": diffs,
        }
        print(
            f"[{variant}] {same}/{len(files)} files identical "
            f"({no_json}/{len(files)} ignoring the JSON export)"
        )
        for f, d in diffs:
            print(f"    DIFF {f}" + (f"\n        {d}" if verbose else ""))
    if json_out:
        with open(json_out, "w") as fh:
            json.dump(summary, fh, indent=1)


if __name__ == "__main__":
    main()
