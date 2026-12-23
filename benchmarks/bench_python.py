#!/usr/bin/env python
"""Python lasio side of the benchmark.  Times inside the process (perf_counter).

Modes
  examples [--list FILE]   read every .las under tests/examples (recursively), or the
                           paths listed (one per line) in --list.  One repeat = all files once.
  read FILE                lasio.read(FILE)
  write FILE OUT           read FILE once (untimed), then time las.write(OUT) (path form:
                           lasio opens the file in text mode, writes, closes).
  writemany LIST OUTDIR    read every file in LIST once (untimed, parsed objects kept in memory),
                           then time writing all of them to OUTDIR/<index>.las (one output per
                           input, default options).  One repeat = all files written once.

--list / LIST entries may be repo-relative or ABSOLUTE paths (absolute ones are used as-is).
Files are reported in the JSON exactly as listed (slashes normalised), never re-based.

Common: --repeats N (default 7), --warmup N (default 1, untimed).  Prints one JSON object.
Only default lasio options are used.
"""
import argparse
import json
import os
import sys
import time

import lasio

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
EXAMPLES = os.path.join(REPO, "tests", "examples")


def find_examples():
    out = []
    for root, _dirs, files in os.walk(EXAMPLES):
        for n in files:
            if n.lower().endswith(".las"):
                out.append(os.path.join(root, n))
    return sorted(out)


def touch(las):
    """Force/verify the parsed data exists; return a cheap checksum-ish int."""
    d = las.data
    return int(d.shape[0]) * 1000003 + int(d.shape[1]) if getattr(d, "ndim", 0) == 2 else len(las.curves)


def read_list(path):
    """List file -> [(display, full)].  Absolute entries are used as-is; relative entries are
    repo-relative.  `display` is the entry as listed with '/' separators."""
    out = []
    with open(path, encoding="utf-8") as f:
        for l in f:
            l = l.strip()
            if l:
                out.append((l.replace("\\", "/"), l if os.path.isabs(l) else os.path.join(REPO, l)))
    return out


def read_examples(paths):
    """paths: [(display, full)] -> (ok displays, failed [{file, error}], sink)."""
    ok, failed, sink = [], [], 0
    for disp, p in paths:
        try:
            las = lasio.read(p)
            sink += touch(las)
            ok.append(disp)
        except Exception as e:  # noqa: BLE001 - we record any failure
            failed.append({"file": disp, "error": "%s: %s" % (type(e).__name__, str(e)[:200])})
    return ok, failed, sink


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["examples", "read", "write", "writemany"])
    ap.add_argument("args", nargs="*")
    ap.add_argument("--repeats", type=int, default=7)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--list", help="examples mode: file with one path per line")
    a = ap.parse_args()

    result = {"impl": "lasio", "version": lasio.__version__, "mode": a.mode, "repeats": a.repeats,
              "warmup": a.warmup}
    times = []
    if a.mode == "examples":
        if a.list:
            paths = read_list(a.list)
        else:
            paths = [(os.path.relpath(p, REPO).replace("\\", "/"), p) for p in find_examples()]
        result["n_files"] = len(paths)
        for i in range(a.warmup + a.repeats):
            t0 = time.perf_counter()
            ok, failed, _ = read_examples(paths)
            dt = time.perf_counter() - t0
            if i == 0:  # record outcome once (identical every pass)
                result["ok_files"] = ok
                result["failed"] = failed
            if i >= a.warmup:
                times.append(dt)
    elif a.mode == "writemany":
        lst, outdir = a.args[0], a.args[1]
        paths = read_list(lst)
        os.makedirs(outdir, exist_ok=True)
        objs, read_failed = [], []          # untimed: parse everything, keep objects in memory
        for k, (disp, p) in enumerate(paths):
            try:
                las = lasio.read(p)
                touch(las)
                objs.append((k, las))
            except Exception as e:  # noqa: BLE001
                read_failed.append({"file": disp, "error": type(e).__name__})
        outs = [(os.path.join(outdir, "%04d.las" % k), las) for k, las in objs]
        write_failed = []
        for i in range(a.warmup + a.repeats):
            t0 = time.perf_counter()
            bad = []
            for k, (out, las) in enumerate(outs):
                try:
                    las.write(out)      # opens, writes, closes inside the call
                except Exception as e:  # noqa: BLE001
                    bad.append({"index": k, "error": type(e).__name__})
            dt = time.perf_counter() - t0
            if i == 0:
                write_failed = bad
            if i >= a.warmup:
                times.append(dt)
        result.update(n_files=len(paths), n_objects=len(objs), read_failed=read_failed,
                      write_failed=write_failed, outdir=outdir,
                      out_bytes=sum(os.path.getsize(o) for o, _ in outs if os.path.exists(o)))
    elif a.mode == "read":
        path = a.args[0]
        result["file"] = path
        for i in range(a.warmup + a.repeats):
            t0 = time.perf_counter()
            las = lasio.read(path)
            s = touch(las)
            dt = time.perf_counter() - t0
            if i >= a.warmup:
                times.append(dt)
            result["rows"] = int(las.data.shape[0])
            result["curves"] = len(las.curves)
            del las
    else:
        path, out = a.args[0], a.args[1]
        result["file"], result["out"] = path, out
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        las = lasio.read(path)
        touch(las)
        for i in range(a.warmup + a.repeats):
            t0 = time.perf_counter()
            las.write(out)          # opens, writes, closes inside the call
            dt = time.perf_counter() - t0
            if i >= a.warmup:
                times.append(dt)
        result["out_bytes"] = os.path.getsize(out)
    result["seconds"] = times
    json.dump(result, sys.stdout)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
