#!/usr/bin/env python3
"""Read-only File Manager GUI integration test on an isolated Xvfb."""
import ctypes as C
import os
import pathlib
import re
import select
import subprocess
import sys
import tempfile
import time

def run(source, binary):
    # Never send synthetic events to the caller's own DISPLAY.
    read_fd, write_fd = os.pipe()
    server = subprocess.Popen(
        ["Xvfb", "-displayfd", str(write_fd), "-screen", "0", "800x600x24", "-nolisten", "tcp"],
        pass_fds=(write_fd,),
        stderr=subprocess.PIPE,
    )
    os.close(write_fd)
    try:
        if not select.select([read_fd], [], [], 10)[0]:
            raise RuntimeError("Xvfb startup timed out")
        display_num = os.read(read_fd, 64).decode().strip()
        if not display_num.isdigit():
            raise RuntimeError("isolated display not ready")
        display = ":" + display_num
        test(source, binary, display)
    finally:
        os.close(read_fd)
        server.terminate()
        server.communicate(timeout=5)

def test(source, binary, display):
    x = C.CDLL("libX11.so.6")
    t = C.CDLL("libXtst.so.6")
    x.XOpenDisplay.argtypes = [C.c_char_p]
    x.XOpenDisplay.restype = C.c_void_p
    x.XSync.argtypes = [C.c_void_p, C.c_int]
    x.XDefaultRootWindow.argtypes = [C.c_void_p]
    x.XDefaultRootWindow.restype = C.c_ulong
    x.XQueryTree.argtypes = [
        C.c_void_p, C.c_ulong, C.POINTER(C.c_ulong), C.POINTER(C.c_ulong),
        C.POINTER(C.POINTER(C.c_ulong)), C.POINTER(C.c_uint),
    ]
    x.XFetchName.argtypes = [C.c_void_p, C.c_ulong, C.POINTER(C.c_char_p)]
    x.XFree.argtypes = [C.c_void_p]
    x.XCloseDisplay.argtypes = [C.c_void_p]
    t.XTestFakeMotionEvent.argtypes = [C.c_void_p, C.c_int, C.c_int, C.c_int, C.c_ulong]
    t.XTestFakeButtonEvent.argtypes = [C.c_void_p, C.c_uint, C.c_int, C.c_ulong]
    d = x.XOpenDisplay(display.encode())
    if not d:
        raise RuntimeError("cannot open isolated display")

    try:
        with tempfile.TemporaryDirectory(prefix="winfile-native-test-") as path:
            root = pathlib.Path(path)
            (root / "subfolder").mkdir()
            (root / "subfolder" / "nested").mkdir()
            (root / "alpha.txt").write_text("A")
            (root / "big.txt").write_text("ABCDE")
            proc = subprocess.Popen(
                [binary, str(source), path],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                env={**os.environ, "DISPLAY": display},
            )
            def click(a, b, pause=0.4):
                assert t.XTestFakeMotionEvent(d, 0, a, b, 0)
                assert t.XTestFakeButtonEvent(d, 1, 1, 0)
                assert t.XTestFakeButtonEvent(d, 1, 0, 0)
                x.XSync(d, 0)
                time.sleep(pause)
            def wait_window(title, exists=True):
                for _ in range(200):
                    rt = C.c_ulong(); parent = C.c_ulong()
                    children = C.POINTER(C.c_ulong)(); n = C.c_uint()
                    x.XQueryTree(d, x.XDefaultRootWindow(d), C.byref(rt), C.byref(parent), C.byref(children), C.byref(n))
                    ready = False
                    for i in range(n.value):
                        name = C.c_char_p()
                        if x.XFetchName(d, children[i], C.byref(name)):
                            ready |= name.value == title
                            x.XFree(name)
                    if children:
                        x.XFree(children)
                    if ready == exists:
                        time.sleep(.5)
                        return
                    time.sleep(.1)
                raise RuntimeError(f"window state timeout {title!r}: exists={exists}")
            try:
                caption = re.search(r'(?m)^OTHERDLG DIALOG[^\n]*\nCAPTION "([^"]+)"', (source/"messages/usa/WINFILE.DLG").read_text(encoding="latin-1")).group(1).encode("ascii")
                wait_window(b"File Manager - native Linux port")
                click(180,12) # View menu
                click(180,277) # sort by size
                click(30,95) # tree child expansion marker
                click(60,115) # nested tree directory
                click(30,75) # root label
                click(125,12) # original Tree menu
                click(125,110) # collapse branch
                click(125,12)
                click(125,38) # expand one level
                click(180,12)
                click(180,86) # directory only
                click(180,12)
                click(180,38) # combined layout
                click(260,95,.1) # directory row, double-click
                click(260,95,.1)
                click(180,12) # View -> Partial Details
                click(180,198)
                wait_window(caption)
                click(32,57) # disable date
                click(32,77) # disable time
                click(32,97) # disable attributes
                click(280,100) # Help callback
                click(280,24) # OK
                wait_window(caption,False)
                click(180,12)
                click(180,198)
                wait_window(caption)
                click(32,37) # disable size, but cancel
                click(280,57)
                wait_window(caption,False)
                time.sleep(1)
            finally:
                proc.terminate()
                out, err = proc.communicate(timeout=5)
            print(out, err)
            sort = int(re.search(r"(?m)^#define\s+IDD_SIZE\s+(\d+)", (source/"WFDLGS.H").read_text()).group(1))
            assert f"WINFILE_SORT {sort}" in out
            assert "WINFILE_ORIGINAL_TREE_PROOF_OK" in out
            assert f"WINFILE_TREE_EXPAND {root/'subfolder'}" in out
            assert f"WINFILE_TREE_OPEN {root/'subfolder'/'nested'}" in out
            assert f"WINFILE_TREE_COLLAPSE {root}" in out
            assert "WINFILE_PANES IDM_DIRONLY" in out
            assert "WINFILE_PANES IDM_BOTH" in out
            assert f"WINFILE_OPEN {root/'subfolder'}" in out
            assert "WINFILE_OTHERDLG_PROOF_OK" in out
            view_header=(source/"WINFILE.H").read_text(encoding="latin-1")
            def bit(key):
                return int(re.search(r"(?m)^#define\s+"+key+r"\s+(0x[0-9a-fA-F]+|\d+)",view_header).group(1),0)
            all_details=sum(bit("VIEW_"+k) for k in ["SIZE","DATE","TIME","FLAGS"])
            size=bit("VIEW_SIZE")
            assert f"WINFILE_OTHERDLG_APPLY {all_details} {size}" in out
            assert "WINFILE_OTHERDLG_HELP 1" in out
            assert f"WINFILE_OTHERDLG_CANCEL {size}" in out
            columns=re.findall(r"(?m)^WINFILE_COLUMNS (.*)$",out)
            assert len(columns)==2 and columns[0]==columns[1]
            assert "Bytes" in columns[0] and all(x not in columns[0] for x in ("Date","Time","Attr"))
    finally:
        x.XCloseDisplay(d)
    print("WINFILE_X11_CLICK_SORT_TREE_AND_OTHERDLG_PASS")

if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: prepare-winfile-test.py SOURCE_ROOT WINFILE_NATIVE_BINARY")
    run(pathlib.Path(sys.argv[1]).resolve(strict=True), str(pathlib.Path(sys.argv[2]).resolve(strict=True)))
