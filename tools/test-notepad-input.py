#!/usr/bin/env python3
"""Real pointer selection and keyboard edits in the original-backed Notepad."""
import ctypes as C
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

assert len(sys.argv) == 2 and os.environ.get('DISPLAY', '').startswith(':')
repo = Path(__file__).resolve().parents[1]
x = C.CDLL('libX11.so.6'); t = C.CDLL('libXtst.so.6')
P, U, I, UI = C.c_void_p, C.c_ulong, C.c_int, C.c_uint

def bind(lib, name, args, result=I):
    fn = getattr(lib, name)
    fn.argtypes, fn.restype = args, result
    return fn

op=bind(x,'XOpenDisplay',[C.c_char_p],P); rootfn=bind(x,'XDefaultRootWindow',[P],U)
query=bind(x,'XQueryTree',[P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
fetch=bind(x,'XFetchName',[P,U,C.POINTER(P)]); free=bind(x,'XFree',[P])
resize=bind(x,'XResizeWindow',[P,U,UI,UI]);
focus=bind(x,'XSetInputFocus',[P,U,I,U]); sync=bind(x,'XSync',[P,I]); close=bind(x,'XCloseDisplay',[P])
keycode=bind(x,'XKeysymToKeycode',[P,U],UI)
key=bind(t,'XTestFakeKeyEvent',[P,UI,I,U]); move=bind(t,'XTestFakeMotionEvent',[P,I,I,I,U]); button=bind(t,'XTestFakeButtonEvent',[P,UI,I,U])
d=op(None); assert d; root=rootfn(d)

def locate():
    r,p,data,n=U(),U(),P(),UI()
    assert query(d,root,C.byref(r),C.byref(p),C.byref(data),C.byref(n))
    try:
        for w in C.cast(data,C.POINTER(U))[:n.value] if data else []:
            name=P()
            if fetch(d,w,C.byref(name)) and name:
                try:
                    if b'fixture.txt' in C.string_at(name): return w
                finally: free(name)
    finally:
        if data: free(data)

def wait(fn):
    for _ in range(100):
        value=fn()
        if value: return value
        assert proc.poll() is None
        time.sleep(.05)
    raise AssertionError('timeout')

def pt(a,b):
    move(d,0,a,b,0); sync(d,0); time.sleep(.08)

def btn(pressed):
    button(d,1,pressed,0); sync(d,0); time.sleep(.08)

def send(sym):
    code=keycode(d,sym); assert code
    key(d,code,1,0); key(d,code,0,0); sync(d,0); time.sleep(.08)

with tempfile.TemporaryDirectory(prefix='winui-notepad-input-') as tmp:
    f=Path(tmp)/'fixture.txt'; out=Path(tmp)/'output.txt'
    original=b'One two\r\nthree four\r\n'+b'A'*100
    f.write_bytes(original)
    proc=subprocess.Popen([str(Path(sys.argv[1]).resolve()),str(repo/'local-original/apps/notepad/messages/usa/NOTEPAD.RC'),'--input',str(f),'--out',str(out)])
    try:
        w=wait(locate); focus(d,w,2,0); sync(d,0)
        # Select "two" by dragging across the first visible line.
        pt(30,39); btn(1); pt(48,39); btn(0); send(ord('x'))
        # Select column 0 of the second line by click, then navigate to End.
        pt(6,55); btn(1); btn(0); send(0xff57); send(ord('z'))
        # Enter the long last line, move to End, shrink and edit the
        # horizontally scrolled caret, then enlarge and click the same content.
        pt(6,71); btn(1); btn(0); send(0xff57)
        resize(d,w,360,200); sync(d,0); time.sleep(.25); send(ord('x'))
        resize(d,w,760,520); sync(d,0); time.sleep(.25)
        pt(606,71); btn(1); btn(0); send(ord('y'))
        ctrl=keycode(d,0xffe3); key(d,ctrl,1,0); send(ord('s')); key(d,ctrl,0,0); sync(d,0)
        wait(out.is_file)
        assert out.read_bytes()==b'One x\r\nthree fourz\r\n'+b'A'*100+b'yx',out.read_bytes()
        assert f.read_bytes()==original
        print('NOTEPAD_RESIZE_VIEWPORT_PASS shrink/edit horizontal viewport, expand/click original position')
        print('NOTEPAD_POINTER_INPUT_PASS drag-selection, click caret, End, Ctrl+S')
    finally:
        proc.terminate(); proc.wait(timeout=5); close(d)
