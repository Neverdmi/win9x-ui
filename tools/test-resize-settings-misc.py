"""Actual X11 ConfigureNotify + input tests on an isolated Xvfb.

Run: xvfb-run -a python3 tools/test-resize-settings-misc.py RESOURCE_ROOT BIN_DIR
No real system configuration is changed; Settings is only read and closed.
"""
import ctypes as C
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

x = C.CDLL('libX11.so.6')
t = C.CDLL('libXtst.so.6')
D = C.c_void_p
W = C.c_ulong
I = C.c_int
U = C.c_uint
P = C.POINTER

def sig(name, args, restype=I, lib=x):
    fn = getattr(lib, name)
    fn.argtypes = args
    fn.restype = restype
    return fn

sig('XOpenDisplay', [C.c_char_p], D)
sig('XCloseDisplay', [D]); sig('XSync', [D, I]); sig('XFree', [D]); sig('XDefaultRootWindow', [D], W)
sig('XQueryTree',[D,W,P(W),P(W),P(P(W)),P(U)])
sig('XResizeWindow',[D,W,U,U]); sig('XSetInputFocus',[D,W,I,W])
sig('XKeysymToKeycode',[D,W],U)
sig('XGetImage',[D,W,I,I,U,U,W,I],D); sig('XGetPixel',[D,I,I],W); sig('XDestroyImage',[D])
sig('XGetGeometry',[D,W,P(W),P(I),P(I),P(U),P(U),P(U),P(U)])
sig('XTestFakeMotionEvent',[D,I,I,I,W],lib=t)
sig('XTestFakeButtonEvent',[D,U,I,W],lib=t)
sig('XTestFakeKeyEvent',[D,U,I,W],lib=t)

class Hints(C.Structure):
    _fields_ = [('flags', C.c_long), ('x', I), ('y', I), ('width', I), ('height', I), ('min_width', I), ('min_height', I), ('max_width', I), ('max_height', I), ('width_inc', I), ('height_inc', I), ('min_aspect_num', I), ('min_aspect_den', I), ('max_aspect_num', I), ('max_aspect_den', I), ('base_width', I), ('base_height', I), ('win_gravity', I)]
sig('XGetWMNormalHints',[D,W,P(Hints),P(C.c_long)])

assert len(sys.argv)==3, 'RESOURCE_ROOT BIN_DIR required'
assert os.environ.get('DISPLAY'), 'Use an isolated Xvfb'
src, bins = map(Path, sys.argv[1:])
d = x.XOpenDisplay(None)
assert d
root = x.XDefaultRootWindow(d)

def windows():
    a,b,children,n=W(),W(),P(W)(),U()
    assert x.XQueryTree(d,root,C.byref(a),C.byref(b),C.byref(children),C.byref(n))
    try: return set(children[:n.value])
    finally:
        if children: x.XFree(children)

def geom(w):
    a,xx,yy,ww,hh,border,depth=W(),I(),I(),U(),U(),U(),U()
    assert x.XGetGeometry(d,w,C.byref(a),C.byref(xx),C.byref(yy),C.byref(ww),C.byref(hh),C.byref(border),C.byref(depth))
    return xx.value,yy.value,ww.value,hh.value

def wait(pred,secs=5):
    end=time.monotonic()+secs
    while time.monotonic()<end:
        v=pred()
        if v:return v
        time.sleep(.08)
    raise AssertionError('timed out waiting for application')

def resize(w,ww,hh):
    x.XResizeWindow(d,w,ww,hh);x.XSync(d,0)
    wait(lambda:geom(w)[2:]==(ww,hh));time.sleep(.3)

def click(w,xx,yy,button=1):
    wx,wy,_,_=geom(w)
    t.XTestFakeMotionEvent(d,0,wx+xx,wy+yy,0)
    t.XTestFakeButtonEvent(d,button,1,0);t.XTestFakeButtonEvent(d,button,0,0)
    x.XSync(d,0);time.sleep(.12)

def key(w,keysym):
    x.XSetInputFocus(d,w,1,0)
    code=x.XKeysymToKeycode(d,keysym)
    t.XTestFakeKeyEvent(d,code,1,0);t.XTestFakeKeyEvent(d,code,0,0);x.XSync(d,0);time.sleep(.2)

def pixel(w,xx,yy):
    return image(w,xx,yy,1,1)[0]

def image(w,xx,yy,ww,hh):
    img=x.XGetImage(d,w,xx,yy,ww,hh,C.c_ulong(-1).value,2)
    assert img
    try:return tuple(x.XGetPixel(img,px,py) for py in range(hh) for px in range(ww))
    finally:x.XDestroyImage(img)

