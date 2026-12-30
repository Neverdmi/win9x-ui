#!/usr/bin/env python3
"""Resize real Write/SysEdit windows on isolated Xvfb; edit via new layout."""
import ctypes as C
import importlib.util
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time

spec=importlib.util.spec_from_file_location("private_x11_test",Path(__file__).with_name("prepare-packager-test.py"))
module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)

def resize(d,title,width,height):
    d.wait(title)
    x,dp=d.x,d.d
    rt=C.c_ulong();pa=C.c_ulong();children=C.POINTER(C.c_ulong)();n=C.c_uint()
    assert x.XQueryTree(dp,x.XDefaultRootWindow(dp),C.byref(rt),C.byref(pa),C.byref(children),C.byref(n))
    w=0
    try:
        for i in range(n.value):
            name=C.c_char_p()
            if x.XFetchName(dp,children[i],C.byref(name)):
                try:
                    if name.value==title.encode():w=children[i];break
                finally:x.XFree(name)
    finally:
        if children:x.XFree(children)
    assert w
    x.XResizeWindow.argtypes=[C.c_void_p,C.c_ulong,C.c_uint,C.c_uint]
    x.XSetInputFocus.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.c_ulong]
    x.XGetGeometry.argtypes=[C.c_void_p,C.c_ulong,C.POINTER(C.c_ulong),C.POINTER(C.c_int),C.POINTER(C.c_int),C.POINTER(C.c_uint),C.POINTER(C.c_uint),C.POINTER(C.c_uint),C.POINTER(C.c_uint)]
    x.XResizeWindow(dp,w,width,height);x.XSync(dp,0);time.sleep(.4)
    xx=C.c_int();yy=C.c_int();ww=C.c_uint();hh=C.c_uint();border=C.c_uint();dep=C.c_uint()
    assert x.XGetGeometry(dp,w,C.byref(rt),C.byref(xx),C.byref(yy),C.byref(ww),C.byref(hh),C.byref(border),C.byref(dep))
    assert (ww.value,hh.value)==(width,height)
    x.XSetInputFocus(dp,w,1,0);x.XSync(dp,0)

def stop(proc):
    if proc.poll() is None:proc.terminate()
    return proc.communicate(timeout=5)

def test(src,bindir):
    def go(d,display):
        env=dict(os.environ,DISPLAY=display)
        title="SysEdit - isolated scratch editor"
        proc=subprocess.Popen([bindir/"sysedit-native",src/"apps/sysedit"],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        try:
            resize(d,title,320,160)
            # Third row, after end of the word "end".
            d.click(28,82);d.type("xyz")
            resize(d,title,760,520)
            d.click(10,42)
            d.click(130,12);d.click(130,38);d.wait("Find")
            d.type("xyz");d.click(65,110);d.wait("Find",False)
        finally:
            out,err=stop(proc)
        assert "SYSEDIT_SELECTION 25 28 alerts=0" in out,(out,err)
        print("SYSEDIT_RESIZE_VIEWPORT_PASS actual click edit then expanded search")
        with tempfile.TemporaryDirectory(prefix="write-resize-") as td:
            source=Path(td)/"input.txt";target=Path(td)/"output.txt"
            source.write_bytes(b"a"*140)
            title="Windows Write - local source port"
            proc=subprocess.Popen([bindir/"write-native",src/"apps/write","--input",source,"--out",target],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
            try:
                resize(d,title,530,280)
                # 81 columns, click first column of second wrapped line.
                d.click(20,57);d.type("x")
                resize(d,title,760,520)
                # 120 columns: same XY now corresponds to index 120.
                d.click(20,57);d.type("y")
                d.click(12,12);d.click(40,86)
                for _ in range(60):
                    if target.is_file():break
                    time.sleep(.05)
                assert target.read_bytes()==b"a"*81+b"x"+b"a"*38+b"y"+b"a"*21,target.read_bytes()
                assert source.read_bytes()==b"a"*140
            finally:
                out,err=stop(proc)
            print("WRITE_RESIZE_REFLOW_PASS actual pointer hit-test at 81 and 120 columns")
    module.isolated(go)

if __name__=="__main__":
    if len(sys.argv)!=3:raise SystemExit("usage: test-write-sysedit-resize.py ORIGINAL_RESOURCES BIN_DIR")
    test(Path(sys.argv[1]).resolve(),Path(sys.argv[2]).resolve())
