#!/usr/bin/env python
"""Peak-memory measurement of a command *including all of its descendant processes*.

Why: on Windows the venv's `.venv-bench\\Scripts\\python.exe` is a small launcher that starts the
real interpreter as a CHILD process, so the peak working set of the Popen handle alone is the
launcher's (~5 MB).  We therefore measure the whole process tree and report the MAX of the
per-process peaks (not the sum: the launcher is tiny, and summing peaks that never coincide would
overstate).  The per-process breakdown is available via `measure()`.

Windows : poll a Toolhelp32 snapshot every ~2 ms while the command runs, keep an open handle to
          the root and to every descendant seen, and after everything exited read
          PeakWorkingSetSize of each handle (the counters of an exited process stay readable while
          a handle is open).  No psutil needed.
Linux   : poll /proc/<pid>/status VmHWM of the root and its descendants while running, and also
          take wait4()'s ru_maxrss of the root (covers waited descendants); max of all.
macOS   : wait4() ru_maxrss only (bytes); no launcher issue there.

CLI:  python benchmarks/memtools.py [--repeat N] -- CMD ARG...
"""
import json
import os
import subprocess
import sys
import time

IS_WIN = os.name == "nt"


# ----------------------------------------------------------------------------- Windows
def _win_measure(cmd, cwd):
    import ctypes
    from ctypes import wintypes

    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    VOIDP = ctypes.c_void_p

    class PMC(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                    ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                    ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                    ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t)]

    class PE32(ctypes.Structure):
        _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD),
                    ("th32ProcessID", wintypes.DWORD), ("th32DefaultHeapID", ctypes.c_size_t),
                    ("th32ModuleID", wintypes.DWORD), ("cntThreads", wintypes.DWORD),
                    ("th32ParentProcessID", wintypes.DWORD), ("pcPriClassBase", ctypes.c_long),
                    ("dwFlags", wintypes.DWORD), ("szExeFile", ctypes.c_wchar * 260)]

    k32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
    k32.CreateToolhelp32Snapshot.restype = VOIDP
    k32.Process32FirstW.argtypes = [VOIDP, ctypes.POINTER(PE32)]
    k32.Process32FirstW.restype = wintypes.BOOL
    k32.Process32NextW.argtypes = [VOIDP, ctypes.POINTER(PE32)]
    k32.Process32NextW.restype = wintypes.BOOL
    k32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    k32.OpenProcess.restype = VOIDP
    k32.CloseHandle.argtypes = [VOIDP]
    k32.CloseHandle.restype = wintypes.BOOL
    k32.K32GetProcessMemoryInfo.argtypes = [VOIDP, ctypes.POINTER(PMC), wintypes.DWORD]
    k32.K32GetProcessMemoryInfo.restype = wintypes.BOOL
    INVALID = VOIDP(-1).value

    def snapshot():
        """{pid: (ppid, exe)} of all processes right now."""
        h = k32.CreateToolhelp32Snapshot(0x2, 0)   # TH32CS_SNAPPROCESS
        out = {}
        if h in (None, INVALID):
            return out
        try:
            e = PE32()
            e.dwSize = ctypes.sizeof(PE32)
            ok = k32.Process32FirstW(h, ctypes.byref(e))
            while ok:
                out[e.th32ProcessID] = (e.th32ParentProcessID, e.szExeFile)
                ok = k32.Process32NextW(h, ctypes.byref(e))
        finally:
            k32.CloseHandle(h)
        return out

    def open_pid(pid):
        # QUERY_INFORMATION | VM_READ, falling back to QUERY_LIMITED_INFORMATION
        return k32.OpenProcess(0x0410, False, pid) or k32.OpenProcess(0x1000, False, pid)

    p = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    root_handle = int(p._handle)    # Popen's own handle (not closed by us); valid even if the process is already gone
    handles = {p.pid: (root_handle, os.path.basename(cmd[0]))}
    try:
        while p.poll() is None:
            snap = snapshot()
            changed = True
            while changed:                      # add descendants of everything tracked so far
                changed = False
                for pid, (ppid, exe) in snap.items():
                    if ppid in handles and pid not in handles and pid != ppid:
                        handles[pid] = (open_pid(pid), exe)
                        changed = True
            time.sleep(0.002)
        procs = []
        for pid, (h, exe) in handles.items():
            if not h:
                continue
            pmc = PMC()
            pmc.cb = ctypes.sizeof(PMC)
            if k32.K32GetProcessMemoryInfo(h, ctypes.byref(pmc), pmc.cb):
                procs.append({"pid": pid, "exe": exe, "peak_bytes": int(pmc.PeakWorkingSetSize)})
        if not procs:
            raise OSError("could not read memory counters of any process in the tree")
    finally:
        for pid, (h, _) in handles.items():
            if h and pid != p.pid:      # the root handle belongs to Popen
                k32.CloseHandle(h)
    if p.returncode != 0:
        raise RuntimeError("command failed under memory measurement (rc=%s): %s" % (p.returncode, cmd))
    return max(x["peak_bytes"] for x in procs), procs


