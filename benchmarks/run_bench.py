#!/usr/bin/env python
"""Orchestrator: lasio (Python) vs lasio-rs speed / memory comparison.

Run with the benchmark venv's python from anywhere:
    .venv-bench\\Scripts\\python.exe benchmarks\\run_bench.py [--rust-bin PATH] [--repeats 7] ...

Steps: generate synthetic data if missing -> sanity check (check_equal.py, must pass) ->
env info + machine load -> examples probe (files failing in either library are excluded from
BOTH timings) -> workloads (each implementation runs in its own process, in-process timing,
1 untimed warm-up + N repeats, run in several interleaved rounds in alternating order) ->
cold end-to-end wall time (fresh process) -> peak memory -> load again -> results.json/table.md.
It does NOT build anything; build the Rust example first (see README.md).
"""
import argparse
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import kansas  # noqa: E402  (benchmarks/kansas.py: safety guard + list writer)
import memtools  # noqa: E402  (benchmarks/memtools.py: process-tree peak memory)

REPO = os.path.dirname(HERE)
DATA = os.path.join(HERE, "data")
OUT_DIR = os.path.join(DATA, "out")
RESULTS = os.path.join(HERE, "results")
IS_WIN = os.name == "nt"
SAMPLE = "tests/examples/sample.las"


# ----------------------------------------------------------------------------- helpers
def run(cmd, **kw):
    return subprocess.run(cmd, cwd=REPO, capture_output=True, text=True, **kw)


def find_rust_bin(arg):
    if arg:
        return os.path.abspath(arg)
    for name in ("lasio_bench.exe", "lasio_bench"):
        p = os.path.join(REPO, "target", "release", "examples", name)
        if os.path.exists(p):
            return p
    sys.exit("release binary not found; run: cargo build --release --example lasio_bench")


def stats(xs):
    xs = sorted(xs)
    return {"n": len(xs), "median": statistics.median(xs), "min": xs[0], "max": xs[-1],
            "mean": statistics.fmean(xs), "stdev": statistics.stdev(xs) if len(xs) > 1 else 0.0,
            "samples": xs}


def ps(cmd, timeout=60):
    try:
        p = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", cmd],
                           capture_output=True, text=True, timeout=timeout)
        return p.stdout.strip()
    except Exception as e:  # noqa: BLE001
        return "unavailable: %s" % e


def cpu_model():
    if IS_WIN:
        return ps("(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)")
    try:
        with open("/proc/cpuinfo") as f:
            for l in f:
                if l.lower().startswith("model name"):
                    return l.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor()


def ram_bytes():
    try:
        import psutil
        return psutil.virtual_memory().total
    except ImportError:
        pass
    if IS_WIN:
        import ctypes

        class MS(ctypes.Structure):
            _fields_ = [("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong),
                        ("ullTotalPhys", ctypes.c_ulonglong), ("ullAvailPhys", ctypes.c_ulonglong),
                        ("ullTotalPageFile", ctypes.c_ulonglong), ("ullAvailPageFile", ctypes.c_ulonglong),
                        ("ullTotalVirtual", ctypes.c_ulonglong), ("ullAvailVirtual", ctypes.c_ulonglong),
                        ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
        m = MS()
        m.dwLength = ctypes.sizeof(MS)
        ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m))
        return m.ullTotalPhys
    try:
        with open("/proc/meminfo") as f:
            return int(f.readline().split()[1]) * 1024
    except OSError:
        return None


def _json_or_text(s):
    try:
        return json.loads(s) if s else None
    except ValueError:
        return s


def power_info():
    """Power plan + AC/battery state (they affect clocks).  Best effort, never raises."""
    out = {}
    try:
        if IS_WIN:
            raw = run(["powercfg", "/getactivescheme"]).stdout.strip()
            out["power_plan_raw"] = raw
            out["power_plan"] = raw[raw.rfind("(") + 1:raw.rfind(")")] if "(" in raw else raw or None
            ps_status = ("Add-Type -AssemblyName System.Windows.Forms; "
                         "[System.Windows.Forms.SystemInformation]::PowerStatus | "
                         "Select-Object PowerLineStatus,BatteryChargeStatus,BatteryLifePercent | ConvertTo-Json -Compress")
            out["power_status"] = _json_or_text(ps(ps_status))      # PowerLineStatus: Online = on AC
            batt = ps("Get-CimInstance Win32_Battery | Select-Object -First 1 BatteryStatus,EstimatedChargeRemaining "
                      "| ConvertTo-Json -Compress")
            out["battery"] = _json_or_text(batt) or "no battery reported"   # BatteryStatus 1 = discharging, 2 = on AC
        else:
            base = "/sys/class/power_supply"
            ps_list = {}
            if os.path.isdir(base):
                for n in sorted(os.listdir(base)):
                    d = {}
                    for k in ("type", "online", "status", "capacity"):
                        try:
                            with open(os.path.join(base, n, k)) as f:
                                d[k] = f.read().strip()
                        except OSError:
                            pass
                    ps_list[n] = d
            out["power_supplies"] = ps_list
            try:
                with open("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor") as f:
                    out["cpu_governor"] = f.read().strip()
            except OSError:
                pass
    except Exception as e:  # noqa: BLE001
        out["error"] = "%s: %s" % (type(e).__name__, e)
    return out


