#!/usr/bin/env python3
"""Check the original normal cursor's actual pixels in a private X11 server."""
import argparse
import ctypes as C
import os
from pathlib import Path
import subprocess
import time


class CursorImage(C.Structure):
    _fields_ = [
        ("x", C.c_short), ("y", C.c_short),
        ("width", C.c_ushort), ("height", C.c_ushort),
        ("xhot", C.c_ushort), ("yhot", C.c_ushort),
        ("serial", C.c_ulong), ("pixels", C.POINTER(C.c_ulong)),
    ]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("wm", type=Path)
    ap.add_argument("driver", type=Path)
    a = ap.parse_args()
    display = os.environ["DISPLAY"]
    assert display.startswith(":"), "use a private xvfb-run display"
    x11 = C.CDLL("libX11.so.6")
    fixes = C.CDLL("libXfixes.so.3")
    dpy = C.c_void_p
    window = C.c_ulong
    x11.XOpenDisplay.argtypes = [C.c_char_p]
    x11.XOpenDisplay.restype = dpy
    x11.XDefaultRootWindow.argtypes = [dpy]
    x11.XDefaultRootWindow.restype = window
    x11.XCreateSimpleWindow.argtypes = [
        dpy, window, C.c_int, C.c_int, C.c_uint, C.c_uint,
        C.c_uint, C.c_ulong, C.c_ulong]
    x11.XCreateSimpleWindow.restype = window
    x11.XMapWindow.argtypes = [dpy, window]
    x11.XWarpPointer.argtypes = [
        dpy, window, window, C.c_int, C.c_int, C.c_uint, C.c_uint, C.c_int, C.c_int]
    x11.XSync.argtypes = [dpy, C.c_int]
    x11.XFree.argtypes = [C.c_void_p]
    x11.XCloseDisplay.argtypes = [dpy]
    fixes.XFixesGetCursorImage.argtypes = [dpy]
    fixes.XFixesGetCursorImage.restype = C.POINTER(CursorImage)
    p = subprocess.Popen([str(a.wm.resolve()), str(a.driver/"CONFIG.ASM"),
                          str(a.driver/"RC_MED.RC"), "--display", display],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    d = None
    try:
        assert p.stdout.readline().startswith("NATIVE_X11_HOST_WM_READY"), p.stderr.read()
        d = x11.XOpenDisplay(None)
        assert d
        root = x11.XDefaultRootWindow(d)

        def visible_pixels(target, x, y):
            x11.XWarpPointer(d, 0, target, 0, 0, 0, 0, x, y)
            x11.XSync(d, 0)
            time.sleep(.25)
            ptr = fixes.XFixesGetCursorImage(d)
            assert ptr
            try:
                img = ptr.contents
                assert (img.width, img.height, img.xhot, img.yhot) == (32, 32, 0, 0)
                px = [v & 0xffffffff for v in img.pixels[:1024]]
                counts = [px.count(v) for v in (0xff000000, 0xffffffff, 0)]
                assert counts == [53, 73, 898], counts
                return counts
            finally:
                x11.XFree(ptr)

        print("ORIGINAL_CURSOR_ROOT_PASS", visible_pixels(root, 30, 30))
        child = x11.XCreateSimpleWindow(d, root, 100, 100, 220, 150, 0, 0, 0xffffff)
        x11.XMapWindow(d, child)
        x11.XSync(d, 0)
        time.sleep(.5)
        print("ORIGINAL_CURSOR_WINDOW_PASS", visible_pixels(child, 30, 30))
    finally:
        if d:
            x11.XCloseDisplay(d)
        if p.poll() is None:
            p.terminate()
        try:
            p.wait(timeout=3)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()


if __name__ == "__main__":
    main()