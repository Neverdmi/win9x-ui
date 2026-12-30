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
                for _ in range(120):
                    if rows().count(line) >= count:
                        return
                    if p.poll() is not None:
                        raise AssertionError(f"terminal exited early {p.returncode}")
                    time.sleep(.05)
                raise AssertionError(f"missing {line!r}; screen={rows()}")
            def key(k, control=False):
                code = keysym_code(d, k)
                assert code, hex(k)
                n = C.c_int()
                keys = mapping(d, code, 1, C.byref(n))
                try:
                    shifted = n.value > 1 and keys[0] != k and keys[1] == k
                finally:
                    free(keys)
                mods = [keysym_code(d, m) for m in (([0xffe1] if shifted else []) + ([0xffe3] if control else []))]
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
                for _ in range(120):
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
