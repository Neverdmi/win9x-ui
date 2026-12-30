#!/usr/bin/env python3
"""Native File Manager HOME/navigation/file-operation test. Isolated Xvfb and files only."""
import ctypes as C
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

def wait(pred, desc, timeout=12):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        if pred():return
        time.sleep(.08)
    raise AssertionError("timeout: "+desc)

def main(src,binary):
    read,write=os.pipe()
    server=subprocess.Popen(["Xvfb","-displayfd",str(write),"-screen","0","800x600x24","-nolisten","tcp"],pass_fds=(write,),stderr=subprocess.PIPE)
    os.close(write)
    try:
        assert select.select([read],[],[],10)[0]
        num=os.read(read,64).decode().strip()
        assert num.isdigit()
        test(src,binary,":"+num)
    finally:
        os.close(read);server.terminate();server.communicate(timeout=5)

def test(src,binary,display):
    x=C.CDLL("libX11.so.6");t=C.CDLL("libXtst.so.6")
    x.XOpenDisplay.argtypes=[C.c_char_p];x.XOpenDisplay.restype=C.c_void_p
    x.XDefaultRootWindow.argtypes=[C.c_void_p];x.XDefaultRootWindow.restype=C.c_ulong
    x.XQueryTree.argtypes=[C.c_void_p,C.c_ulong,C.POINTER(C.c_ulong),C.POINTER(C.c_ulong),C.POINTER(C.POINTER(C.c_ulong)),C.POINTER(C.c_uint)]
    x.XFetchName.argtypes=[C.c_void_p,C.c_ulong,C.POINTER(C.c_char_p)]
    x.XSetInputFocus.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.c_ulong]
    x.XResizeWindow.argtypes=[C.c_void_p,C.c_ulong,C.c_uint,C.c_uint]
    x.XKeysymToKeycode.argtypes=[C.c_void_p,C.c_ulong];x.XKeysymToKeycode.restype=C.c_ubyte
    x.XGetKeyboardMapping.argtypes=[C.c_void_p,C.c_ubyte,C.c_int,C.POINTER(C.c_int)]
    x.XGetKeyboardMapping.restype=C.POINTER(C.c_ulong)
    x.XFree.argtypes=[C.c_void_p];x.XSync.argtypes=[C.c_void_p,C.c_int];x.XCloseDisplay.argtypes=[C.c_void_p]
    t.XTestFakeKeyEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
    t.XTestFakeMotionEvent.argtypes=[C.c_void_p,C.c_int,C.c_int,C.c_int,C.c_ulong]
    t.XTestFakeButtonEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
    d=x.XOpenDisplay(display.encode());assert d
    try:
        with tempfile.TemporaryDirectory(prefix="winfile-modern-") as tmp:
            root=Path(tmp);home=root/"home";home.mkdir()
            docs=home/"docs";docs.mkdir();(docs/"nested").mkdir()
            outside=root/"outside";outside.mkdir()
            ops=home/"ops";ops.mkdir();(ops/"folder").mkdir();(ops/"folder/child.txt").write_bytes(b"child")
            (ops/"a.txt").write_bytes(b"A");(ops/"existing.txt").write_bytes(b"KEEP")
            (ops/"script.sh").write_text("#!/bin/sh\ntouch EXECUTED\n");(ops/"script.sh").chmod(0o755)
            legacy=root/"session";legacy.mkdir();(legacy/"files").mkdir()
            for n in ("Main.grp","Main.launch.tsv","session.tsv"):(legacy/n).touch()
            env=dict(os.environ,DISPLAY=display,HOME=str(home))
            log=root/"log";proc=None;window_id=0
            def contents():return log.read_text(errors="replace") if log.exists() else ""
            def count(s):return contents().count(s)
            def await_new(s,n):wait(lambda:count(s)>n,s)
            def start(args):
                nonlocal proc,window_id
                with log.open("w") as f:
                    proc=subprocess.Popen([str(binary),str(src),*args],stdout=f,stderr=f,env=env)
                wait(lambda:"WINFILE_OPEN " in contents(),"startup path")
                def window():
                    rt=C.c_ulong();pa=C.c_ulong();children=C.POINTER(C.c_ulong)();n=C.c_uint()
                    x.XQueryTree(d,x.XDefaultRootWindow(d),C.byref(rt),C.byref(pa),C.byref(children),C.byref(n))
                    try:
                        for i in range(n.value):
                            nm=C.c_char_p()
                            if x.XFetchName(d,children[i],C.byref(nm)):
                                try:
                                    if nm.value==b"File Manager - native Linux port":return children[i]
                                finally:x.XFree(nm)
                    finally:
                        if children:x.XFree(children)
                    return 0
                wait(lambda:bool(window()),"native window")
                window_id=window()
                x.XSetInputFocus(d,window_id,1,0);x.XSync(d,0);time.sleep(.2)
            def stop():
                nonlocal proc
                if proc is not None:
                    if proc.poll() is None:proc.terminate()
                    proc.wait(timeout=5);proc=None
            def key(k,mods=(),pause=.08):
                codes=[x.XKeysymToKeycode(d,m) for m in mods];code=x.XKeysymToKeycode(d,k)
                assert code and all(codes)
                for m in codes:assert t.XTestFakeKeyEvent(d,m,1,0)
                assert t.XTestFakeKeyEvent(d,code,1,0);assert t.XTestFakeKeyEvent(d,code,0,0)
                for m in reversed(codes):assert t.XTestFakeKeyEvent(d,m,0,0)
                x.XSync(d,0);time.sleep(pause)
            def type_text(text):
                for ch in text:
                    k=ord(ch);code=x.XKeysymToKeycode(d,k);assert code
                    n=C.c_int();mapping=x.XGetKeyboardMapping(d,code,1,C.byref(n))
                    try:
                        assert n.value>0
                        shift=mapping[0]!=k
                        if shift:assert n.value>1 and mapping[1]==k,(ch,list(mapping[:n.value]))
                    finally:x.XFree(mapping)
                    key(k,(0xffe1,) if shift else (),.02)
            def click(a,b,pause=.15):
                assert t.XTestFakeMotionEvent(d,0,a,b,0)
                assert t.XTestFakeButtonEvent(d,1,1,0);assert t.XTestFakeButtonEvent(d,1,0,0)
                x.XSync(d,0);time.sleep(pause)
            ctrl=0xffe3;shift=0xffe1;enter=0xff0d;home_key=0xff50;down=0xff54
            def nav(value,p):
                expected=f"WINFILE_OPEN {p}\n";old=count(expected)
                key(ord("l"),(ctrl,));type_text(value);key(enter);await_new(expected,old)
            def select_row(index):
                key(home_key)
                for _ in range(index):key(down)
            def prompt(k,text,mods=()):
                key(k,mods);type_text(text);key(enter)
            try:
                start([])
                assert f"WINFILE_OPEN {home}\n" in contents()
                nav("docs",docs)
                # Existing navigation uses the resized path bar, not fixed
                # screen coordinates. Shrink and expand the real window.
                x.XResizeWindow(d,window_id,480,280);x.XSync(d,0);time.sleep(.3)
                old=count(f"WINFILE_OPEN {home}\n");click(457,36);await_new(f"WINFILE_OPEN {home}\n",old)
                nav("docs",docs)
                x.XResizeWindow(d,window_id,760,560);x.XSync(d,0);time.sleep(.3)
                old=count(f"WINFILE_OPEN {home}\n");click(658,36);await_new(f"WINFILE_OPEN {home}\n",old)
                x.XResizeWindow(d,window_id,800,600);x.XSync(d,0);time.sleep(.3)
                nav("docs",docs)
                print("WINFILE_RESIZE_PATHBAR_PASS")
                old=count(f"WINFILE_OPEN {home}\n");click(698,36);await_new(f"WINFILE_OPEN {home}\n",old)
                old=count("WINFILE_OPEN /\n");click(735,36);await_new("WINFILE_OPEN /\n",old)
                old=count(f"WINFILE_OPEN {home}\n");click(777,36);await_new(f"WINFILE_OPEN {home}\n",old)
                nav(str(outside),outside)
                key(ord("l"),(ctrl,));type_text("missing");key(enter);wait(lambda:"WINFILE_ERROR" in contents(),"missing directory handled")
                nav("~",home)
                old=count(f"WINFILE_OPEN {docs}\n");click(260,95,.06);click(260,95);await_new(f"WINFILE_OPEN {docs}\n",old)
                old=count(f"WINFILE_OPEN {home}\n");click(260,75,.06);click(260,75);await_new(f"WINFILE_OPEN {home}\n",old)
                nav("ops",ops)
                prompt(ord("n"),"newdir",(ctrl,shift));wait(lambda:(ops/"newdir").is_dir(),"new directory")
                # Parent, folder, newdir, a.txt, existing.txt, script.sh.
                select_row(3);prompt(0xffc5,"copy.txt");wait(lambda:(ops/"copy.txt").is_file(),"copy")
                assert (ops/"copy.txt").read_bytes()==b"A"
                select_row(4);prompt(0xffbf,"renamed.txt");wait(lambda:(ops/"renamed.txt").is_file(),"rename")
                assert not (ops/"copy.txt").exists()
                select_row(5);prompt(0xffc4,"newdir");wait(lambda:(ops/"newdir/renamed.txt").is_file(),"move")
                assert not (ops/"renamed.txt").exists()
                select_row(3);prompt(0xffc5,"existing.txt");key(enter)
                assert (ops/"existing.txt").read_bytes()==b"KEEP"
                select_row(3);prompt(0xffc5,"existing.txt");key(ord("y"))
                wait(lambda:(ops/"existing.txt").read_bytes()==b"A","confirmed overwrite")
                select_row(3);key(0xffff);key(enter);assert (ops/"a.txt").exists()
                select_row(3);key(0xffff);key(ord("y"));wait(lambda:not (ops/"a.txt").exists(),"confirmed delete")
                select_row(4);key(enter);wait(lambda:f"WINFILE_PREVIEW {ops/'script.sh'}" in contents(),"safe executable preview")
                assert not (ops/"EXECUTED").exists()
                key(0xff1b)
                select_row(1);prompt(0xffc5,"folder-copy")
                wait(lambda:(ops/"folder-copy/child.txt").is_file(),"directory copy")
                assert (ops/"folder-copy/child.txt").read_bytes()==b"child"
                select_row(2);prompt(0xffbf,"folder-renamed")
                wait(lambda:(ops/"folder-renamed/child.txt").is_file(),"directory rename")
                assert not (ops/"folder-copy").exists()
                select_row(2);key(0xffff);key(ord("y"))
                assert (ops/"folder-renamed/child.txt").exists(),"non-empty deletion must be refused"
                (ops/"linkdir").symlink_to(ops/"folder",target_is_directory=True)
                key(0xffc2)
                old=count(f"WINFILE_OPEN {ops/'folder'}\n")
                select_row(3);key(enter);await_new(f"WINFILE_OPEN {ops/'folder'}\n",old)
                nav("..",ops)
                select_row(3);key(0xffff);key(ord("y"))
                wait(lambda:not (ops/"linkdir").is_symlink(),"delete link itself")
                assert (ops/"folder/child.txt").is_file()
                print(contents())
                stop()
                start([str(legacy/"files")])
                assert "WINFILE_LEGACY_START_HOME" in contents() and f"WINFILE_OPEN {home}\n" in contents()
                stop()
                start(["--directory",str(legacy/"files")])
                assert f"WINFILE_OPEN {legacy/'files'}\n" in contents() and "WINFILE_LEGACY_START_HOME" not in contents()
                stop()
                print("WINFILE_NATIVE_HOME_NAV_OPERATIONS_X11_PASS")
            finally:
                if proc is not None:
                    print(contents())
                stop()
    finally:x.XCloseDisplay(d)

if __name__=="__main__":
    if len(sys.argv)!=3:raise SystemExit("usage: test-winfile-modern.py SOURCE_ROOT WINFILE_NATIVE_BINARY")
    main(Path(sys.argv[1]).resolve(strict=True),Path(sys.argv[2]).resolve(strict=True))