def size_hints(w,fixed=False):
    h=Hints(); supplied=C.c_long()
    assert x.XGetWMNormalHints(d,w,C.byref(h),C.byref(supplied))
    assert h.flags & 16 and h.min_width>0 and h.min_height>0
    if fixed:
        assert h.flags & 32 and (h.min_width,h.min_height)==(h.max_width,h.max_height)==geom(w)[2:]
    else: assert not h.flags & 32
    return h.min_width,h.min_height

class App:
    def __init__(self,exe,*args): self.exe=exe;self.args=args
    def __enter__(self):
        before=windows();self.log=tempfile.TemporaryFile();self.proc=subprocess.Popen([str(bins/self.exe),*map(str,self.args)],stdout=self.log,stderr=self.log)
        self.win=wait(lambda:next(iter(windows()-before),None));time.sleep(.25);return self
    def __exit__(self,*exc):
        if self.proc.poll() is None:self.proc.terminate()
        self.proc.wait(timeout=5);self.log.seek(0);out=self.log.read().decode(errors='replace');self.log.close()
        print(self.exe,out.strip())
    def output(self):
        at=self.log.tell();self.log.seek(0);s=self.log.read().decode(errors='replace');self.log.seek(at);return s

control=src/'core/shell/control';clip=src/'apps/clipbrd';pm=src/'core/shell/printman';pack=src/'apps/packager'
try:
    with App('control-panel',src,'--x11') as a:
        w=a.win;minimum=size_hints(w);assert minimum[0]>=300 and minimum[1]>=131
        resize(w,660,360)
        assert pixel(w,645,349)==pixel(w,645,9), 'status must follow resized bottom'
        resize(w,*minimum)
        click(w,100,42,5);click(w,100,42,5)
        click(w,50,42);click(w,50,42)
        wait(lambda:'CPL_ORIGINAL_DBLCLK child=8' in a.output())
        print('CONTROL_PANEL_RESIZE_SCROLL_HIT_PASS')
    with App('control-panel','--settings') as a:
        w=a.win;assert size_hints(w)==(500,352)
        resize(w,700,440)
        assert pixel(w,650,200)==pixel(w,500,200), 'new white content pane width'
        resize(w,500,352)
        resize(w,700,440)
        click(w,630,420)
        assert wait(lambda:a.proc.poll() is not None) and a.proc.returncode==0
        print('MODERN_SETTINGS_RESIZE_CLOSE_HIT_PASS')
    with App('control-keyboard',control/'CONTROL.H',control/'messages/usa/CONTROL.RC','--x11') as a:
        assert size_hints(a.win,True)==(340,232)
        print('KEYBOARD_FIXED_HINTS_PASS')
    with App('clipboard-native',clip/'CLIPBRD.H',clip/'messages/usa/CLIPBRD.RC') as a:
        w=a.win;minimum=size_hints(w);assert minimum[0]>=400 and minimum[1]>=180
        resize(w,*minimum);resize(w,650,400)
        assert pixel(w,640,385)==pixel(w,640,8)
        before=image(w,8,30,160,20)
        key(w,0xffff)
        click(w,350,250) # moved No button after resize
        assert image(w,8,30,160,20)==before
        key(w,0xffff)
        click(w,250,250) # moved Yes button after resize
        assert image(w,8,30,160,20)!=before
        print('CLIPBOARD_RESIZE_CONFIRM_HIT_PASS')
    with App('printman-native',pm/'SPOOLER.H',pm/'SPOOLIDS.H',pm/'messages/usa/SPOOLER.RC') as a:
        w=a.win;minimum=size_hints(w);assert minimum[0]>=360 and minimum[1]>=210
        resize(w,*minimum);resize(w,760,420)
        assert pixel(w,730,200)!=pixel(w,745,405), 'expanded white queue pane'
        before=pixel(w,710,120)
        click(w,710,120)
        assert pixel(w,710,120)!=before, 'selection fills resized queue row'
        click(w,0,105)
        assert pixel(w,710,120)!=before, 'outside click cannot select another row'
        print('PRINTMAN_RESIZE_QUEUE_HIT_PASS')
    with App('packager-native',pack) as a:
        w=a.win;minimum=size_hints(w);assert minimum[0]>=330 and minimum[1]>=300
        resize(w,*minimum)
        before=windows()
        click(w,80,12);click(w,80,245) # original Label item must remain reachable at smallest size
        modal=wait(lambda:next(iter(windows()-before),None))
        assert size_hints(modal,True)[0]>0
        key(modal,0xff1b)
        wait(lambda:modal not in windows())
        resize(w,800,460)
        assert pixel(w,790,200)!=pixel(w,798,200), 'expanded right content pane'
        print('PACKAGER_RESIZE_PANES_AND_FIXED_DIALOG_PASS')
finally:
    x.XCloseDisplay(d)
