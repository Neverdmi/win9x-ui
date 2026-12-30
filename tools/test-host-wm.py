"""Isolated X11 host integration smoke test; run with xvfb-run -a."""
import ctypes as C
import os
import subprocess
import sys
import time

if len(sys.argv) != 2 or not os.environ.get("DISPLAY", "").startswith(":"):
    raise SystemExit("usage: xvfb-run -a python3 tools/test-host-wm.py /path/to/win31-host-wm")
lib = C.CDLL("libX11.so.6")
P = C.c_void_p
U = C.c_ulong
I = C.c_int

def bind(name, args, result=I):
    f = getattr(lib, name)
    f.argtypes = args
    f.restype = result
    return f

open_display = bind("XOpenDisplay", [C.c_char_p], P)
close_display = bind("XCloseDisplay", [P])
root_window = bind("XDefaultRootWindow", [P], U)
create = bind("XCreateSimpleWindow", [P,U,I,I,C.c_uint,C.c_uint,C.c_uint,U,U], U)
map_window = bind("XMapWindow", [P,U])
move_resize = bind("XMoveResizeWindow", [P,U,I,I,C.c_uint,C.c_uint])
unmap = bind("XUnmapWindow", [P,U])
destroy = bind("XDestroyWindow", [P,U])
sync = bind("XSync", [P,I])
geom = bind("XGetGeometry", [P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I)] + [C.POINTER(C.c_uint)]*4)
focus = bind("XGetInputFocus", [P,C.POINTER(U),C.POINTER(I)])
atom = bind("XInternAtom", [P,C.c_char_p,I], U)
getprop = bind("XGetWindowProperty",[P,U,U,C.c_long,C.c_long,I,U,C.POINTER(U),C.POINTER(I),C.POINTER(U),C.POINTER(U),C.POINTER(P)])
free = bind("XFree",[P])
select = bind("XSelectInput",[P,U,C.c_long])
pending = bind("XPending",[P])
next_event = bind("XNextEvent",[P,P])
xt = C.CDLL("libXtst.so.6")
xt.XTestFakeMotionEvent.argtypes = [P,I,I,I,U]
xt.XTestFakeButtonEvent.argtypes = [P,C.c_uint,I,U]
display = open_display(None)
assert display
root = root_window(display)
cmd = [sys.argv[1],"--display",os.environ["DISPLAY"]]
proc = subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
def values(window, name):
    actual,fmt,n,after,ptr=U(),I(),U(),U(),P()
    rc=getprop(display,window,atom(display,name.encode(),0),0,1024,0,0,C.byref(actual),C.byref(fmt),C.byref(n),C.byref(after),C.byref(ptr))
    assert rc==0
    try:
        if not ptr or not n.value: return []
        assert fmt.value==32
        return list(C.cast(ptr,C.POINTER(U))[:n.value])
    finally:
        if ptr: free(ptr)
def wait_for(pred):
    for _ in range(100):
        sync(display,0)
        if pred(): return
        if proc.poll() is not None: raise RuntimeError("host WM exited early")
        time.sleep(.03)
    raise AssertionError("timed out waiting for observed X11 state")
def geometry(w):
    r,x,y=U(),I(),I()
    width,height,border,depth=(C.c_uint() for _ in range(4))
    assert geom(display,w,C.byref(r),C.byref(x),C.byref(y),C.byref(width),C.byref(height),C.byref(border),C.byref(depth))
    return x.value,y.value,width.value,height.value
try:
    wait_for(lambda: values(root,"_NET_ACTIVE_WINDOW")==[0])
    second=subprocess.run(cmd,capture_output=True,text=True,timeout=5)
    assert second.returncode!=0 and "cannot claim X11 root" in second.stderr
    a=create(display,root,10,10,120,90,0,0,0)
    b=create(display,root,200,10,80,60,0,0,0)
    map_window(display,a);sync(display,0)
    wait_for(lambda: values(root,"_NET_CLIENT_LIST")==[a] and values(root,"_NET_ACTIVE_WINDOW")==[a])
    map_window(display,b);sync(display,0)
    wait_for(lambda: values(root,"_NET_CLIENT_LIST")==[a,b] and values(root,"_NET_ACTIVE_WINDOW")==[b])
    f,rev=U(),I();focus(display,C.byref(f),C.byref(rev))
    assert f.value==b
    select(display,a,(1<<2)|(1<<3));sync(display,0)
    xt.XTestFakeMotionEvent(display,0,40,40,0);sync(display,0);time.sleep(.2)
    assert values(root,"_NET_ACTIVE_WINDOW")==[b]
    xt.XTestFakeButtonEvent(display,1,1,0);xt.XTestFakeButtonEvent(display,1,0,0);sync(display,0)
    wait_for(lambda:values(root,"_NET_ACTIVE_WINDOW")==[a])
    time.sleep(.15);sync(display,0)
    events=[]
    while pending(display):
        raw=C.create_string_buffer(192);next_event(display,raw)
        kind=C.cast(raw,C.POINTER(I)).contents.value
        if kind in (4,5):events.append(kind)
    assert events==[4,5],events

    move_resize(display,b,210,30,130,100);sync(display,0)
    wait_for(lambda: geometry(b)==(210,30,130,100))
    unmap(display,b);sync(display,0)
    wait_for(lambda: values(root,"_NET_CLIENT_LIST")==[a])
    destroy(display,a);sync(display,0)
    wait_for(lambda: values(root,"_NET_CLIENT_LIST")==[])
    print("HOST_WM_X11_PASS: ownership, map, focus, configure, withdraw, destroy")
finally:
    proc.terminate()
    out,err=proc.communicate(timeout=5)
    close_display(display)
    print(out.strip())
    if err: print(err,file=sys.stderr)
