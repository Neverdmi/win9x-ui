#!/usr/bin/env python3
"""Native input tests for Rust-only Paintbrush and Recorder, using private Xvfb.

Supply the resource-tree root and full paths to both compiled ELF binaries.
Copies only runtime resources to an isolated fixture: no original C/ASM/header.
"""
import ctypes as C
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time

if len(sys.argv) != 4 or not os.environ.get('DISPLAY', '').startswith(':'):
    raise SystemExit('usage: xvfb-run -a python3 tools/test-pbrush-recorder-rust.py RESOURCE_ROOT PBRUSH_BINARY RECORDER_BINARY')
resources, paint, recorder = (Path(v).resolve() for v in sys.argv[1:])
xl, xt = C.CDLL('libX11.so.6'), C.CDLL('libXtst.so.6')
P, U, I, UI = C.c_void_p, C.c_ulong, C.c_int, C.c_uint

def bind(lib, name, args, ret=I):
    f = getattr(lib, name)
    f.argtypes, f.restype = args, ret
    return f

op = bind(xl, 'XOpenDisplay', [C.c_char_p], P)
root_fn = bind(xl, 'XDefaultRootWindow', [P], U)
query = bind(xl, 'XQueryTree', [P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
name = bind(xl, 'XFetchName', [P,U,C.POINTER(P)])
free = bind(xl, 'XFree',[P])
focus = bind(xl, 'XSetInputFocus',[P,U,I,U])
sync = bind(xl, 'XSync', [P,I])
close = bind(xl, 'XCloseDisplay',[P])
keysym = bind(xl, 'XKeysymToKeycode',[P,U],UI)
key = bind(xt, 'XTestFakeKeyEvent',[P,UI,I,U])
move = bind(xt, 'XTestFakeMotionEvent',[P,I,I,I,U])
button = bind(xt, 'XTestFakeButtonEvent',[P,UI,I,U])
get_img = bind(xl, 'XGetImage', [P,U,I,I,UI,UI,U,I],P)
get_pix = bind(xl, 'XGetPixel', [P,I,I],U)
destroy_img = bind(xl, 'XDestroyImage', [P])
d = op(None)
assert d
root = root_fn(d)

def locate(target):
    r,p,children,n = U(),U(),P(),UI()
    assert query(d,root,C.byref(r),C.byref(p),C.byref(children),C.byref(n))
    try:
        for w in C.cast(children,C.POINTER(U))[:n.value] if children else []:
            label=P()
            if name(d,w,C.byref(label)) and label:
                try:
                    if target in C.string_at(label): return w
                finally:
                    free(label)
    finally:
        if children: free(children)

def wait(pred, label):
    for _ in range(120):
        value = pred()
        if value: return value
        time.sleep(.05)
    raise AssertionError('timeout: '+label)

def pt(x,y):
    move(d,0,x,y,0);sync(d,0);time.sleep(.10)
def btn(pressed):
    button(d,1,int(pressed),0);sync(d,0);time.sleep(.12)
def click(x,y):
    pt(x,y);btn(True);btn(False)
def press(sym):
    k = keysym(d,sym); assert k
    key(d,k,1,0);key(d,k,0,0);sync(d,0);time.sleep(.10)

def pixel(w,x,y):
    img = get_img(d,w,x,y,1,1,0xffffffff,2)
    assert img
    try: return get_pix(img,0,0)&0xffffff
    finally: destroy_img(img)

def bmp_pixel(path,x,y):
    data = path.read_bytes()
    offset, = struct.unpack_from('<I', data,10)
    width,height = struct.unpack_from('<ii',data,18)
    stride = ((width*3+3)//4)*4
    p = offset + (height-1-y)*stride + x*3
    b,g,r = data[p:p+3]
    return (r<<16)|(g<<8)|b

try:
    with tempfile.TemporaryDirectory(prefix='paint-recorder-rust-') as tmp:
        tmp=Path(tmp)
        paint_root=tmp/'paint'
        (paint_root/'messages/usa').mkdir(parents=True)
        for path in ('messages/usa/PBRUSH.RC','CTOOLS.BMP','PALETTE.RGB'):
            shutil.copyfile(resources/'apps/pbrush'/path,paint_root/path)
        rec_rc=tmp/'RECORDER.RC'
        shutil.copyfile(resources/'apps/recorder/messages/usa/RECORDER.RC',rec_rc)
        # Existing deterministic engines on assets-only paths, no C/ASM/header.
        subprocess.run([paint,paint_root,'--smoke'],check=True,timeout=15)
        subprocess.run([recorder,'--proof'],check=True,timeout=5)
        subprocess.run([recorder,rec_rc,'--smoke'],check=True,timeout=15)
        out=tmp/'actual-brush.bmp'
        p=subprocess.Popen([paint,paint_root,'--scratch-out',out])
        try:
            w=wait(lambda:locate(b'Paintbrush'),'Paintbrush window')
            focus(d,w,2,0);sync(d,0)
            # Original palette swatch slot 4 red. Default brush is slot 7.
            click(138,404)
            pt(78,40);btn(True);pt(168,40);btn(False)
            wait(lambda:pixel(w,118,40)==0xff0000,'red brush stroke')
            press(0xff1b)
            assert p.wait(timeout=10)==0
            assert bmp_pixel(out,50,10)==0xff0000
            assert bmp_pixel(out,50,25)==0xffffff
            print('PBRUSH_RUST_POINTER_INPUT_PASS real X11 color selection, drag and saved BMP pixels')
        finally:
            if p.poll() is None: p.terminate();p.wait(timeout=5)
        p=subprocess.Popen([recorder,rec_rc])
        try:
            w=wait(lambda:locate(b'Recorder'),'Recorder window')
            focus(d,w,2,0);sync(d,0)
            # Macro > Record (second row), Keep fixture, then Macro > Run.
            click(79,12);click(81,62)
            click(65,53)
            click(79,12);click(81,38)
            wait(lambda:[pixel(w,x,277) for x in (150,205,260)]==[0xa00000,0x00a000,0x0000a0], 'fixture playback pixels')
            click(350,54)  # Stop preview; preview pixels remain visible.
            # File > New clears replay and macro rows.
            click(20,12);click(20,38)
            wait(lambda:pixel(w,150,277)==0xc0c0c0,'clear local fixture')
            print('RECORDER_RUST_POINTER_INPUT_PASS real X11 menu clicks and local color replay')
        finally:
            if p.poll() is None: p.terminate();p.wait(timeout=5)
finally:
    close(d)
