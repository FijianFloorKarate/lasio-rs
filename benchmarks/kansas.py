#!/usr/bin/env python
"""Kansas (KGS) workload preparation: safety guard + header screen + list-file writer.

The Kansas folder is read IN PLACE and read-only: nothing is copied, moved or modified.  Only
absolute paths are written (to benchmarks/data/, gitignored).

Guards
  * the folder path must not contain "howard" or "crownquest" (case-insensitive) -> refuse;
  * the first HEADER_LINES lines of every file are scanned; a file whose header mentions Howard,
    CrownQuest or Texas is skipped and listed (by file name + the matched keyword only).

Usage:  python benchmarks/kansas.py [--kansas-dir PATH]   (default: $LASIO_BENCH_KANSAS_DIR)   (prints a summary, writes the list)
"""
import argparse
import os
import re
import sys

# No built-in folder: pass --kansas-dir PATH or set the environment variable
# LASIO_BENCH_KANSAS_DIR (see benchmarks/README.md). None = Kansas workloads are skipped.
DEFAULT_DIR = os.environ.get("LASIO_BENCH_KANSAS_DIR") or None
HEADER_LINES = 60
BAD_PATH_WORDS = ("howard", "crownquest")
BAD_HEADER = re.compile(r"howard|crown\s*quest|texas", re.IGNORECASE)


class KansasUnavailable(Exception):
    pass


def check_dir(path):
    low = path.lower()
    for w in BAD_PATH_WORDS:
        if w in low:
            raise KansasUnavailable("refusing: path contains %r" % w)
    if not os.path.isdir(path):
        raise KansasUnavailable("folder not found")


def header_hit(path):
    """Return the matched keyword (lower-case) if the first HEADER_LINES lines mention a
    forbidden word, else None.  Only the keyword is returned, never file content."""
    try:
        with open(path, "rb") as f:
            for _ in range(HEADER_LINES):
                line = f.readline()
                if not line:
                    break
                m = BAD_HEADER.search(line.decode("latin-1"))
                if m:
                    return re.sub(r"\s+", "", m.group(0).lower())
    except OSError as e:
        return "unreadable(%s)" % type(e).__name__
    return None


def prepare(kansas_dir, data_dir):
    """Validate the folder, screen headers, write benchmarks/data/kansas_all.txt (absolute paths).

    Returns dict: dir, files (absolute paths kept), skipped_header [{file, reason}], list_path,
    total_found, total_bytes.  Raises KansasUnavailable if the folder must not / cannot be used."""
    if not kansas_dir:
        raise KansasUnavailable("no Kansas folder given (use --kansas-dir or set LASIO_BENCH_KANSAS_DIR)")
    kansas_dir = os.path.abspath(kansas_dir)
    check_dir(kansas_dir)
    found = []
    for root, _d, names in os.walk(kansas_dir):
        for n in names:
            if n.lower().endswith(".las"):
                found.append(os.path.join(root, n))
    found.sort()
    if not found:
        raise KansasUnavailable("no .las files in folder")
    kept, skipped = [], []
    for p in found:
        hit = header_hit(p)
        if hit:
            skipped.append({"file": os.path.relpath(p, kansas_dir).replace("\\", "/"), "reason": hit})
        else:
            kept.append(p)
    os.makedirs(data_dir, exist_ok=True)
    list_path = os.path.join(data_dir, "kansas_all.txt")
    write_list(list_path, kept)
    return {"dir": kansas_dir, "files": kept, "skipped_header": skipped, "list_path": list_path,
            "total_found": len(found), "total_bytes": sum(os.path.getsize(p) for p in kept)}


def write_list(path, files):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(files) + "\n")


def short_name(kansas_dir, p):
    return os.path.relpath(p, kansas_dir).replace("\\", "/")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--kansas-dir", default=DEFAULT_DIR)
    a = ap.parse_args()
    here = os.path.dirname(os.path.abspath(__file__))
    try:
        r = prepare(a.kansas_dir, os.path.join(here, "data"))
    except KansasUnavailable as e:
        sys.exit("Kansas workloads unavailable: %s" % e)
    print("%d .las files found, %d usable (%.1f MB), %d skipped by header screen" % (
        r["total_found"], len(r["files"]), r["total_bytes"] / 1e6, len(r["skipped_header"])))
    for s in r["skipped_header"]:
        print("  skipped %s (%s)" % (s["file"], s["reason"]))
    print("list written to", r["list_path"])
