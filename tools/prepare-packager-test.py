#!/usr/bin/env python3
"""Synthetic clicks/keys for Packager on its own isolated Xvfb."""
import ctypes as C
import os,pathlib,select,subprocess,sys,time

class Display:
    def __init__(self,name):
        self.x=C.CDLL("libX11.so.6"); self.t=C.CDLL("libXtst.so.6")
        x,t=self.x,self.t
        x.XOpenDisplay.argtypes=[C.c_char_p];x.XOpenDisplay.restype=C.c_void_p
        x.XSync.argtypes=[C.c_void_p,C.c_int]
        x.XDefaultRootWindow.argtypes=[C.c_void_p];x.XDefaultRootWindow.restype=C.c_ulong
        x.XQueryTree.argtypes=[C.c_void_p,C.c_ulong,C.POINTER(C.c_ulong),C.POINTER(C.c_ulong),C.POINTER(C.POINTER(C.c_ulong)),C.POINTER(C.c_uint)]
        x.XFetchName.argtypes=[C.c_void_p,C.c_ulong,C.POINTER(C.c_char_p)]
        x.XFree.argtypes=[C.c_void_p];x.XCloseDisplay.argtypes=[C.c_void_p]
        x.XKeysymToKeycode.argtypes=[C.c_void_p,C.c_ulong];x.XKeysymToKeycode.restype=C.c_uint8
        t.XTestFakeMotionEvent.argtypes=[C.c_void_p,C.c_int,C.c_int,C.c_int,C.c_ulong]
        t.XTestFakeButtonEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
        t.XTestFakeKeyEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
        self.d=x.XOpenDisplay(name.encode())
        if not self.d: raise RuntimeError("isolated display unavailable")
    def close(self): self.x.XCloseDisplay(self.d)
    def wait(self,title,exists=True):
        for _ in range(200):
            x,d=self.x,self.d
            rt=C.c_ulong();parent=C.c_ulong();children=C.POINTER(C.c_ulong)();n=C.c_uint()
            x.XQueryTree(d,x.XDefaultRootWindow(d),C.byref(rt),C.byref(parent),C.byref(children),C.byref(n))
            found=False
            for i in range(n.value):
                name=C.c_char_p()
                if x.XFetchName(d,children[i],C.byref(name)):
                    found|=name.value==title.encode()
                    x.XFree(name)
            if children:x.XFree(children)
            if found==exists:
                time.sleep(.4);return
            time.sleep(.1)
        raise RuntimeError(f"window timeout {title!r} exists={exists}")
    def click(self,a,b):
        assert self.t.XTestFakeMotionEvent(self.d,0,a,b,0)
        assert self.t.XTestFakeButtonEvent(self.d,1,1,0)
        assert self.t.XTestFakeButtonEvent(self.d,1,0,0)
        self.x.XSync(self.d,0);time.sleep(.4)
    def type(self,letters):
        for c in letters:
            k=self.x.XKeysymToKeycode(self.d,ord(c));assert k
            assert self.t.XTestFakeKeyEvent(self.d,k,1,0)
            assert self.t.XTestFakeKeyEvent(self.d,k,0,0)
        self.x.XSync(self.d,0);time.sleep(.3)

def isolated(test):
    r,w=os.pipe()
    server=subprocess.Popen(["Xvfb","-displayfd",str(w),"-screen","0","800x600x24","-nolisten","tcp"],pass_fds=(w,),stderr=subprocess.PIPE)
    os.close(w)
    try:
        if not select.select([r],[],[],20)[0]:raise RuntimeError("Xvfb startup timeout")
        display=os.read(r,64).decode().strip()
        if not display.isdigit():raise RuntimeError("Xvfb did not start")
        name=":"+display
        d=Display(name)
        try:test(d,name)
        finally:d.close()
    finally:
        os.close(r);server.terminate();server.communicate(timeout=5)

def test(source,binary):
    def go(d,name):
        proc=subprocess.Popen([binary,source],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env={**os.environ,"DISPLAY":name})
        try:
            d.wait("Object Packager - inert local metadata")
            d.click(80,12);d.click(80,245)
            d.wait("Label");d.type("testlabel");d.click(320,17);d.wait("Label",False)
            d.click(80,12);d.click(80,270)
            d.wait("Command Line");d.type("discard");d.click(320,49);d.wait("Command Line",False)
            d.click(80,12);d.click(80,270)
            d.wait("Command Line");d.type("scratch");d.click(320,17);d.wait("Command Line",False)
            time.sleep(.6)
        finally:
            proc.terminate();out,err=proc.communicate(timeout=5)
        print(out,err)
        assert "PACKAGER_ORIGINAL_PROOF_OK" in out
        assert "PACKAGER_LABEL testlabel" in out
        assert "PACKAGER_DIALOG_Command_CANCEL" in out
        assert "PACKAGER_COMMAND_INERT 10 bytes" in out
        print("PACKAGER_X11_LABEL_COMMAND_APPLY_CANCEL_PASS")
    isolated(go)
if __name__=="__main__":
    if len(sys.argv)!=3:raise SystemExit("usage: prepare-packager-test.py SOURCE PRIVATE_BINARY")
    test(*sys.argv[1:])