def power_summary(p):
    s = p.get("power_status")
    line = ""
    if isinstance(s, dict):
        line = "AC (online)" if str(s.get("PowerLineStatus")) in ("Online", "1") else "on BATTERY / offline (%s)" % s.get("PowerLineStatus")
        if s.get("BatteryLifePercent") is not None:
            line += ", battery %s%%" % round(float(s["BatteryLifePercent"]) * 100)
    elif s:
        line = str(s)
    return "%s | %s" % (p.get("power_plan") or p.get("cpu_governor") or "plan unknown", line or "power source unknown")


def env_info(rust_bin):
    import numpy
    import lasio
    info = {
        "date": time.strftime("%Y-%m-%d %H:%M:%S %z"),
        "os": platform.platform(), "machine": platform.machine(),
        "cpu": cpu_model(), "logical_cores": os.cpu_count(),
        "ram_gb": round((ram_bytes() or 0) / 2**30, 1),
        "python": sys.version.split()[0], "python_exe": os.path.basename(sys.executable),
        "lasio": lasio.__version__, "numpy": numpy.__version__,
        "rustc": run(["rustc", "--version"]).stdout.strip() if shutil.which("rustc") else
        run([os.path.expanduser("~/.cargo/bin/rustc"), "--version"]).stdout.strip(),
        "rust_bin": os.path.relpath(rust_bin, REPO),
        "git_commit": run(["git", "rev-parse", "HEAD"]).stdout.strip(),
        "git_dirty": bool(run(["git", "status", "--porcelain", "--untracked-files=no"]).stdout.strip()),
    }
    try:
        import psutil
        info["physical_cores"] = psutil.cpu_count(logical=False)
    except ImportError:
        pass
    info.update(power_info())
    # Rust profile info is whatever Cargo.toml says for release (nothing custom unless set there)
    return info


def machine_load(label):
    """CPU utilisation over ~3 s and the busiest processes."""
    out = {"label": label}
    try:
        import psutil
        procs = list(psutil.process_iter(["name"]))
        for p in procs:
            try:
                p.cpu_percent(None)
            except psutil.Error:
                pass
        out["total_cpu_percent"] = psutil.cpu_percent(interval=3)
        top = []
        for p in procs:
            try:
                top.append((p.cpu_percent(None), p.info["name"], p.pid))
            except psutil.Error:
                pass
        top.sort(reverse=True)
        out["top_processes"] = [{"name": n, "cpu_percent": c, "pid": pid} for c, n, pid in top[:8]]
        out["source"] = "psutil"
    except ImportError:
        if IS_WIN:
            out["total_cpu_percent_samples"] = ps(
                "(Get-Counter '\\Processor(_Total)\\% Processor Time' -SampleInterval 1 -MaxSamples 3)"
                ".CounterSamples | ForEach-Object { [math]::Round($_.CookedValue,1) }").split()
            out["top_processes_by_cpu_time"] = ps(
                "Get-Process | Sort-Object CPU -Descending | Select-Object -First 8 Name,Id,"
                "@{n='CPUsec';e={[math]::Round($_.CPU,1)}} | Format-Table -HideTableHeaders | Out-String").splitlines()
            out["source"] = "powershell (CPUsec = cumulative CPU time, not current %)"
        else:
            out["loadavg"] = open("/proc/loadavg").read().strip() if os.path.exists("/proc/loadavg") else None
            out["top_processes"] = run(["ps", "-eo", "pcpu,comm", "--sort=-pcpu"]).stdout.splitlines()[:9]
            out["source"] = "ps"
    return out


