#!/usr/bin/env python3
"""Exercise winui's startx handoff and a real full desktop on a private Xvfb."""
import argparse
import ctypes as C
import os
from pathlib import Path
import subprocess
import tempfile
import time


def visible_groups():
    x = C.CDLL("libX11.so.6")
    display_t = C.c_void_p
    ulong = C.c_ulong
    x.XOpenDisplay.argtypes = [C.c_char_p]
    x.XOpenDisplay.restype = display_t
    x.XDefaultRootWindow.argtypes = [display_t]
    x.XDefaultRootWindow.restype = ulong
    x.XInternAtom.argtypes = [display_t, C.c_char_p, C.c_int]
    x.XInternAtom.restype = ulong
    x.XGetWindowProperty.argtypes = [
        display_t, ulong, ulong, C.c_long, C.c_long, C.c_int, ulong,
        C.POINTER(ulong), C.POINTER(C.c_int), C.POINTER(ulong),
        C.POINTER(ulong), C.POINTER(C.c_void_p),
    ]
    x.XFetchName.argtypes = [display_t, ulong, C.POINTER(C.c_void_p)]
    x.XFree.argtypes = [C.c_void_p]
    x.XCloseDisplay.argtypes = [display_t]
    d = x.XOpenDisplay(None)
    if not d:
        raise RuntimeError("test requires a separate xvfb-run display")
    try:
        root = x.XDefaultRootWindow(d)
        atom = x.XInternAtom(d, b"_NET_CLIENT_LIST", 0)
        kind, fmt, count, remaining, ptr = ulong(), C.c_int(), ulong(), ulong(), C.c_void_p()
        rc = x.XGetWindowProperty(
            d, root, atom, 0, 64, 0, 0, C.byref(kind), C.byref(fmt),
            C.byref(count), C.byref(remaining), C.byref(ptr),
        )
        result = set()
        try:
            if rc == 0 and fmt.value == 32 and ptr:
                for w in C.cast(ptr, C.POINTER(ulong))[:count.value]:
                    name = C.c_void_p()
                    if x.XFetchName(d, w, C.byref(name)) and name:
                        result.add(C.string_at(name).decode("latin1"))
                        x.XFree(name)
        finally:
            if ptr:
                x.XFree(ptr)
        return result
    finally:
        x.XCloseDisplay(d)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument("build_dir", type=Path)
    a = parser.parse_args()
    exe = a.launcher.resolve()
    build = a.build_dir.resolve()
    repo = Path(__file__).resolve().parents[1]
    assert os.environ.get("DISPLAY", "").startswith(":"), "use xvfb-run"
    assert not visible_groups(), "test display must be empty"
    with tempfile.TemporaryDirectory(prefix="winui-test-") as tmp:
        t = Path(tmp)
        session = t / "session"
        env = dict(os.environ, WINUI_ROOT=str(repo), WINUI_SESSION_DIR=str(session))
        env.pop("WINUI_BUILD_DIR", None)
        env.pop("WINUI_BIN_DIR", None)
        if (build/"win31-framed-wm").is_file():
            # Normal Cargo layout: verify the launcher detects its real
            # executable directory without any path overrides.
            assert exe.parent == build
        else:
            # The older integrated builder put programs in build/bin.
            env["WINUI_BUILD_DIR"]=str(build)
        # A fake startx is used only to verify the handoff; real Xorg needs a VT.
        mock = t / "startx"
        mock.write_text('#!/bin/sh\nprintf "STARTX=%s\\n" "$@"\n')
        mock.chmod(0o700)
        start_env = dict(env, PATH=str(t) + ":" + env["PATH"])
        start_env.pop("DISPLAY", None)
        result = subprocess.check_output([exe, "start"], env=start_env, text=True)
        assert "STARTX=" + str(exe) in result, result
        assert "STARTX=session\nSTARTX=--\nSTARTX=-nolisten\nSTARTX=tcp" in result, result
        manifest = session / "session.json"
        assert manifest.is_file()
        prior = manifest.read_bytes()
        subprocess.run([exe, "start"], env=start_env, check=True, capture_output=True)
        for invalid in ("build", "prepare"):
            result = subprocess.run([exe, invalid], env=env, capture_output=True, text=True)
            assert result.returncode != 0 and "unknown command" in result.stderr
        assert manifest.read_bytes() == prior
        refused = subprocess.run([exe, "start"], env=env, capture_output=True, text=True)
        assert refused.returncode != 0 and "already set" in refused.stderr
        print("WINUI_STARTX_HANDOFF_PASS", flush=True)
        with (t / "session.log").open("w+") as log:
            p = subprocess.Popen([exe, "session"], env=env, stdout=log, stderr=log)
            try:
                want = {"Program Manager - " + name
                        for name in ("Main", "Accessories", "Games", "Desktop")}
                for _ in range(100):
                    if p.poll() is not None:
                        break
                    if want <= visible_groups():
                        print("WINUI_SESSION_GROUPS_PASS count=4", flush=True)
                        break
                    time.sleep(.2)
                else:
                    raise RuntimeError("native group windows did not appear")
                assert p.poll() is None, "desktop exited prematurely"
            finally:
                if p.poll() is None:
                    p.terminate()
                try:
                    p.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait()
                log.seek(0)
                contents = log.read()
                print(contents)
            assert p.returncode == 0 and "Session stopped" in contents, p.returncode
            print("WINUI_SESSION_SHUTDOWN_PASS")


if __name__ == "__main__":
    main()