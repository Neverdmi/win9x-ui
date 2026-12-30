#!/usr/bin/env python3
"""Measure the actual idle WinUI session and check independent group windows.

Run with a fresh xvfb-run display of the same size/depth for each build.
No system settings or user's HOME are changed.
"""
import argparse
import ctypes as C
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import time

spec = importlib.util.spec_from_file_location("winui_test", Path(__file__).with_name("test-winui.py"))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
PROC = Path("/proc")
GROUPS = {"Program Manager - " + name for name in ("Main", "Accessories", "Games", "Desktop")}

def wait(fn, proc):
    for _ in range(100):
        result = fn()
        if result:
            return result
        assert proc.poll() is None, "session exited before test completed"
        time.sleep(.1)
    raise AssertionError("timeout")

def pss(pid):
    # WSL1 has smaps but not smaps_rollup. Sum proportional pages in
    # the former; neither path falls back to potentially doubled RSS.
    p = PROC / str(pid)
    for file in ("smaps_rollup", "smaps"):
        try:
            vals = [int(line.split()[1]) for line in
                    (p/file).read_text().splitlines() if line.startswith("Pss:")]
        except OSError:
            continue
        if vals:
            return sum(vals)
    return None

def descendants(pid):
    rows = {}
    for p in PROC.iterdir():
        if not p.name.isdigit():
            continue
        try:
            status = dict(line.split(":",1) for line in (p/"status").read_text().splitlines()
                          if ":" in line)
            rows[int(p.name)] = (int(status["PPid"]), (p/"exe").readlink().name)
        except (OSError, KeyError, ValueError):
            continue
    root = {pid}
    while True:
        added = {n for n,(parent, _) in rows.items() if parent in root} - root
        if not added:
            break
        root |= added
    return {n:rows[n][1] for n in root if n in rows}

def server_pid():
    for p in PROC.iterdir():
        if p.name.isdigit():
            try:
                if ((p/"exe").readlink().name == "Xvfb" and
                    os.environ["DISPLAY"].encode() in (p/"cmdline").read_bytes().split(b"\0")):
                    return int(p.name)
            except OSError:
                pass
    raise AssertionError("fresh Xvfb required")