def parse_json(p, what):
    if p.returncode != 0:
        raise RuntimeError("%s failed (rc=%s): %s" % (what, p.returncode, (p.stderr or "")[-600:]))
    return json.loads(p.stdout.strip().splitlines()[-1])


# ----------------------------------------------------------------------------- memory / cold
def measure_mem(cmd):
    """Peak working set / RSS in bytes = max over the launched process AND its descendants
    (the venv python.exe on Windows is a launcher whose child is the real interpreter).
    Returns (peak_bytes, per-process breakdown)."""
    return memtools.measure(cmd, cwd=REPO)


# ----------------------------------------------------------------------------- Kansas
def err_kind(msg):
    """Error text from a parse failure -> only the exception class (no file-derived text)."""
    head = (msg or "").split(":", 1)[0].strip()
    return head if head.isidentifier() else "error"


def kansas_stage(a, py, rust, results_dir):
    """Guard + header screen + probe both libraries + sanity check on the Kansas files.

    Returns a summary dict (names, counts and generic categories only - no file contents).  If
    usable, info["timed_list"] is a gitignored list file (absolute paths) of the files that both
    libraries parse, whose parsed data AND re-read written output agree."""
    info = {"requested_dir_tail": ("/".join(os.path.normpath(a.kansas_dir).replace("\\", "/").split("/")[-2:])
                                      if a.kansas_dir else "(none given)")}
    try:
        prep = kansas.prepare(a.kansas_dir, DATA)
    except kansas.KansasUnavailable as e:
        print(">> Kansas workloads SKIPPED: %s (%s)" % (e, info["requested_dir_tail"]), flush=True)
        info["skipped"] = str(e)
        return info
    kdir = prep["dir"]
    name = lambda p: kansas.short_name(kdir, p)  # noqa: E731
    disp_of = {p.replace("\\", "/"): p for p in prep["files"]}
    info.update(total_found=prep["total_found"], header_skipped=prep["skipped_header"],
                candidates=len(prep["files"]))
    print(">> Kansas: %d .las found, %d header-screened out (Howard/CrownQuest/Texas), %d candidates" % (
        prep["total_found"], len(prep["skipped_header"]), len(prep["files"])), flush=True)
    for s in prep["skipped_header"]:
        print("   header-skipped: %s (%s)" % (s["file"], s["reason"]), flush=True)
    if not prep["files"]:
        info["skipped"] = "no candidate files left after header screen"
        return info

    py_script = os.path.join(HERE, "bench_python.py")
    probe = ["examples", "--list", prep["list_path"], "--repeats", "0", "--warmup", "1"]
    print(">> Kansas probe: read every candidate once with each library (untimed) ...", flush=True)
    pp = parse_json(run([py, py_script] + probe), "kansas py probe")
    rp = parse_json(run([rust] + probe), "kansas rust probe")
    py_ok, rs_ok = set(pp["ok_files"]), set(rp["ok_files"])
    info["lasio_parsed"], info["lasio_rs_parsed"] = len(py_ok), len(rs_ok)
    info["lasio_failed"] = [{"file": name(disp_of[x["file"]]), "error": err_kind(x["error"])} for x in pp["failed"]]
    info["lasio_rs_failed"] = [{"file": name(disp_of[x["file"]]), "error": "error"} for x in rp["failed"]]
    for tag, lst in (("lasio", pp["failed"]), ("lasio-rs", rp["failed"])):
        for x in lst:       # console only (never stored): helps diagnosing
            print("   %s failed: %s - %s" % (tag, name(disp_of[x["file"]]), x["error"][:100]), flush=True)
    common = sorted(py_ok & rs_ok)
    info["parsed_by_both"] = len(common)
    cl = os.path.join(DATA, "kansas_common.txt")
    kansas.write_list(cl, [disp_of[d] for d in common])

    cj = os.path.join(results_dir, "check_kansas.json")
    print(">> Kansas sanity check on %d files parsed by both (read + write + re-read compare) ..." % len(common), flush=True)
    r = subprocess.run([py, os.path.join(HERE, "check_equal.py"), rust, "--list", cl, "--name-base", kdir, "--json", cj], cwd=REPO)
    if not os.path.exists(cj):
        raise RuntimeError("Kansas check produced no JSON (rc=%s)" % r.returncode)
    chk = json.load(open(cj))
    bad = [e for e in chk["results"] if e["status"] != "PASS"]
    info["check"] = {k: chk[k] for k in ("pass", "warn", "fail", "both_fail")}
    info["mismatch_excluded"] = [{"file": e["file"], "status": e["status"], "detail": e["detail"]} for e in bad]
    good = [os.path.join(kdir, e["file"].replace("/", os.sep)) for e in chk["results"] if e["status"] == "PASS"]
    tl = os.path.join(DATA, "kansas_timed.txt")
    kansas.write_list(tl, good)
    info.update(timed_list=tl, timed_files=len(good), timed_bytes=sum(os.path.getsize(p) for p in good))
    print(">> Kansas: %d files timed (%.1f MB); lasio parsed %d / failed %d, lasio-rs parsed %d / failed %d, "
          "%d excluded for data mismatch" % (len(good), info["timed_bytes"] / 1e6, len(py_ok), len(pp["failed"]),
                                             len(rs_ok), len(rp["failed"]), len(bad)), flush=True)
    return info


