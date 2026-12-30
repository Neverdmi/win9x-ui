"""Native original USER frame smoke test on an isolated Xvfb display."""
import ctypes as C
import os
import subprocess
import sys
import time
if len(sys.argv)!=4 or not os.environ.get("DISPLAY","").startswith(":"):
    raise SystemExit("usage: xvfb-run -a python3 tools/test-framed-wm.py WM CONFIG.ASM RC_MED.RC")
x=C.CDLL("libX11.so.6"); t=C.CDLL("libXtst.so.6")
P=C.c_void_p; U=C.c_ulong; I=C.c_int; UI=C.c_uint
def bind(name,args,ret=I):
    f=getattr(x,name);f.argtypes=args;f.restype=ret;return f
op=bind("XOpenDisplay",[C.c_char_p],P)
rootfn=bind("XDefaultRootWindow",[P],U)
create=bind("XCreateSimpleWindow",[P,U,I,I,UI,UI,UI,U,U],U)
store=bind("XStoreName",[P,U,C.c_char_p])
mapw=bind("XMapWindow",[P,U])
destroy=bind("XDestroyWindow",[P,U])
query=bind("XQueryTree",[P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
geom=bind("XGetGeometry",[P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I)]+[C.POINTER(UI)]*4)
focus=bind("XGetInputFocus",[P,C.POINTER(U),C.POINTER(I)])
resize=bind("XResizeWindow",[P,U,UI,UI])
atom=bind("XInternAtom",[P,C.c_char_p,I],U)
protocol=bind("XSetWMProtocols",[P,U,C.POINTER(U),I])
pending=bind("XPending",[P])
nextev=bind("XNextEvent",[P,P])
image=bind("XGetImage",[P,U,I,I,UI,UI,U,I],P)
pixel=bind("XGetPixel",[P,I,I],U)
delimage=bind("XDestroyImage",[P])
free=bind("XFree",[P])
sync=bind("XSync",[P,I])
close=bind("XCloseDisplay",[P])
t.XTestFakeMotionEvent.argtypes=[P,I,I,I,U]
t.XTestFakeButtonEvent.argtypes=[P,UI,I,U]
display=op(None);assert display
root=rootfn(display)
proc=subprocess.Popen([sys.argv[1],sys.argv[2],sys.argv[3],"--display",os.environ["DISPLAY"]],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
def wait(pred):
    for _ in range(100):
        sync(display,0)
        result=pred()
        if result:return result
        if proc.poll() is not None: raise RuntimeError("framed WM failed")
        time.sleep(.04)
    raise AssertionError("timed out")
def parent(w):
    r,p,ptr,n=U(),U(),P(),UI()
    if not query(display,w,C.byref(r),C.byref(p),C.byref(ptr),C.byref(n)):return None
    if ptr:free(ptr)
    return p.value if p.value!=root else None
def geometry(w):
    r,xx,yy=U(),I(),I()
    w1,h1,b1,dep=(UI() for _ in range(4))
    assert geom(display,w,C.byref(r),C.byref(xx),C.byref(yy),C.byref(w1),C.byref(h1),C.byref(b1),C.byref(dep))
    return xx.value,yy.value,w1.value,h1.value
def selected():
    f,r=U(),I();focus(display,C.byref(f),C.byref(r));return f.value
def band(w):
    # Original caption frame pixel; sample away from glyph and title.
    im=image(display,w,0,0,100,20,(1<<64)-1,2)
    assert im
    try:return [pixel(im,a,b) for b in range(20) for a in range(100)]
    finally:delimage(im)
def point(x1,y1):
    t.XTestFakeMotionEvent(display,0,x1,y1,0);sync(display,0);time.sleep(.12)
def button(down):
    t.XTestFakeButtonEvent(display,1,int(down),0);sync(display,0);time.sleep(.12)
class Message(C.Structure):
    _fields_=[("type",I),("serial",U),("send_event",I),("display",P),("window",U),("message_type",U),("format",I),("data",C.c_long*5)]
try:
    assert proc.stdout.readline().startswith("NATIVE_X11_HOST_WM_READY original_frame=true")
    a=create(display,root,30,40,240,120,0,0,0xc0c0c0)
    store(display,a,b"First native client")
    dele=U(atom(display,b"WM_DELETE_WINDOW",0));assert protocol(display,a,C.byref(dele),1)
    mapw(display,a);sync(display,0)
    fa=wait(lambda:parent(a))
    wait(lambda:selected()==a)
    ca=geometry(a);assert ca[0]>0 and ca[1]>ca[0] and ca[2:]==(240,120),ca
    time.sleep(.5);active=band(fa)
    b=create(display,root,400,100,180,90,0,0,0xc0c0c0);store(display,b,b"Second native client");mapw(display,b);sync(display,0)
    fb=wait(lambda:parent(b))
    wait(lambda:selected()==b)
    time.sleep(.4);inactive=band(fa)
    assert active!=inactive
    resize(display,a,270,150);sync(display,0)
    wait(lambda:geometry(a)[2:]==(270,150))
    fx,fy,fw,fh=geometry(fa)
    assert fw>270 and fh>150
    # Drag from the original caption area, away from menu glyph.
    point(fx+80,fy+12);button(True);point(fx+130,fy+52);button(False)
    wait(lambda:geometry(fa)[:2]==(fx+50,fy+40))
    fx,fy,_,_=geometry(fa)
    # Original system-menu bitmap occupies the left portion of the caption.
    point(fx+ca[0]+6,fy+ca[0]+6)
    button(True);button(False);button(True);button(False)
    def close_message():
        while pending(display):
            raw=C.create_string_buffer(192);nextev(display,raw)
            if C.cast(raw,C.POINTER(I)).contents.value==33:
                m=C.cast(raw,C.POINTER(Message)).contents
                if m.window==a and m.data[0]==dele.value:return True
        return False
    wait(close_message)
    assert parent(a)==fa # cooperative close, no forced kill
    destroy(display,a);sync(display,0)
    destroy(display,b);sync(display,0)
    print("ORIGINAL_FRAMED_X11_PASS reparent, caption colors, resize, drag, cooperative WM_DELETE")
finally:
    proc.terminate();out,err=proc.communicate(timeout=10);close(display)
    if out: print(out)
    if err: print(err,file=sys.stderr)
