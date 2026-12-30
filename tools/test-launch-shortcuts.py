#!/usr/bin/env python3
"""Verify real Terminal/Settings hotkey launches through the desktop supervisor."""
import argparse
import ctypes as C
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import time

spec = importlib.util.spec_from_file_location("winui_test", Path(__file__).with_name("test-winui.py"))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


def wait_for(check):
    for _ in range(120):
        titles = probe.visible_groups()
        if check(titles):
            return titles
        time.sleep(0.1)
    raise RuntimeError(f"expected windows did not appear: {titles}")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("launcher", type=Path)
    ap.add_argument("bin_dir", type=Path)
    a = ap.parse_args()
    assert os.environ.get("DISPLAY", "").startswith(":"), "use isolated xvfb-run"
    assert not probe.visible_groups(), "test display must be empty"
    repo = Path(__file__).resolve().parents[1]
    with tempfile.TemporaryDirectory(prefix="winui-hotkeys-") as tmp:
        t = Path(tmp)
        home = t / "home"
        home.mkdir()
        env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(t / "config"),
                   WINUI_ROOT=str(repo), WINUI_BIN_DIR=str(a.bin_dir.resolve()),
                   WINUI_SESSION_DIR=str(t / "session"))
        with (t / "log").open("w+") as log:
            p = subprocess.Popen([str(a.launcher.resolve()), "session"],
                                 env=env, stdout=log, stderr=log)
            d = None
            try:
                wait_for(lambda titles: len([s for s in titles if s.startswith("Program Manager -")]) == 4)
                assert (t / "session/shortcuts.tsv").read_text().count("\n") == 4
                x = C.CDLL("libX11.so.6")
                xt = C.CDLL("libXtst.so.6")
                x.XOpenDisplay.argtypes = [C.c_char_p]
                x.XOpenDisplay.restype = C.c_void_p
                x.XKeysymToKeycode.argtypes = [C.c_void_p, C.c_ulong]
                x.XKeysymToKeycode.restype = C.c_ubyte
                x.XSync.argtypes = [C.c_void_p, C.c_int]
                x.XCloseDisplay.argtypes = [C.c_void_p]
                xt.XTestFakeKeyEvent.argtypes = [C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
                d = x.XOpenDisplay(None)
                assert d
                def hotkey(key, modifiers=(0xffeb,)):
                    mods = [x.XKeysymToKeycode(d, sym) for sym in modifiers]
                    code = x.XKeysymToKeycode(d, key)
                    assert code and all(mods)
                    for k in mods + [code]:
                        xt.XTestFakeKeyEvent(d,k,1,0)
                    for k in [code] + list(reversed(mods)):
                        xt.XTestFakeKeyEvent(d,k,0,0)
                    x.XSync(d,0)
                hotkey(0xff0d)
                titles = wait_for(lambda ts:any("Terminal" in s for s in ts))
                print("WINUI_HOTKEY_TERMINAL_PASS", titles)
                hotkey(ord("s"))
                titles = wait_for(lambda ts:any("Settings" in s for s in ts))
                print("WINUI_HOTKEY_SETTINGS_PASS", titles)
                hotkey(ord("e"))
                titles = wait_for(lambda ts:any("File Manager" in s for s in ts))
                print("WINUI_HOTKEY_FILES_PASS", titles)
                hotkey(0xff1b, (0xffe3, 0xffe1))
                titles = wait_for(lambda ts:any("Task List" in s for s in ts))
                print("WINUI_HOTKEY_TASKS_PASS", titles)
            finally:
                if d:
                    x.XCloseDisplay(d)
                if p.poll() is None:
                    p.terminate()
                try:
                    p.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait()
                log.seek(0)
                print(log.read())
            assert p.returncode == 0


if __name__ == "__main__":
    main()