def memory_section(py, rust, sizes, mem_repeats, kinfo):
    """Peak memory rows: tiny baseline, biggest synthetic read, Kansas read (one pass)."""
    py_script = os.path.join(HERE, "bench_python.py")
    cases = [(SAMPLE, "baseline: tiny sample.las", ["read", SAMPLE])]
    big = "benchmarks/data/synth_%dmb.las" % max(sizes)
    cases.append((big, "read synthetic %d MB" % max(sizes), ["read", big]))
    if kinfo and kinfo.get("timed_list"):
        cases.append((None, "read Kansas (%d files, one pass; files are freed one by one)" % kinfo["timed_files"],
                      ["examples", "--list", kinfo["timed_list"]]))
    mem = []
    for f, label, args in cases:
        row = {"label": label, "file": f}
        for impl in ("lasio", "lasio-rs"):
            cmd = ([py, py_script] if impl == "lasio" else [rust]) + args + ["--repeats", "1", "--warmup", "0"]
            vals, procs = [], None
            for _ in range(mem_repeats):
                peak, pr = measure_mem(cmd)
                vals.append(peak)
                procs = procs or pr
            row[impl] = {"peak_bytes": vals, "median_mb": statistics.median(vals) / 2**20,
                         "processes_first_run": [{"exe": x["exe"], "peak_mb": round(x["peak_bytes"] / 2**20, 1)} for x in procs]}
        row["ratio"] = row["lasio"]["median_mb"] / row["lasio-rs"]["median_mb"]
        print(">> peak mem %s: lasio %.0f MB (procs %s), lasio-rs %.0f MB" % (
            label, row["lasio"]["median_mb"], row["lasio"]["processes_first_run"], row["lasio-rs"]["median_mb"]), flush=True)
        mem.append(row)
    return mem


