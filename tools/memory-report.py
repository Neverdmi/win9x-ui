#!/usr/bin/env python3
"""Read-only Linux memory report; not a resident desktop process."""
import argparse
from pathlib import Path

# Linux comm names may be truncated; /proc/PID/exe provides the complete name.
PROGRAMS = {
    "winui", "win31-framed-wm", "win31-host-wm", "progman-group", "chooser-native",
    "winfile-native", "taskman-native", "control-panel", "control-keyboard",
    "accessory-clock", "accessory-notepad", "accessory-calc", "printman-native",
    "clipboard-native", "accessory-calendar", "accessory-cardfile", "charmap-native",
    "packager-native", "pbrush-native", "recorder-native", "sysedit-native",
    "terminal-native", "tutor-native", "write-native", "winmine-native",
    "solitaire-native", "wallpaper-native",
}
DISPLAY_SERVERS = {"Xorg", "X", "Xvfb", "Xephyr"}


def values(path):
    result = {}
    for line in path.read_text().splitlines():
        key, sep, rest = line.partition(":")
        if sep:
            fields = rest.split()
            if fields and fields[0].isdigit():
                result[key] = int(fields[0])
    return result


def process(pid, proc):
    try:
        status = values(proc / "status")
        comm = (proc / "comm").read_text().strip()
    except (OSError, ValueError):
        return None
    try:
        exe = (proc / "exe").readlink().name.removesuffix(" (deleted)")
    except OSError:
        # Restricted /proc entries and kernel threads still have a name/RSS.
        # Do not silently omit other users' processes from the system overview.
        exe = comm
    category = None
    if exe in PROGRAMS:
        category = "WinUI"
    elif exe in DISPLAY_SERVERS:
        category = "X server"
    elif exe.startswith("python"):
        # Read only Python process argv; classify the existing session runner,
        # never display arguments or environment variables.
        try:
            args = (proc / "cmdline").read_bytes().split(b"\0", 3)
        except OSError:
            args = []
        if len(args) > 1 and args[1].endswith(b"/tools/run-session.py"):
            category = "WinUI"
            exe = "session supervisor (Python)"
    return {"pid": pid, "parent": status.get("PPid"), "exe": exe,
            "rss": status.get("VmRSS"), "category": category, "path": proc}


def memory(row):
    try:
        rollup = values(row["path"] / "smaps_rollup")
        row["pss"] = rollup.get("Pss")
        row["private"] = (sum(rollup.get(k, 0) for k in ("Private_Clean", "Private_Dirty"))
                          if "Private_Clean" in rollup or "Private_Dirty" in rollup else None)
    except (OSError, ValueError):
        # Some older kernels do not expose smaps_rollup. Sum individual
        # mapping entries instead, without retaining the entire file.
        totals = {}
        try:
            with (row["path"] / "smaps").open() as mappings:
                for line in mappings:
                    key, sep, rest = line.partition(":")
                    if sep and key in ("Pss", "Private_Clean", "Private_Dirty"):
                        fields = rest.split()
                        if fields and fields[0].isdigit():
                            totals[key] = totals.get(key, 0) + int(fields[0])
            row["pss"] = totals.get("Pss")
            row["private"] = (totals.get("Private_Clean", 0) + totals.get("Private_Dirty", 0)
                              if "Private_Clean" in totals or "Private_Dirty" in totals else None)
        except (OSError, ValueError):
            row["pss"] = row["private"] = None
    return row


def mib(kib):
    return f"{kib / 1024:8.1f}" if kib is not None else "     n/a"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--children", action="store_true",
                    help="include descendants such as the shell launched by Terminal")
    ap.add_argument("--system", action="store_true",
                    help="show the largest other processes, kernel memory and cache")
    args = ap.parse_args()
    proc = Path("/proc")
    stats = values(proc / "meminfo")
    total, avail = stats.get("MemTotal"), stats.get("MemAvailable")
    if total is not None and avail is not None:
        print(f"Debian total: {mib(total).strip()} MiB  available: {mib(avail).strip()} MiB"
              f"  used: {mib(total-avail).strip()} MiB")
    rows = {}
    for p in proc.iterdir():
        if p.name.isdigit():
            row = process(int(p.name), p)
            if row is not None:
                rows[row["pid"]] = row
    if args.children:
        owners = {r["pid"] for r in rows.values() if r["category"] == "WinUI"}
        while True:
            new = [r for r in rows.values() if r["parent"] in owners and r["pid"] not in owners]
            if not new:
                break
            for row in new:
                owners.add(row["pid"])
                if row["category"] is None:
                    row["category"] = "WinUI child"
    chosen = [memory(r) for r in rows.values() if r["category"]]
    if args.system:
        print("\nLinux memory breakdown (these fields overlap; do not add them):")
        for field, label in (
            ("MemFree", "Completely free"), ("MemAvailable", "Available for apps"),
            ("Cached", "File cache"), ("Buffers", "Block buffers"),
            ("SReclaimable", "Reclaimable slab"), ("SUnreclaim", "Unreclaimable slab"),
            ("PageTables", "Page tables"), ("KernelStack", "Kernel stacks"),
            ("Shmem", "Shared memory"), ("AnonPages", "Anonymous process pages"),
        ):
            if field in stats:
                print(f"  {label:23} {mib(stats[field])} MiB")
        if "SwapTotal" in stats and "SwapFree" in stats:
            print(f"  {'Swap used':23} {mib(stats['SwapTotal'] - stats['SwapFree'])} MiB")
    print("\nProcess                             PID     RSS MiB  PSS MiB    Private MiB")
    for row in sorted(chosen,key=lambda r:(r["category"],-(r["rss"] or 0))):
        print(f'{row["exe"][:30]:30} {row["pid"]:7} {mib(row["rss"])} {mib(row["pss"])} {mib(row["private"])}')
    ui = [r for r in chosen if r["category"].startswith("WinUI")]
    x = [r for r in chosen if r["category"] == "X server"]
    print("\nCategory totals (RSS double-counts shared memory; PSS is preferred):")
    for title, group in (("WinUI",ui),("X server(s)",x),("Combined",ui+x)):
        rss = sum(r["rss"] or 0 for r in group)
        pss = sum(r["pss"] for r in group) if group and all(r["pss"] is not None for r in group) else None
        print(f"{title:14} RSS {mib(rss)} MiB  PSS {mib(pss)} MiB")
    if args.system:
        # Other processes, including other users' visible processes, are not
        # WinUI. Report PSS where readable, never substitute RSS for missing PSS.
        others = [memory(r) for r in rows.values() if not r["category"] and r["rss"]]
        measured = [r for r in others if r["pss"] is not None]
        print("\nOther processes (largest RSS; not WinUI/X server):")
        print("Process                             PID     RSS MiB  PSS MiB    Private MiB")
        for row in sorted(others, key=lambda r: -(r["rss"] or 0))[:15]:
            print(f'{row["exe"][:30]:30} {row["pid"]:7} {mib(row["rss"])} {mib(row["pss"])} {mib(row["private"])}')
        print(f"Other readable process PSS: {mib(sum(r['pss'] for r in measured) if measured else None)} MiB"
              f" ({len(measured)}/{len(others)} processes with RSS; lower bound).")
        print("MemTotal minus MemAvailable is system-wide, not the sum of process PSS.")
    print("All matching processes visible to this account are included. "
          "Unavailable PSS is not estimated.")


if __name__ == "__main__":
    main()