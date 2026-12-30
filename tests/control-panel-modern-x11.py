"""Test Settings buttons with an isolated Xvfb and entirely mocked session tools."""
import ctypes as C
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

x = C.CDLL('libX11.so.6')
t = C.CDLL('libXtst.so.6')
x.XOpenDisplay.argtypes = [C.c_char_p]
x.XOpenDisplay.restype = C.c_void_p
x.XSync.argtypes = [C.c_void_p, C.c_int]
x.XCloseDisplay.argtypes = [C.c_void_p]
x.XDefaultRootWindow.argtypes = [C.c_void_p]
x.XDefaultRootWindow.restype = C.c_ulong
x.XQueryTree.argtypes = [C.c_void_p,C.c_ulong,C.POINTER(C.c_ulong),C.POINTER(C.c_ulong),C.POINTER(C.POINTER(C.c_ulong)),C.POINTER(C.c_uint)]
x.XFetchName.argtypes = [C.c_void_p,C.c_ulong,C.POINTER(C.c_char_p)]
x.XFree.argtypes = [C.c_void_p]
t.XTestFakeMotionEvent.argtypes = [C.c_void_p,C.c_int,C.c_int,C.c_int,C.c_ulong]
t.XTestFakeButtonEvent.argtypes = [C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
t.XTestFakeKeyEvent.argtypes = [C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
x.XKeysymToKeycode.argtypes = [C.c_void_p,C.c_ulong]
x.XKeysymToKeycode.restype = C.c_uint
x.XSetInputFocus.argtypes = [C.c_void_p,C.c_ulong,C.c_int,C.c_ulong]

MOCKS = {
'nmcli': '''case "$*" in
'-t -f DEVICE,TYPE,STATE,CONNECTION device status') printf 'wlan0:wifi:connected:Meow\neth0:ethernet:disconnected:--\n';;
'radio wifi') printf 'enabled\n';;
'-t -f UUID,TYPE,NAME connection show') printf 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee:wifi:Meow\n';;
'--wait 8 connection up uuid aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee'|'radio wifi off') printf '%s\n' "$*" >> "$TEST_LOG";;
*) exit 13;;
esac
''',
'xrandr': '''case "$*" in
'--query') printf 'Virtual-1 connected\n   1024x768 60.0*\n   800x600 60.0\n';;
'--output Virtual-1 --mode 800x600') printf '%s\n' "$*" >> "$TEST_LOG";;
*) exit 13;;
esac
''',
'pactl': '''case "$*" in
'get-sink-volume @DEFAULT_SINK@') printf 'Volume: front-left: 33000 / 50%%\n';;
'set-sink-volume @DEFAULT_SINK@ 55%') printf '%s\n' "$*" >> "$TEST_LOG";;
*) exit 13;;
esac
''',
'amixer': 'exit 13\n'
}
with tempfile.TemporaryDirectory() as folder:
    tmp = Path(folder)
    for n,body in MOCKS.items():
        f = tmp / n
        f.write_text('#!/bin/sh\n' + body)
        f.chmod(0o755)
    env = dict(os.environ, PATH=f'{tmp}:/usr/bin:/bin', TEST_LOG=str(tmp/'actions'), XDG_CONFIG_HOME=str(tmp/'config'))
    d=x.XOpenDisplay(None)
    assert d, 'Run on a dedicated Xvfb'
    root=x.XDefaultRootWindow(d)
    def window_present():
        a=C.c_ulong();b=C.c_ulong();ch=C.POINTER(C.c_ulong)();n=C.c_uint()
        x.XQueryTree(d,root,C.byref(a),C.byref(b),C.byref(ch),C.byref(n))
        found=0
        for i in range(n.value):
            name=C.c_char_p()
            if x.XFetchName(d,ch[i],C.byref(name)):
                if name.value == b'Control Panel - Settings': found=ch[i]
                x.XFree(name)
        if ch: x.XFree(ch)
        return found
    def click(px,py):
        assert t.XTestFakeMotionEvent(d,0,px,py,0)
        assert t.XTestFakeButtonEvent(d,1,1,0)
        assert t.XTestFakeButtonEvent(d,1,0,0)
        x.XSync(d,0)
        time.sleep(.8)
    p=subprocess.Popen([sys.argv[1], '--settings'],env=env)
    try:
        for _ in range(40):
            if window_present():break
            time.sleep(.1)
        assert window_present()
        time.sleep(.8)
        assert not (tmp/'actions').exists(), 'No mutations on launch'
        click(190,255) # saved profile
        click(350,255) # disable radio
        click(140,16) # display
        click(130,255) # next supported resolution
        click(190,255) # apply
        click(250,16) # Sound
        click(160,110) # +5%
        click(350,16) # Shortcut
        click(355,100) # defaults
        click(160,100) # capture close shortcut
        x.XSetInputFocus(d,window_present(),1,0)
        ctrl=x.XKeysymToKeycode(d,0xffe3)
        f9=x.XKeysymToKeycode(d,0xffc6)
        def chord():
            assert t.XTestFakeKeyEvent(d,ctrl,1,0)
            assert t.XTestFakeKeyEvent(d,f9,1,0)
            assert t.XTestFakeKeyEvent(d,f9,0,0)
            assert t.XTestFakeKeyEvent(d,ctrl,0,0)
            x.XSync(d,0);time.sleep(.8)
        chord()
        click(160,124) # try duplicate for cycle
        chord()
        click(355,124) # save
        for _ in range(40):
            if (tmp/'config/winui/keybindings.conf').exists(): break
            time.sleep(.1)
        assert (tmp/'config/winui/keybindings.conf').read_text().splitlines() == ['close=Ctrl+F9','cycle=Alt+Tab','maximize=Super+Up','minimize=Super+Down','terminal=Super+Return','settings=Super+s','files=Super+e','tasks=Ctrl+Shift+Escape']
        click(450,16) # System
        click(470,330) # close
        assert p.wait(timeout=4)==0
        assert (tmp/'actions').read_text().splitlines()==['--wait 8 connection up uuid aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee','radio wifi off','--output Virtual-1 --mode 800x600','set-sink-volume @DEFAULT_SINK@ 55%']
        print('MODERN_SETTINGS_MOCK_X11_PASS')
    finally:
        if p.poll() is None: p.terminate(); p.wait(timeout=3)
        x.XCloseDisplay(d)