# ----------------------------------------------------------------------------- main
def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--rust-bin", help="path to built lasio_bench example (default: find in target/release)")
    ap.add_argument("--repeats", type=int, default=7, help="timed repeats per invocation (default 7)")
    ap.add_argument("--rounds", type=int, default=2,
                    help="interleaved rounds per workload; samples are pooled (default 2)")
    ap.add_argument("--cold-repeats", type=int, default=5)
    ap.add_argument("--mem-repeats", type=int, default=3)
    ap.add_argument("--sizes-mb", default="1,10,100", help="synthetic sizes to benchmark (default 1,10,100)")
    ap.add_argument("--skip-wrapped", action="store_true")
    ap.add_argument("--skip-check", action="store_true", help="NOT recommended; results are unverified")
    ap.add_argument("--check-large-write", action="store_true",
                    help="also compare written output for the 100 MB file in the sanity check (slow)")
    ap.add_argument("--keep-outputs", action="store_true")
    ap.add_argument("--results-dir", default=RESULTS)
    ap.add_argument("--kansas-dir", default=kansas.DEFAULT_DIR,
                    help="real KGS Kansas .las folder, read IN PLACE (read-only). Skipped with a note if it "
                         "does not exist; refused if the path mentions howard/crownquest. Default: the "
                         "LASIO_BENCH_KANSAS_DIR environment variable, if set; otherwise Kansas is skipped")
    ap.add_argument("--no-kansas", action="store_true", help="skip the Kansas workloads")
    ap.add_argument("--mem-only", action="store_true",
                    help="only run: env, Kansas check (needed to pick the file set) and the peak-memory section; "
                         "writes results/memory_only.json and does not touch results.json")
    a = ap.parse_args()
    py = sys.executable
    rust = find_rust_bin(a.rust_bin)
    sizes = [int(s) for s in a.sizes_mb.split(",")]
    os.makedirs(a.results_dir, exist_ok=True)
    os.makedirs(OUT_DIR, exist_ok=True)

    # 1. data ---------------------------------------------------------------------
    manifest_p = os.path.join(DATA, "manifest.json")
    need = ["synth_%dmb.las" % s for s in sizes] + ([] if a.skip_wrapped or 10 not in sizes else ["synth_10mb_wrapped.las"])
    if not all(os.path.exists(os.path.join(DATA, n)) for n in need) or not os.path.exists(manifest_p):
        print(">> generating synthetic data ...", flush=True)
        r = subprocess.run([py, os.path.join(HERE, "gen_synthetic.py"), "--sizes-mb", a.sizes_mb], cwd=REPO)
        if r.returncode:
            sys.exit("data generation failed")
    manifest = json.load(open(manifest_p))

    # 2. sanity check -------------------------------------------------------------
    check = None
    if a.mem_only:
        print(">> --mem-only: skipping the synthetic/examples sanity check and all timing", flush=True)
    elif not a.skip_check:
        print(">> sanity check (lasio vs lasio-rs parsed data) ...", flush=True)
        cj = os.path.join(a.results_dir, "check_equal.json")
        cmd = [py, os.path.join(HERE, "check_equal.py"), rust, "--json", cj]
        if not a.check_large_write:
            cmd.append("--skip-large-write")
        r = subprocess.run(cmd, cwd=REPO)
        check = json.load(open(cj))
        if r.returncode:
            sys.exit("SANITY CHECK FAILED on synthetic data - not benchmarking. See %s" % cj)
        print(">> sanity check passed for all synthetic files.", flush=True)
    else:
        print("!! --skip-check given: results are NOT verified", flush=True)

    env = env_info(rust)
    load_before = machine_load("before")
    print(">> env:", json.dumps({k: env[k] for k in ("cpu", "python", "lasio", "rustc")}), flush=True)
    print(">> load before:", json.dumps(load_before)[:300], flush=True)
    print(">> power:", power_summary(env), flush=True)

    # 2b. Kansas (guard, probe, sanity check) ---------------------------------------------
    kinfo = None
    if a.no_kansas:
        print(">> Kansas workloads disabled (--no-kansas)", flush=True)
    else:
        kinfo = kansas_stage(a, py, rust, a.results_dir)

    if a.mem_only:
        mem = memory_section(py, rust, sizes, a.mem_repeats, kinfo)
        out = {"env": env, "kansas": kinfo and {k: v for k, v in kinfo.items() if k != "timed_list"}, "memory": mem}
        with open(os.path.join(a.results_dir, "memory_only.json"), "w") as f:
            json.dump(out, f, indent=1)
        print("\nwrote %s" % os.path.join(a.results_dir, "memory_only.json"))
        return 0

    # 3. examples probe -------------------------------------------------------------
    print(">> probing example files (untimed) ...", flush=True)
    pp = parse_json(run([py, os.path.join(HERE, "bench_python.py"), "examples", "--repeats", "0", "--warmup", "1"]), "py probe")
    rp = parse_json(run([rust, "examples", "--repeats", "0", "--warmup", "1"]), "rust probe")
    py_ok, rs_ok = set(pp["ok_files"]), set(rp["ok_files"])
    common = sorted(py_ok & rs_ok)
    # also drop files whose parsed data disagree (from the sanity check)
    mismatch = set()
    if check:
        mismatch = {e["file"] for e in check["results"] if e["status"] == "FAIL" and not e["synthetic"]}
    common = [f for f in common if f not in mismatch]
    list_path = os.path.join(DATA, "examples_common.txt")
    with open(list_path, "w") as f:
        f.write("\n".join(common) + "\n")
    examples_info = {
        "total": pp["n_files"], "timed_common": len(common),
        "lasio_failed": pp["failed"], "lasio_rs_failed": rp["failed"],
        "only_lasio_ok": sorted(py_ok - rs_ok), "only_lasio_rs_ok": sorted(rs_ok - py_ok),
        "data_mismatch_excluded": sorted(mismatch),
        "common_bytes": sum(os.path.getsize(os.path.join(REPO, f)) for f in common),
    }
    print(">> examples: %d total, %d parsed by both and timed; lasio failed %d, lasio-rs failed %d" % (
        pp["n_files"], len(common), len(pp["failed"]), len(rp["failed"])), flush=True)

    # 4. workloads -----------------------------------------------------------------
    py_script = os.path.join(HERE, "bench_python.py")

    def mk(impl, mode, files, outname=None):
        base = [py, py_script] if impl == "lasio" else [rust]
        cmd = base + [mode]
        if mode == "examples":
            cmd += ["--list", list_path]
        elif mode == "kread":           # read every timed Kansas file (list of ABSOLUTE paths)
            cmd = base + ["examples", "--list", files]
        elif mode == "kwrite":          # read all untimed, time writing all to OUT_DIR/kansas_{py|rs}
            cmd = base + ["writemany", files, os.path.join(OUT_DIR, "kansas_%s" % ("py" if impl == "lasio" else "rs"))]
        else:
            cmd += [files]
            if mode == "write":
                cmd += [os.path.join(OUT_DIR, "%s_%s" % ("py" if impl == "lasio" else "rs", outname))]
        return cmd + ["--repeats", str(a.repeats), "--warmup", "1"]

    workloads = [("read examples (%d files)" % len(common), "examples", None, None, "examples")]
    for s in sizes:
        workloads.append(("read synthetic %d MB" % s, "read", "benchmarks/data/synth_%dmb.las" % s, None, "read_%dmb" % s))
    for s in sizes:
        workloads.append(("write synthetic %d MB" % s, "write", "benchmarks/data/synth_%dmb.las" % s,
                          "synth_%dmb.las" % s, "write_%dmb" % s))
    if not a.skip_wrapped and 10 in sizes:
        workloads.append(("read synthetic 10 MB wrapped", "read", "benchmarks/data/synth_10mb_wrapped.las", None, "read_wrapped"))
    if kinfo and kinfo.get("timed_list"):
        n = kinfo["timed_files"]
        workloads.append(("read Kansas (%d files)" % n, "kread", kinfo["timed_list"], None, "read_kansas"))
        workloads.append(("write Kansas (%d files)" % n, "kwrite", kinfo["timed_list"], None, "write_kansas"))

    wl_results = []
    for wi, (title, mode, f, outname, key) in enumerate(workloads):
        print(">> workload: %s" % title, flush=True)
        samples = {"lasio": [], "lasio-rs": []}
        meta = {}
        for rnd in range(a.rounds):
            order = ["lasio", "lasio-rs"] if (rnd + wi) % 2 == 0 else ["lasio-rs", "lasio"]   # alternate order
            for impl in order:
                j = parse_json(run(mk(impl, mode, f, outname)), "%s %s" % (impl, title))
                samples[impl] += j["seconds"]
                if mode == "read":
                    meta[impl] = {"rows": j["rows"], "curves": j["curves"]}
                if mode == "write":
                    meta[impl] = {"out_bytes": j["out_bytes"]}
                if mode == "kread":
                    meta[impl] = {"parsed": len(j["ok_files"]), "failed": len(j["failed"])}
                    if j["failed"]:
                        sys.exit("%s failed on %d Kansas files that passed the probe - results invalid" % (impl, len(j["failed"])))
                if mode == "kwrite":
                    meta[impl] = {"objects": j["n_objects"], "out_bytes": j["out_bytes"],
                                  "read_failed": len(j["read_failed"]), "write_failed": j["write_failed"] if isinstance(j["write_failed"], int) else len(j["write_failed"])}
                    if meta[impl]["read_failed"] or meta[impl]["write_failed"] or j["n_objects"] != j["n_files"]:
                        sys.exit("%s: Kansas writemany had failures: %s - results invalid" % (impl, meta[impl]))
                print("   round %d %-9s median %.4fs  (min %.4f)" % (rnd + 1, impl, statistics.median(j["seconds"]), min(j["seconds"])), flush=True)
        if mode == "read" and meta["lasio"] != meta["lasio-rs"]:
            sys.exit("rows/curves differ between implementations for %s: %s" % (title, meta))
        if mode in ("write", "kwrite") and abs(meta["lasio"]["out_bytes"] - meta["lasio-rs"]["out_bytes"]) > 0.02 * meta["lasio"]["out_bytes"]:
            print("!! WARNING: output sizes differ by >2%%: %s" % meta, flush=True)
        if mode == "kread" and meta["lasio"]["parsed"] != meta["lasio-rs"]["parsed"]:
            sys.exit("parsed-file counts differ for %s: %s" % (title, meta))
        sp, sr = stats(samples["lasio"]), stats(samples["lasio-rs"])
        if mode == "examples":
            size = examples_info["common_bytes"]
        elif mode in ("kread", "kwrite"):
            size = kinfo["timed_bytes"]
        else:
            size = os.path.getsize(os.path.join(REPO, f))
        wl_results.append({"key": key, "title": title, "mode": mode, "input_bytes": size, "meta": meta,
                           "lasio": sp, "lasio-rs": sr,
                           "speedup_median": sp["median"] / sr["median"], "speedup_min": sp["min"] / sr["min"]})

    # 5. cold end-to-end -------------------------------------------------------------
    def cold(file_rel, label):
        t = {"lasio": [], "lasio-rs": []}
        for i in range(a.cold_repeats):
            order = ["lasio", "lasio-rs"] if i % 2 == 0 else ["lasio-rs", "lasio"]
            for impl in order:
                cmd = ([py, py_script] if impl == "lasio" else [rust]) + ["read", file_rel, "--repeats", "1", "--warmup", "0"]
                t0 = time.perf_counter()
                p = subprocess.run(cmd, cwd=REPO, capture_output=True, text=True)
                dt = time.perf_counter() - t0
                if p.returncode:
                    raise RuntimeError("cold run failed: %s" % p.stderr[-400:])
                t[impl].append(dt)
        sp, sr = stats(t["lasio"]), stats(t["lasio-rs"])
        print(">> cold %s: lasio median %.3fs, lasio-rs median %.3fs" % (label, sp["median"], sr["median"]), flush=True)
        return {"label": label, "file": file_rel, "lasio": sp, "lasio-rs": sr,
                "speedup_median": sp["median"] / sr["median"]}

    cold_results = []
    if 10 in sizes:
        cold_results.append(cold("benchmarks/data/synth_10mb.las", "fresh process, read synthetic 10 MB (incl. startup/import)"))
    cold_results.append(cold(SAMPLE, "fresh process, read tiny sample.las (startup baseline)"))

    # 6. peak memory --------------------------------------------------------------------
    mem = memory_section(py, rust, sizes, a.mem_repeats, kinfo)

    load_after = machine_load("after")
    print(">> load after:", json.dumps(load_after)[:300], flush=True)
    power_after = power_info()

    # 7. output --------------------------------------------------------------------------
    result = {"env": env, "load_before": load_before, "load_after": load_after, "power_after": power_after,
              "settings": {
        "repeats_per_invocation": a.repeats, "rounds": a.rounds, "warmup": 1, "cold_repeats": a.cold_repeats,
        "mem_repeats": a.mem_repeats}, "sanity_check": None if not check else
        {k: check[k] for k in ("pass", "warn", "fail", "both_fail")},
        "examples": examples_info, "kansas": kinfo and {k: v for k, v in kinfo.items() if k != "timed_list"},
        "workloads": wl_results, "cold": cold_results, "memory": mem,
        "synthetic": manifest}
    with open(os.path.join(a.results_dir, "results.json"), "w") as f:
        json.dump(result, f, indent=1)
    with open(os.path.join(a.results_dir, "table.md"), "w") as f:
        f.write(render(result))
    print("\nwrote %s and table.md" % os.path.join(a.results_dir, "results.json"))
    if not a.keep_outputs:
        shutil.rmtree(OUT_DIR, ignore_errors=True)
    return 0