# ----------------------------------------------------------------------------- POSIX
def _children(pid):
    out = []
    try:
        for t in os.listdir("/proc/%d/task" % pid):
            with open("/proc/%d/task/%s/children" % (pid, t)) as f:
                out += [int(x) for x in f.read().split()]
    except (OSError, ValueError):
        pass
    return out


def _vmhwm(pid):
    try:
        with open("/proc/%d/status" % pid) as f:
            for line in f:
                if line.startswith("VmHWM:"):
                    return int(line.split()[1]) * 1024
    except OSError:
        pass
    return 0


def _posix_measure(cmd, cwd):
    p = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    seen = {p.pid: 0}
    use_proc = os.path.isdir("/proc/%d" % p.pid)
    while True:
        pid, status, ru = os.wait4(p.pid, os.WNOHANG)
        if pid == p.pid:
            break
        if use_proc:
            stack = [p.pid]
            while stack:
                q = stack.pop()
                seen[q] = max(seen.get(q, 0), _vmhwm(q))
                stack += _children(q)
        time.sleep(0.005)
    if os.waitstatus_to_exitcode(status) != 0:
        raise RuntimeError("command failed under memory measurement: %s" % cmd)
    mult = 1 if sys.platform == "darwin" else 1024
    seen[p.pid] = max(seen[p.pid], int(ru.ru_maxrss) * mult)   # includes waited descendants
    procs = [{"pid": k, "exe": os.path.basename(cmd[0]) if k == p.pid else "child", "peak_bytes": v}
             for k, v in seen.items()]
    return max(seen.values()), procs


# ----------------------------------------------------------------------------- public API
def measure(cmd, cwd=None):
    """Run cmd; return (peak_bytes_max_over_process_tree, [per-process {pid, exe, peak_bytes}])."""
    return _win_measure(cmd, cwd) if IS_WIN else _posix_measure(cmd, cwd)


def peak_rss(cmd, cwd=None):
    """Peak working set / RSS in bytes: max over the launched process and all its descendants."""
    return measure(cmd, cwd)[0]


if __name__ == "__main__":
    argv = sys.argv[1:]
    n = 1
    if argv[:1] == ["--repeat"]:
        n, argv = int(argv[1]), argv[2:]
    if argv[:1] == ["--"]:
        argv = argv[1:]
    if not argv:
        sys.exit(__doc__)
    runs = [measure(argv) for _ in range(n)]
    print(json.dumps({"peak_mb": [round(r[0] / 2**20, 1) for r in runs],
                      "processes_of_last_run": [{"pid": x["pid"], "exe": x["exe"],
                                                 "peak_mb": round(x["peak_bytes"] / 2**20, 1)} for x in runs[-1][1]]}))
