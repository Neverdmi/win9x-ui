#!/usr/bin/env python3
"""Create WinUI's local resource-backed session, or build with standard Cargo."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

REPO = Path(__file__).resolve().parents[1]

def outside(path, source):
    path = path.resolve()
    if path == REPO or REPO in path.parents or path == source or source in path.parents:
        raise ValueError("private output must be outside both resource tree and Git repository")
    return path

def execute(args):
    subprocess.run(args, cwd=REPO, check=True)

def write_new(path,data):
    with path.open("x",encoding="utf8",newline="\n") as f:f.write(data)
def export_session(out):
    # One-time migration preserves all old session files and launch maps.
    dest=out/"session.tsv"
    if dest.is_file():return
    path=out/"session.json"
    with path.open("rb") as f:data=f.read(262145)
    if len(data)>262144:raise ValueError("session.json is too large")
    obj=json.loads(data.decode("utf8"))
    if not isinstance(obj,dict) or set(obj)!={"wm","apps"} or not isinstance(obj["apps"],list) or not 1<=len(obj["apps"])<=32:
        raise ValueError("invalid session.json")
    rows=[]
    for kind,argv in [("wm",obj["wm"])]+[("app",v) for v in obj["apps"]]:
        if not isinstance(argv,list) or not 1<=len(argv)<=128 or not all(isinstance(a,str) and a and not any(c in a for c in "\t\r\n\0") for a in argv):
            raise ValueError("invalid session command")
        rows.append("\t".join([kind,*argv]))
    data="winui-session-v1\n"+"\n".join(rows)+"\n"
    if len(data.encode("utf8"))>262144:raise ValueError("session.tsv too large")
    with tempfile.NamedTemporaryFile(mode="w",encoding="utf8",newline="\n",dir=out,delete=False) as f:
        tmp=Path(f.name)
        try:
            f.write(data);f.flush()
        except Exception:
            tmp.unlink(missing_ok=True);raise
    try:os.replace(tmp,dest)
    finally:tmp.unlink(missing_ok=True)
def session(source,out,bindir,export_existing=False):
    if export_existing:
        export_session(out)
        return
    if any(b in str(bindir) for b in ("\n","\t","\r")):raise ValueError("invalid binary directory")
    bindir=bindir.resolve()
    def b(name):
        p=bindir/name
        if not p.is_file() or not os.access(p,os.X_OK):raise ValueError(f"missing native executable {p}")
        return str(p)
    pm=source/"core/shell/progman";control=source/"core/shell/control"
    wfile=source/"core/shell/winfile";task=source/"core/shell/taskman"
    clock=source/"apps/clock";np=source/"apps/notepad";printing=source/"core/shell/printman"
    clip=source/"apps/clipbrd";calc=source/"apps/calc";driver=source/"drivers/display/4plane/rc_med"
    items=[
        ("File Manager",wfile/"WINFILE.ICO",[b("winfile-native"),str(wfile)]),
        ("Task Manager",pm/"PROGMAN.ICO",[b("taskman-native"),str(task/"TASKMAN.H"),str(task/"messages/usa/TASKMAN.RC")]),
        ("Control Panel",source/"core/shell/cpl/CPL.ICO",[b("control-panel"),str(source),"--x11",b("control-keyboard")]),
        ("Clock",clock/"CLOCK.ICO",[b("accessory-clock"),str(clock/"CLOCKDAT.ASM"),str(clock/"messages/usa/CLOCK.RC")]),
        ("Notepad",np/"NOTEPAD.ICO",[b("accessory-notepad"),str(np/"messages/usa/NOTEPAD.RC"),"--input",str(out/"files/Notes.txt"),"--out",str(out/"new-note.txt")]),
        ("Print Manager",printing/"PRINTMAN.ICO",[b("printman-native"),str(printing/"SPOOLER.H"),str(printing/"SPOOLIDS.H"),str(printing/"messages/usa/SPOOLER.RC")]),
        ("Clipboard Viewer",clip/"CLIPBRD.ICO",[b("clipboard-native"),str(clip/"CLIPBRD.H"),str(clip/"messages/usa/CLIPBRD.RC")]),
        ("Keyboard",control/"KEYBD.ICO",[b("control-keyboard"),str(control/"CONTROL.H"),str(control/"messages/usa/CONTROL.RC"),"--x11"]),
        ("Calculator",calc/"CALC.ICO",[b("accessory-calc"),str(calc/"messages/usa/CALC.RC"),str(calc/"messages/usa/CALC.DLG")]),
    ]
    # Main and independent Accessories/Games/Desktop group windows;
    # original multi-document window management is not yet ported.
    extra=lambda name: source/"apps"/name
    groups=[("Main","20,20",items[:3]+[items[5],items[6],items[7]]+[
        ("Terminal",extra("terminal")/"TERMINAL.ICO",[b("terminal-native"),str(extra("terminal")/"messages/usa/DYNACOMM.RC")]),
        ("Recorder",extra("recorder")/"RECORDER.ICO",[b("recorder-native"),str(extra("recorder")/"messages/usa/RECORDER.RC")]),
        ("Packager",extra("packager")/"PACKAGER.ICO",[b("packager-native"),str(extra("packager"))]),
        ("SysEdit",extra("sysedit")/"NOTE300.ICO",[b("sysedit-native"),str(extra("sysedit"))]),
    ]),("Accessories","460,20",[items[3],items[4],items[8],
        ("Write",extra("write")/"WRITE.ICO",[b("write-native"),str(extra("write")),"--input",str(out/"files/Notes.txt"),"--out",str(out/"new-write-export.txt")]),
        ("Calendar",extra("calendar")/"CALENDAR.ICO",[b("accessory-calendar"),str(extra("calendar")/"messages/usa/CALENDAR.RC"),str(extra("calendar")/"CAL.H")]),
        ("Cardfile",extra("cardfile")/"CARDFILE.ICO",[b("accessory-cardfile"),str(extra("cardfile")/"messages/usa/CARDFILE.RC"),str(extra("cardfile")/"CARDFILE.H")]),
        ("Character Map",extra("charmap")/"CHARMAP.ICO",[b("charmap-native"),str(extra("charmap")),"--x11"]),
        ("Paintbrush",extra("pbrush")/"PBRUSH.ICO",[b("pbrush-native"),str(extra("pbrush"))]),
        ("Windows Tutorial",extra("tutor")/"WINTUTOR.ICO",[b("tutor-native"),str(extra("tutor")),"--x11"]),
    ]),("Games","20,370",[
        ("Minesweeper",extra("games/winmine")/"bmp/WINMINE.ICO",[b("winmine-native"),str(extra("games/winmine"))]),
        ("Solitaire",extra("games/sol")/"SOL.ICO",[b("solitaire-native"),str(extra("games/sol"))]),
    ]),("Desktop","460,370",[
        ("Wallpaper Preview",control/"DESKTOP.ICO",[b("wallpaper-native"),str(extra("wallpape"))]),
    ])]
    match=re.search(r"(?m)^\s*#define\s+IDM_NEW\s+(\d+)\b",(pm/"PROGMAN.H").read_text(encoding="latin1"))
    if not match or not 0<=int(match.group(1))<=65535: raise ValueError("missing or invalid IDM_NEW in local header")
    menu=[match.group(1),b("chooser-native"),str(pm/"PROGMAN.H"),str(pm/"PMDLG.H"),str(pm/"messages/usa/PROGMAN.DLG")]
    all_rows=[menu]+[argv for _,_,group in groups for _,_,argv in group]
    if any(any(c in a for c in "\t\r\n") for row in all_rows for a in row):
        raise ValueError("local paths must not contain TSV separators")
    out.mkdir(parents=True,exist_ok=False)
    (out/"files").mkdir();(out/"files"/"Programs").mkdir()
    write_new(out/"files/Notes.txt","Native Linux Win31 session scratch folder.\n")
    write_new(out/"Program.menu.tsv","\t".join(menu)+"\n")
    cfg={"wm":[b("win31-framed-wm"),str(driver/"CONFIG.ASM"),str(driver/"RC_MED.RC")],"apps":[]}
    for title,pos,group in groups:
        grp=out/(title+".grp");launch_file=out/(title+".launch.tsv")
        cmd=[sys.executable,str(REPO/"tools/prepare-progman-group-file.py"),str(grp),title]
        launch=[]
        for i,(label,icon,argv) in enumerate(group):
            cmd+=["--item",str(i),label,str(icon)]
            launch.append([str(i),*argv])
        execute(cmd)
        write_new(launch_file,"".join("\t".join(row)+"\n" for row in launch))
        cfg["apps"].append([b("progman-group"),str(grp),str(pm/"PMITEM.ICO"),"--icon-root",str(source),
            "--launch-map",str(launch_file),"--menu",str(pm/"messages/usa/PROGMAN.RC"),"--header",str(pm/"PROGMAN.H"),
            "--menu-launch-map",str(out/"Program.menu.tsv"),"--position",pos])
    write_new(out/"session.json",json.dumps(cfg,indent=2)+"\n")
    export_session(out)
    print("Private session manifest:",out/"session.json", "groups",len(groups), "items",sum(len(g) for _,_,g in groups))
def build(out, plan=False):
    cmd = ["cargo", "build", "--locked", "--release", "--target-dir", str(out / "cargo-target")]
    if plan:
        print(json.dumps(cmd)); return
    out.mkdir(parents=True, exist_ok=True)
    execute(cmd)
    with (REPO / "Cargo.toml").open("rb") as f:
        import tomllib
        bins = [entry["name"] for entry in tomllib.load(f).get("bin", [])]
    dest = out / "bin"
    dest.mkdir(exist_ok=True)
    for name in bins:
        path = out / "cargo-target" / "release" / name
        if not path.is_file():
            raise ValueError(f"missing compiled executable {path}")
        fd, tmp = tempfile.mkstemp(prefix=f".{name}-", dir=dest)
        os.close(fd)
        try:
            shutil.copy2(path, tmp)
            os.replace(tmp, dest / name)
        finally:
            Path(tmp).unlink(missing_ok=True)
    print(f"Native Rust build complete: {len(bins)} components")

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    sp = ap.add_subparsers(dest="mode", required=True)
    bp = sp.add_parser("build", help="compatibility wrapper; prefer cargo build --locked --release")
    bp.add_argument("source", type=Path, help="resource directory (retained for compatibility)")
    bp.add_argument("private", type=Path)
    bp.add_argument("--plan", action="store_true")
    bp.add_argument("--resume", action="store_true", help="Cargo automatically reuses completed work")
    ep = sp.add_parser("session")
    ep.add_argument("source", type=Path); ep.add_argument("private", type=Path); ep.add_argument("bin_dir", type=Path)
    ep.add_argument("--export-existing", action="store_true")
    a = ap.parse_args(); src = a.source.resolve()
    if not (src / "core/shell/progman/PROGMAN.H").is_file():
        ap.error("not a WinUI resource directory")
    try:
        out = outside(a.private, src)
        if a.mode == "build": build(out, a.plan)
        else: session(src, out, a.bin_dir, a.export_existing)
    except KeyboardInterrupt:
        ap.exit(130, "Build interrupted; rerun the same Cargo command to resume.\n")
    except (ValueError, OSError, subprocess.CalledProcessError) as e:
        ap.exit(1, str(e) + "\n")

if __name__ == "__main__":
    main()