def render(r):
    e = r["env"]
    L = []
    L.append("# lasio vs lasio-rs benchmark results\n")
    L.append("- Date: %s  |  git: `%s`%s" % (e["date"], e["git_commit"][:10], " (dirty)" if e["git_dirty"] else ""))
    L.append("- CPU: %s (%s logical cores), RAM %s GB, OS: %s" % (e["cpu"], e["logical_cores"], e["ram_gb"], e["os"]))
    L.append("- Python %s, lasio %s, numpy %s; %s (release build, default Cargo profile)" % (e["python"], e["lasio"], e["numpy"], e["rustc"]))
    L.append("- Power: %s (at start); %s (at end)" % (power_summary(e), power_summary(r.get("power_after") or {})))
    s = r["settings"]
    L.append("- Method: each implementation in its own process, in-process timing, 1 untimed warm-up + %d repeats per invocation, "
             "%d interleaved rounds (alternating order), samples pooled; default options on both sides; OS file cache warm.\n" % (s["repeats_per_invocation"], s["rounds"]))
    sc = r["sanity_check"]
    if sc:
        L.append("- Sanity check: %d PASS, %d WARN, %d FAIL, %d both-fail (see check_equal.json)\n" % (sc["pass"], sc["warn"], sc["fail"], sc["both_fail"]))
    L.append("## Speed (seconds; speedup = lasio / lasio-rs)\n")
    L.append("| Workload | Input | lasio median | lasio min | lasio-rs median | lasio-rs min | Speedup (median) | Speedup (min) | n (each) |")
    L.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    for w in r["workloads"]:
        L.append("| %s | %.1f MB | %.4f | %.4f | %.4f | %.4f | **%.1fx** | %.1fx | %d |" % (
            w["title"], w["input_bytes"] / 1e6, w["lasio"]["median"], w["lasio"]["min"], w["lasio-rs"]["median"],
            w["lasio-rs"]["min"], w["speedup_median"], w["speedup_min"], w["lasio"]["n"]))
    L.append("\n## Cold end-to-end wall time (fresh process, includes interpreter start / imports)\n")
    L.append("| Case | lasio median | lasio-rs median | Speedup | n |")
    L.append("|---|---:|---:|---:|---:|")
    for c in r["cold"]:
        L.append("| %s | %.3f s | %.3f s | %.1fx | %d |" % (c["label"], c["lasio"]["median"], c["lasio-rs"]["median"], c["speedup_median"], c["lasio"]["n"]))
    L.append("\n## Peak memory (peak working set on Windows / max RSS on Linux; max over the process tree, "
             "so the Windows venv launcher + real interpreter are covered)\n")
    L.append("| Case | lasio | lasio-rs | Ratio |")
    L.append("|---|---:|---:|---:|")
    for m in r["memory"]:
        L.append("| %s | %.0f MB | %.0f MB | %.1fx |" % (m["label"], m["lasio"]["median_mb"], m["lasio-rs"]["median_mb"], m["ratio"]))
    x = r["examples"]
    L.append("\n## Example files\n")
    L.append("%d files under tests/examples; %d parsed by both and were timed. lasio failed on %d, lasio-rs on %d "
             "(any file failing in either library is excluded from BOTH timings)." % (
                 x["total"], x["timed_common"], len(x["lasio_failed"]), len(x["lasio_rs_failed"])))
    for title, lst in (("lasio failed", x["lasio_failed"]), ("lasio-rs failed", x["lasio_rs_failed"])):
        if lst:
            L.append("\n%s:" % title)
            L += ["- `%s` - %s" % (i["file"], i["error"][:120]) for i in lst]
    if x["data_mismatch_excluded"]:
        L.append("\nParsed data differed (excluded): " + ", ".join("`%s`" % f for f in x["data_mismatch_excluded"]))
    k = r.get("kansas")
    L.append("\n## Kansas (KGS) files\n")
    if not k:
        L.append("Not run (--no-kansas).")
    elif k.get("skipped"):
        L.append("Skipped: %s (folder ...%s)." % (k["skipped"], k["requested_dir_tail"]))
    else:
        L.append("Real public KGS LAS files, read in place (folder ...%s). %d `.las` found; %d screened out by the "
                 "header guard (Howard/CrownQuest/Texas); %d candidates. lasio parsed %d (failed %d); lasio-rs parsed %d "
                 "(failed %d); %d parsed by both. Sanity check (read + write + re-read): %d PASS, %d excluded for "
                 "mismatch. **%d files (%.1f MB) were timed**; any file failing in either library or whose data differed "
                 "is excluded from BOTH timings. File names and counts only - no file content is stored here." % (
                     k["requested_dir_tail"], k["total_found"], len(k["header_skipped"]), k["candidates"],
                     k["lasio_parsed"], len(k["lasio_failed"]), k["lasio_rs_parsed"], len(k["lasio_rs_failed"]),
                     k["parsed_by_both"], k["check"]["pass"], len(k["mismatch_excluded"]),
                     k["timed_files"], k["timed_bytes"] / 1e6))
        for title, lst in (("header-screened out", [(s["file"], s["reason"]) for s in k["header_skipped"]]),
                           ("lasio failed", [(i["file"], i["error"]) for i in k["lasio_failed"]]),
                           ("lasio-rs failed", [(i["file"], i["error"]) for i in k["lasio_rs_failed"]]),
                           ("excluded for data mismatch", [(i["file"], "; ".join(i["detail"])) for i in k["mismatch_excluded"]])):
            if lst:
                L.append("\n%s:" % title)
                L += ["- `%s` - %s" % (n, why) for n, why in lst]
    L.append("\n## Machine load\n")
    for k in ("load_before", "load_after"):
        L.append("- %s: `%s`" % (k, json.dumps({a: b for a, b in r[k].items() if a != "label"})[:600]))
    return "\n".join(L) + "\n"


if __name__ == "__main__":
    sys.exit(main())