def verify_group_input(proc):
    # Close one group and then send a real keyboard event to another.
    # Its siblings must remain responsive in the shared process.
    U,I,P = C.c_ulong,C.c_int,C.c_void_p
    x = C.CDLL("libX11.so.6")
    xt = C.CDLL("libXtst.so.6")
    def bind(lib,name,args,result=I):
        f=getattr(lib,name); f.argtypes=args; f.restype=result; return f
    class XError(C.Structure):
        _fields_=[("type",I),("display",P),("resourceid",U),("serial",U),
                  ("error_code",C.c_ubyte),("request_code",C.c_ubyte),("minor_code",C.c_ubyte)]
    errors=[]
    @C.CFUNCTYPE(I,P,C.POINTER(XError))
    def on_error(_,event):
        e=event.contents
        if (e.error_code,e.request_code)!=(3,20):
            errors.append((e.error_code,e.request_code,e.resourceid))
        return 0
    bind(x,"XSetErrorHandler",[type(on_error)],P)(on_error)
    d=bind(x,"XOpenDisplay",[C.c_char_p],P)(None)
    assert d
    root=bind(x,"XDefaultRootWindow",[P],U)(d)
    atom=bind(x,"XInternAtom",[P,C.c_char_p,I],U)
    free=bind(x,"XFree",[P])
    sync=bind(x,"XSync",[P,I])
    get=bind(x,"XGetWindowProperty",[P,U,U,C.c_long,C.c_long,I,U,C.POINTER(U),C.POINTER(I),C.POINTER(U),C.POINTER(U),C.POINTER(P)])
    fetch=bind(x,"XFetchName",[P,U,C.POINTER(P)])
    focus=bind(x,"XSetInputFocus",[P,U,I,U])
    keycode=bind(x,"XKeysymToKeycode",[P,U],C.c_ubyte)
    key=bind(xt,"XTestFakeKeyEvent",[P,C.c_uint,I,U])
    def windows():
        t,f,n,r,p=U(),I(),U(),U(),P()
        get(d,root,atom(d,b"_NET_CLIENT_LIST",0),0,64,0,0,
            C.byref(t),C.byref(f),C.byref(n),C.byref(r),C.byref(p))
        result={}
        try:
            if p and f.value==32:
                for w in C.cast(p,C.POINTER(U))[:n.value]:
                    name=P()
                    if fetch(d,w,C.byref(name)) and name:
                        try:result[C.string_at(name).decode("latin1")]=w
                        finally:free(name)
        finally:
            if p:free(p)
        return result
    class ClientData(C.Union):
        _fields_=[("b",C.c_char*20),("s",C.c_short*10),("l",C.c_long*5)]
    class ClientMessage(C.Structure):
        _fields_=[("type",I),("serial",U),("send_event",I),("display",P),
                  ("window",U),("message_type",U),("format",I),("data",ClientData)]
    class XEvent(C.Union):
        _fields_=[("client",ClientMessage),("pad",C.c_long*24)]
    send=bind(x,"XSendEvent",[P,U,I,C.c_long,C.POINTER(XEvent)])
    try:
        original=windows()
        def close(w):
            e=XEvent()
            e.client.type=33; e.client.window=w; e.client.display=d
            e.client.message_type=atom(d,b"WM_PROTOCOLS",0); e.client.format=32
            e.client.data.l[0]=atom(d,b"WM_DELETE_WINDOW",0)
            assert send(d,w,0,0,C.byref(e)); sync(d,0)
        close(original["Program Manager - Desktop"])
        wait(lambda: "Program Manager - Desktop" not in windows(),proc)
        assert set(windows())==GROUPS-{"Program Manager - Desktop"}
        # Games has exactly two icons. The default selection opens Minesweeper.
        # Move focus to the actual Games client after closing its sibling.
        focus(d,original["Program Manager - Games"],2,0)
        code=keycode(d,0xff0d)
        assert code
        key(d,code,1,0); key(d,code,0,0); sync(d,0)
        game=wait(lambda:set(windows())-(GROUPS-{"Program Manager - Desktop"}),proc)
        assert len(game)==1,game
        name=next(iter(game))
        assert "minesweeper" in name.lower(),name
        close(windows()[name])
        wait(lambda:name not in windows(),proc)
        assert set(windows())==GROUPS-{"Program Manager - Desktop"}
        assert not errors,errors
        print("SESSION_MULTI_GROUP_INPUT_PASS sibling close and Games keyboard launch",flush=True)
    finally:
        bind(x,"XCloseDisplay",[P])(d)

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("bin_dir",type=Path)
    ap.add_argument("--expect-groups",type=int,choices=[1,4],default=1)
    a=ap.parse_args()
    b=a.bin_dir.resolve()
    repo=Path(__file__).resolve().parents[1]
    assert os.environ.get("DISPLAY","").startswith(":") and not probe.visible_groups()
    xpid=server_pid()
    with tempfile.TemporaryDirectory(prefix="winui-memory-") as td:
        t=Path(td);h=t/"home";h.mkdir()
        env=dict(os.environ,HOME=str(h),XDG_CONFIG_HOME=str(t/"config"),
                 WINUI_ROOT=str(repo),WINUI_BIN_DIR=str(b),WINUI_SESSION_DIR=str(t/"session"))
        with (t/"log").open("w+") as log:
            p=subprocess.Popen([b/"winui","session"],cwd=t,env=env,stdout=log,stderr=log)
            try:
                wait(lambda: GROUPS <= probe.visible_groups(),p)
                time.sleep(1)
                procs=descendants(p.pid)
                count=sum(name=="progman-group" for name in procs.values())
                assert count==a.expect_groups, procs
                print(f"SESSION_GROUP_PROCESS_COUNT_PASS groups=4 processes={count}",flush=True)
                values=[pss(pid) for pid in procs]
                if all(v is not None for v in values):
                    print("SESSION_PSS_KIB",[(procs[pid],v) for pid,v in zip(procs,values)],
                          "shell_total",sum(values),"xvfb",pss(xpid),flush=True)
                else:
                    print("SESSION_PSS_UNAVAILABLE",flush=True)
                verify_group_input(p)
            finally:
                if p.poll() is None:p.terminate()
                p.wait(timeout=10)
                log.seek(0);print(log.read(),flush=True)
            assert p.returncode==0
if __name__=="__main__":
    main()
