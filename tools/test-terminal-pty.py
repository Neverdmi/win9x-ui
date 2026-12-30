#!/usr/bin/env python3
"""Keyboard-to-PTY smoke test on a private Xvfb X11 display."""
import argparse
import ctypes as C
import os
from pathlib import Path
import subprocess
import tempfile
import time


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("terminal", type=Path)
    ap.add_argument("resource", type=Path)
    a = ap.parse_args()
    assert os.environ.get("DISPLAY", "").startswith(":"), "run on a private Xvfb display"
    x = C.CDLL("libX11.so.6")
    xt = C.CDLL("libXtst.so.6")
    D, W, P = C.c_void_p, C.c_ulong, C.POINTER
    def bind(lib, name, restype, *argtypes):
        f = getattr(lib, name)
        f.restype = restype
        f.argtypes = list(argtypes)
        return f
    open_display = bind(x, "XOpenDisplay", D, C.c_char_p)
    close_display = bind(x, "XCloseDisplay", C.c_int, D)
    default_root = bind(x, "XDefaultRootWindow", W, D)
    query_tree = bind(x, "XQueryTree", C.c_int, D, W, P(W), P(W), P(P(W)), P(C.c_uint))
    fetch_name = bind(x, "XFetchName", C.c_int, D, W, P(C.c_char_p))
    free = bind(x, "XFree", C.c_int, C.c_void_p)
    focus = bind(x, "XSetInputFocus", C.c_int, D, W, C.c_int, W)
    resize = bind(x, "XResizeWindow", C.c_int, D, W, C.c_uint, C.c_uint)
    keysym_code = bind(x, "XKeysymToKeycode", C.c_uint, D, C.c_ulong)
    mapping = bind(x, "XGetKeyboardMapping", P(C.c_ulong), D, C.c_ubyte, C.c_int, P(C.c_int))
    fake_key = bind(xt, "XTestFakeKeyEvent", C.c_int, D, C.c_uint, C.c_int, C.c_ulong)
    fake_motion=bind(xt,"XTestFakeMotionEvent",C.c_int,D,C.c_int,C.c_int,C.c_int,C.c_ulong)
    fake_button=bind(xt,"XTestFakeButtonEvent",C.c_int,D,C.c_uint,C.c_int,C.c_ulong)
    selection_owner=bind(x,"XGetSelectionOwner",W,D,W)
    get_image=bind(x,"XGetImage",D,D,W,C.c_int,C.c_int,C.c_uint,C.c_uint,C.c_ulong,C.c_int)
    get_pixel=bind(x,"XGetPixel",C.c_ulong,D,C.c_int,C.c_int)
    destroy_image=bind(x,"XDestroyImage",C.c_int,D)
    sync = bind(x, "XSync", C.c_int, D, C.c_int)
    intern = bind(x, "XInternAtom", W, D, C.c_char_p, C.c_int)
    prop = bind(x, "XGetWindowProperty", C.c_int,
                D, W, W, C.c_long, C.c_long, C.c_int, W,
                P(W), P(C.c_int), P(W), P(W), P(C.POINTER(C.c_ubyte)))
    d = open_display(None)
    assert d
    p = None
    with tempfile.TemporaryDirectory(prefix="terminal-pty-test-") as home:
        try:
            env = dict(os.environ, HOME=home, PS1="winui-test$ ", PROMPT_COMMAND="")
            p = subprocess.Popen([str(a.terminal), str(a.resource), "--pty-x11-test"], env=env)
            root = default_root(d)
            window = None
            for _ in range(100):
                rr, parent, children, count = W(), W(), P(W)(), C.c_uint()
                assert query_tree(d, root, C.byref(rr), C.byref(parent), C.byref(children), C.byref(count))
                try:
                    for i in range(count.value):
                        title = C.c_char_p()
                        if fetch_name(d, children[i], C.byref(title)):
                            try:
                                if title.value == b"Terminal":
                                    window = children[i]
                                    break
                            finally:
                                free(title)
                finally:
                    if children:
                        free(children)
                if window:
                    break
                time.sleep(.05)
            assert window, "Terminal did not map"
            atom = intern(d, b"_WIN31_TERMINAL_TEST_SCREEN", 0)
            def rows(raw=False):
                kind, fmt, n, remaining, data = W(), C.c_int(), W(), W(), P(C.c_ubyte)()
                r = prop(d, window, atom, 0, 8192, 0, 0, C.byref(kind),
                         C.byref(fmt), C.byref(n), C.byref(remaining), C.byref(data))
                assert r == 0
                try:
                    if fmt.value != 8 or not data:
                        return []
                    return [line if raw else line.strip() for line in C.string_at(data, n.value).splitlines()]
                finally:
                    if data:
                        free(data)
            def wait_for(line, count=1):
                for _ in range(300):
                    if rows().count(line) >= count:
                        return
                    if p.poll() is not None:
                        raise AssertionError(f"terminal exited early {p.returncode}")
                    time.sleep(.05)
                raise AssertionError(f"missing {line!r}; screen={rows()}")
            def key(k, control=False, shift=False):
                code = keysym_code(d, k)
                assert code, hex(k)
                n = C.c_int()
                keys = mapping(d, code, 1, C.byref(n))
                try:
                    shifted = n.value > 1 and keys[0] != k and keys[1] == k
                finally:
                    free(keys)
                mods = [keysym_code(d, m) for m in (([0xffe1] if shifted or shift else []) + ([0xffe3] if control else []))]
                for m in mods:
                    assert fake_key(d, m, 1, 0)
                assert fake_key(d, code, 1, 0)
                assert fake_key(d, code, 0, 0)
                for m in reversed(mods):
                    assert fake_key(d, m, 0, 0)
                sync(d, 0)
            def type_line(line):
                for ch in line:
                    key(ord(ch))
                key(0xff0d)
            # The screen property is published after map and PTY startup.
            # Wait before focusing, since WM_NAME may appear on an unmapped
            # window when the host is busy compiling in parallel.
            for _ in range(100):
                if any(b"$" in row or b"#" in row for row in rows()):
                    break
                time.sleep(.05)
            else:
                raise AssertionError("Terminal did not publish its shell prompt")
            focus(d, window, 1, 0)
            sync(d, 0)
            # The exact answer isn't present in the echoed command.
            type_line("echo $((19+23))")
            wait_for(b"42")
            key(0xff52)  # Up arrow: Bash/readline history
            key(0xff0d)
            wait_for(b"42", 2)
            # Actual X11 configure events must update BOTH viewport grid
            # and the live controlling PTY size observed by the shell.
            def change_size(width,height,nrows,ncols):
                resize(d,window,width,height);sync(d,0)
                for _ in range(300):
                    lines=rows(raw=True)
                    if len(lines)==nrows and all(len(line)==ncols for line in lines):
                        break
                    time.sleep(.05)
                else:
                    raise AssertionError(f"terminal grid did not resize to {nrows}x{ncols}")
                # WSL1 lacks slave stty termios support; the app itself
                # checks master TIOCGWINSZ after the syscall. Native Linux
                # additionally must report the exact size via stty.
                wsl1=os.uname().release.startswith("4.4.") and os.uname().release.endswith("-Microsoft")
                if not wsl1:
                    type_line("stty size")
                    wait_for(f"{nrows} {ncols}".encode())
                else:
                    print(f"WSL1: {nrows}x{ncols} grid and master readback, slave stty unavailable")
            change_size(736,568,32,120)
            assert rows().count(b"42")>=2, "existing output lost on expand"
            change_size(256,248,12,40)
            print("TERMINAL_X11_RESIZE_PASS actual ConfigureNotify and screen grid; PTY readback")
            type_line("sleep 30")
            time.sleep(.3)
            key(ord("c"), control=True)
            type_line("echo $((10+11))")
            wait_for(b"21")
            change_size(736,568,32,120)
            time.sleep(.3)
            russian="Привет, мир! ┌─┐"
            encoded="".join(f"\\u{ord(ch):04x}" for ch in russian)
            type_line("printf '\\033[2J\\033[H\\033[48;2;17;34;51m  \\033[48;5;196m  \\033[44m  \\033[0m\\n'")
            time.sleep(.3)
            type_line("printf '\\033[2;1H\\033[2K"+encoded+"\\n'")
            wait_for(russian.encode())
            im=get_image(d,window,0,0,736,568,0xffffffffffffffff,2)
            assert im
            try:
                for x, expected in [(10,0x112233),(22,0xff0000),(34,0x1645aa),(46,0xffffff)]:
                    assert get_pixel(im,x,28)==expected,hex(get_pixel(im,x,28))
                for col in range(6):
                    glyph={get_pixel(im,8+col*6+x,44+y) for x in range(6) for y in range(16)}
                    assert 0x000000 in glyph and 0xffffff in glyph, glyph
                preview=os.environ.get("WINUI_TERMINAL_PREVIEW")
                if preview:
                    with open(preview,"wb") as f:
                        f.write(b"P6\n736 568\n255\n")
                        f.write(bytes(v for y in range(568) for x in range(736) for v in ((get_pixel(im,x,y)>>16)&255,(get_pixel(im,x,y)>>8)&255,get_pixel(im,x,y)&255)))
            finally:
                destroy_image(im)
            print("TERMINAL_RENDER_COLOR_UTF8_PASS truecolor, indexed, ANSI, actual Cyrillic glyphs")
            if subprocess.run(["sh","-c","command -v vim"],stdout=subprocess.DEVNULL).returncode==0:
                type_line("vim -Nu NONE -i NONE -n")
                for _ in range(300):
                    if any(b"VIM" in line or b"Vi IMproved" in line for line in rows()):break
                    time.sleep(.05)
                else:raise AssertionError(f"vim alternate screen missing: {rows()}")
                key(0xff1b)
                type_line(":q!")
                wait_for(russian.encode())
                print("TERMINAL_VIM_ALTERNATE_PASS real vim, restored main screen")
            cmd="echo $((4321+8765))"
            type_line("printf '\\033[2J\\033[H"+cmd+"\\n'")
            wait_for(cmd.encode())
            time.sleep(.5)
            fake_motion(d,0,9,33,0);fake_button(d,1,1,0)
            fake_motion(d,0,8+6*(len(cmd)-1)+2,33,0);fake_button(d,1,0,0);sync(d,0)
            time.sleep(.15)
            selection_image=get_image(d,window,0,0,736,568,0xffffffffffffffff,2)
            assert selection_image
            try:
                assert get_pixel(selection_image,10,28)==0x000080
            finally:
                destroy_image(selection_image)
            key(ord("C"),control=True,shift=True)
            time.sleep(.15)
            assert selection_owner(d,intern(d,b"CLIPBOARD",0))==window,"copy did not own clipboard"
            key(ord("V"),control=True,shift=True)
            time.sleep(.2)
            key(0xff0d)
            wait_for(b"13086")
            print("TERMINAL_CLIPBOARD_PASS mouse selection, X11 copy/paste, shell result")
            type_line("exit")
            assert p.wait(timeout=5) == 0
            print("TERMINAL_PTY_X11_PASS real keyboard, Bash output, history, Ctrl+C, exit")
        finally:
            if p is not None and p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait()
            close_display(d)


if __name__ == "__main__":
    main()
