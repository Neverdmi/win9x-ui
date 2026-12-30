#!/usr/bin/env python3
"""Actual X11 mouse and keyboard events on the native Program Manager group."""
import ctypes as C
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

assert len(sys.argv) == 2 and os.environ.get('DISPLAY', '').startswith(':')
repo = Path(__file__).resolve().parents[1]
exe = Path(sys.argv[1]).resolve()
source = repo / 'local-original/core/shell/progman'
x = C.CDLL('libX11.so.6')
t = C.CDLL('libXtst.so.6')
P, U, I, UI = C.c_void_p, C.c_ulong, C.c_int, C.c_uint

def bind(lib, name, args, result=I):
    fn = getattr(lib, name)
    fn.argtypes, fn.restype = args, result
    return fn

open_display = bind(x, 'XOpenDisplay', [C.c_char_p], P)
root_window = bind(x, 'XDefaultRootWindow', [P], U)
query = bind(x, 'XQueryTree', [P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
fetch = bind(x, 'XFetchName', [P,U,C.POINTER(P)])
free = bind(x, 'XFree', [P])
focus = bind(x, 'XSetInputFocus', [P,U,I,U])
resize = bind(x, 'XResizeWindow', [P,U,UI,UI])
sync = bind(x, 'XSync', [P,I])
close = bind(x, 'XCloseDisplay', [P])
keycode = bind(x, 'XKeysymToKeycode', [P,U], UI)
key = bind(t, 'XTestFakeKeyEvent', [P,UI,I,U])
move = bind(t, 'XTestFakeMotionEvent', [P,I,I,I,U])
button = bind(t, 'XTestFakeButtonEvent', [P,UI,I,U])
d = open_display(None)
assert d
root = root_window(d)

def locate():
    r, p, children, n = U(), U(), P(), UI()
    assert query(d, root, C.byref(r), C.byref(p), C.byref(children), C.byref(n))
    try:
        for w in C.cast(children, C.POINTER(U))[:n.value] if children else []:
            name = P()
            if fetch(d, w, C.byref(name)) and name:
                try:
                    if C.string_at(name) == b'Program Manager - Original group host proof':
                        return w
                finally:
                    free(name)
    finally:
        if children:
            free(children)

def wait(test):
    for _ in range(100):
        value = test()
        if value:
            return value
        if proc.poll() is not None:
            raise RuntimeError('group exited unexpectedly')
        time.sleep(.05)
    raise AssertionError('timeout')

def send(sym):
    code = keycode(d, sym)
    assert code
    key(d, code, 1, 0)
    key(d, code, 0, 0)
    sync(d, 0)
    time.sleep(.08)

def point(px, py):
    move(d, 0, px, py, 0)
    sync(d, 0)
    time.sleep(.07)

def click(px, py):
    point(px,py)
    button(d,1,1,0)
    button(d,1,0,0)
    sync(d,0)
    time.sleep(.08)

with tempfile.TemporaryDirectory(prefix='winui-progman-') as td:
    td = Path(td)
    marker = td / 'marker'
    helper = td / 'mark.py'
    helper.write_text('import pathlib,sys\np=pathlib.Path(sys.argv[1]);p.open("a").write(sys.argv[2]+"\\n")\n')
    mapping = td / 'launch.tsv'
    mapping.write_text(''.join(f'{i}\t{sys.executable}\t{helper}\t{marker}\t{i}\n' for i in range(5)))
    proc = subprocess.Popen([exe, '--fixture', source/'PMITEM.ICO', '--launch-map', mapping,
        '--menu', source/'messages/usa/PROGMAN.RC', '--header', source/'PROGMAN.H'])
    try:
        w = wait(locate)
        focus(d, w, 2, 0)
        sync(d, 0)
        send(0xff1b)  # Esc must not exit the desktop group
        assert proc.poll() is None
        send(0xff53)  # Right: select the next spatial icon
        send(0xff0d)
        wait(lambda: marker.exists() and marker.read_text() == '1\n')
        click(5, 8)  # open File menu
        point(20, 58)  # hover Open: must not run implicitly
        time.sleep(.15)
        assert marker.read_text() == '1\n'
        click(20, 58)  # File / Open launches selected item
        wait(lambda: marker.read_text() == '1\n1\n')
        click(5,8)
        point(62,8)  # hover switches to Options without launching
        click(62,39)  # unsupported option is disabled
        assert marker.read_text() == '1\n1\n'
        send(0xff1b)
        assert proc.poll() is None
        # Expand to six icon columns without changing icon identity or launches.
        resize(d,w,640,300);sync(d,0);time.sleep(.2)
        click(450,58);click(450,58)
        wait(lambda: marker.read_text()=='1\n1\n4\n')
        # Shrink to a two-column viewport. Wheel and click target the bottom
        # icon in the reflowed layout, rather than the pre-resize hit geometry.
        resize(d,w,300,180);sync(d,0);time.sleep(.2)
        point(100,100);button(d,5,1,0);button(d,5,0,0);sync(d,0);time.sleep(.15)
        click(50,139);click(50,139)
        wait(lambda:marker.read_text()=='1\n1\n4\n4\n')
        print('PROGMAN_RESIZE_SCROLL_PASS wider reflow and narrow scroll launch')
        print('PROGMAN_MOUSE_KEYBOARD_PASS escape, right/enter, hover does not launch, File/Open, disabled unmapped command')
    finally:
        proc.terminate()
        proc.wait(timeout=5)
        close(d)
