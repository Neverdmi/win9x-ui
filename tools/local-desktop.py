#!/usr/bin/env python3
"""Build independent native original-handler targets, or create a private X11 session.

Requires the developer's authorized external source tree. Nothing is downloaded.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys

REPO=Path(__file__).resolve().parents[1]
# key, prepare suffix, source relative to the supplied win31 tree, feature,
# private object, native binaries. Separate builds prevent original symbol clashes.
COMPONENTS=[
 ("chooser","chooser","core/shell/progman","original-chooser","chooser-local.o",["chooser-native","chooser-proof"]),
 ("group","progman-group","core/shell/progman","original-progman-group","progman-group-local.o",["progman-group"]),
 ("winfile","winfile","core/shell/winfile","original-winfile","winfile-local.o",["winfile-native"]),
 ("taskman","taskman","core/shell/taskman","original-taskman","taskman-local.o",["taskman-native"]),
 ("control-keyboard","control-keyboard",".","original-control","keyboard-local.o",["control-keyboard"]),
 ("control-panel","control-panel",".","original-control","panel-local.o",["control-panel"]),
 ("clock","accessory-clock","apps/clock","original-clock","clock-local.o",["accessory-clock"]),
 ("notepad","accessory-notepad","apps/notepad","original-notepad","notepad-local.o",["accessory-notepad"]),
 ("calc","accessory-calc","apps/calc","original-calc","calc-local.o",["accessory-calc"]),
 ("printman","printman","core/shell/printman","original-printman","printman-local.o",["printman-native"]),
 ("clipboard","clipboard","apps/clipbrd","original-clipboard","clipboard-local.o",["clipboard-native"]),
 ("user-gdi","win16","core","original-win16","win16-original.o",["win16-proof"]),
 ("frame","win16-frame","core","original-win16-frame","win16-frame-original.o",["win16-frame-proof","win31-framed-wm"]),
 ("calendar","calendar","apps/calendar","original-calendar","calendar-local.o",["accessory-calendar"]),
 ("cardfile","cardfile","apps/cardfile","original-cardfile","cardfile-local.o",["accessory-cardfile"]),
 ("charmap","charmap",".","original-charmap","charmap-local.o",["charmap-native"]),
 ("packager","packager","apps/packager","original-packager","packager-local.o",["packager-native"]),
 ("pbrush","pbrush","apps/pbrush","original-pbrush","pbrush-original.o",["pbrush-native"]),
 ("recorder","recorder","apps/recorder","original-recorder","recorder-local.o",["recorder-native"]),
 ("sysedit","sysedit","apps/sysedit","original-sysedit","sysedit-local.o",["sysedit-native"]),
 ("terminal","terminal","apps/terminal","original-terminal","terminal-local.o",["terminal-native"]),
 ("tutor","tutor",".","original-tutor","tutor-local.o",["tutor-native"]),
 ("write","write","apps/write","original-write","write-local.o",["write-native"]),
 ("winmine","winmine","apps/games/winmine","original-winmine","winmine-local.o",["winmine-native"]),
 ("solitaire","solitaire","apps/games/sol","original-solitaire","solitaire-local.o",["solitaire-native"]),
 ("wallpaper",None,"apps/wallpape","x11",None,["wallpaper-native"]),
]
def outside(path,source):
    path=path.resolve()
    if path==REPO or REPO in path.parents or path==source or source in path.parents:
        raise ValueError("private output must be outside both source tree and Git repository")
    return path
def execute(args,env=None,plan=False):
    print(json.dumps(args,ensure_ascii=False),flush=True)
    if not plan:subprocess.run(args,cwd=REPO,env=env,check=True)
def build(source,out,only,plan):
    if not plan and (sys.platform!="linux" or platform.machine() not in ("x86_64","amd64")):
        raise ValueError("this integrated build is verified for native x86-64 Linux")
    if not plan:
        out.mkdir(parents=True,exist_ok=False)
        (out/"bin").mkdir()
    for key,prepare,relative,feature,obj,bins in COMPONENTS:
        if only and key not in only:continue
        src=(source/relative).resolve(); private=out/key
        if not src.is_dir():raise ValueError(f"missing local source directory {src}")
        if prepare:
            execute([sys.executable,str(REPO/"tools"/f"prepare-{prepare}.py"),str(src),str(private)],plan=plan)
        env=dict(os.environ,CARGO_TARGET_DIR=str(private/"target"))
        env.pop("RUSTFLAGS",None)
        env.pop("CARGO_ENCODED_RUSTFLAGS",None)
        if obj:
            env["CARGO_ENCODED_RUSTFLAGS"]="\x1f".join(["-C",f"link-arg={private/obj}"])
        cmd=["cargo","build","--locked","--release","--no-default-features","--features",("x11" if feature=="x11" else f"x11,{feature}")]
        for b in bins:cmd.extend(["--bin",b])
        execute(cmd,env,plan)
        for b in bins:
            target=private/"target"/"release"/b
            if plan:print("private binary:", target)
            else:shutil.copy2(target,out/"bin"/b)
def write_new(path,data):
    with path.open("x",encoding="utf8",newline="\n") as f:f.write(data)
def session(source,out,bindir):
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
        ("File Manager",wfile/"WINFILE.ICO",[b("winfile-native"),str(wfile),str(out/"files")]),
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
    print("Private session manifest:",out/"session.json", "groups",len(groups), "items",sum(len(g) for _,_,g in groups))
def main():
    ap=argparse.ArgumentParser(description=__doc__);sp=ap.add_subparsers(dest="mode",required=True)
    bp=sp.add_parser("build");bp.add_argument("source",type=Path);bp.add_argument("private",type=Path)
    bp.add_argument("--only",action="append",choices=[i[0] for i in COMPONENTS]);bp.add_argument("--plan",action="store_true")
    ep=sp.add_parser("session");ep.add_argument("source",type=Path);ep.add_argument("private",type=Path);ep.add_argument("bin_dir",type=Path)
    a=ap.parse_args();src=a.source.resolve()
    if not (src/"core/shell/progman/PROGMAN.H").is_file():ap.error("not a local win31 source root")
    try:
        out=outside(a.private,src)
        if a.mode=="build":build(src,out,a.only,a.plan)
        else:session(src,out,a.bin_dir)
    except (ValueError,OSError,subprocess.CalledProcessError) as e:ap.exit(1,str(e)+"\n")
if __name__=="__main__":main()
