#!/usr/bin/env python3
"""Run separately built native components in an explicit isolated X11 session."""
import argparse
import json
import os
from pathlib import Path
import selectors
import signal
import subprocess
import sys
import time

def load_manifest(path):
    # This is a developer-owned local config, not an archive resource.
    obj = json.loads(path.read_text(encoding="utf8"))
    if not isinstance(obj, dict) or set(obj) != {"wm", "apps"}:
        raise ValueError("manifest must contain wm and apps")
    def command(value):
        if not isinstance(value, list) or not value or len(value)>128 or not all(isinstance(a,str) for a in value):
            raise ValueError("each command must be a nonempty argument array")
        exe=Path(value[0])
        if not exe.is_absolute() or not exe.is_file() or not os.access(exe,os.X_OK):
            raise ValueError(f"not an executable absolute path: {exe}")
        return value
    wm=command(obj["wm"])
    if "--display" in wm[1:]:
        raise ValueError("display is supplied by the session runner")
    apps=obj["apps"]
    if not isinstance(apps,list) or not 1<=len(apps)<=32:
        raise ValueError("expected 1–32 apps")
    return wm,[command(a) for a in apps]

def run(display, manifest):
    if not display.startswith(":") or not display[1:].replace(".","",1).isdigit():
        raise ValueError("use an explicit local X11 display, e.g. :99")
    wm, apps = load_manifest(manifest)
    env = dict(os.environ, DISPLAY=display)
    children=[]
    try:
        host=subprocess.Popen(wm+["--display",display],env=env, stdout=subprocess.PIPE, text=True)
        children.append(host)
        with selectors.DefaultSelector() as sel:
            sel.register(host.stdout,selectors.EVENT_READ)
            if not sel.select(timeout=10):
                raise RuntimeError("X11 host readiness timeout")
            line=host.stdout.readline().strip()
        if not line.startswith("NATIVE_X11_HOST_WM_READY"):
            raise RuntimeError("X11 host could not claim this display")
        print(line,flush=True)
        programs=[]
        for args in apps:
            child=subprocess.Popen(args,env=env)
            children.append(child)
            programs.append(child)
        print(f"WIN31_SESSION_STARTED apps={len(programs)}",flush=True)
        while host.poll() is None and any(p.poll() is None for p in programs):
            if any(p.poll() not in (None,0) for p in programs):
                raise RuntimeError("a shell component exited with an error")
            time.sleep(.2)
        if host.poll() is not None:
            raise RuntimeError(f"host exited rc={host.returncode}")
        if any(p.returncode not in (0,None) for p in programs):
            raise RuntimeError("a shell component failed")
    finally:
        for c in reversed(children):
            if c.poll() is None: c.terminate()
        for c in reversed(children):
            try:
                c.wait(timeout=3)
            except subprocess.TimeoutExpired:
                c.kill()
                c.wait()
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--display",required=True)
    p.add_argument("--manifest",type=Path,required=True)
    args=p.parse_args()
    def stop_session(_signum, _frame):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop_session)
    try:
        run(args.display,args.manifest)
    except KeyboardInterrupt:
        print("Session stopped")
    except (RuntimeError,ValueError,OSError) as e:
        p.exit(1,str(e)+"\n")
if __name__=="__main__":
    main()
