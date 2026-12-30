#!/usr/bin/env python3
"""Launch every generated desktop app, using only the resource-only checkout."""
import argparse
import ctypes as C
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import time

spec = importlib.util.spec_from_file_location('winui_test', Path(__file__).with_name('test-winui.py'))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)

def wait(test, description, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = test()
        if result:
            return result
        time.sleep(.1)
    raise AssertionError(description)

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('bin_dir', type=Path)
    ap.add_argument('--resize',action='store_true',help='exercise actual WM size negotiation for every app')
    a = ap.parse_args()
    b = a.bin_dir.resolve()
    repo = Path(__file__).resolve().parents[1]
    assert os.environ.get('DISPLAY','').startswith(':') and not probe.visible_groups(), 'use a fresh isolated Xvfb'
    x = C.CDLL('libX11.so.6'); xt = C.CDLL('libXtst.so.6')
    # The WM list and XFetchName are separate X11 requests; a client may
    # legitimately disappear between them. Ignore only that BadWindow race.
    class XError(C.Structure):
        _fields_=[('type',C.c_int),('display',C.c_void_p),('resourceid',C.c_ulong),('serial',C.c_ulong),('error_code',C.c_ubyte),('request_code',C.c_ubyte),('minor_code',C.c_ubyte)]
    errors=[]
    @C.CFUNCTYPE(C.c_int,C.c_void_p,C.POINTER(XError))
    def error_handler(_,event):
        e=event.contents
        if not (e.error_code==3 and e.request_code==20):errors.append((e.error_code,e.request_code,e.resourceid))
        return 0
    x.XSetErrorHandler.argtypes=[type(error_handler)]
    x.XSetErrorHandler(error_handler)
    x.XOpenDisplay.argtypes = [C.c_char_p]; x.XOpenDisplay.restype = C.c_void_p
    x.XCloseDisplay.argtypes = [C.c_void_p]
    x.XKeysymToKeycode.argtypes=[C.c_void_p,C.c_ulong]; x.XKeysymToKeycode.restype=C.c_ubyte
    x.XSync.argtypes=[C.c_void_p,C.c_int]
    xt.XTestFakeKeyEvent.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.c_ulong]
    d=x.XOpenDisplay(None); assert d
    U,P,I,UI=C.c_ulong,C.c_void_p,C.c_int,C.c_uint
    x.XDefaultRootWindow.argtypes=[P]; x.XDefaultRootWindow.restype=U
    x.XInternAtom.argtypes=[P,C.c_char_p,I]; x.XInternAtom.restype=U
    x.XFree.argtypes=[P]
    x.XGetWindowProperty.argtypes=[P,U,U,C.c_long,C.c_long,I,U,C.POINTER(U),C.POINTER(I),C.POINTER(U),C.POINTER(U),C.POINTER(P)]
    x.XGetGeometry.argtypes=[P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I)]+[C.POINTER(UI)]*4
    x.XResizeWindow.argtypes=[P,U,UI,UI]
    x.XTranslateCoordinates.argtypes=[P,U,U,I,I,C.POINTER(I),C.POINTER(I),C.POINTER(U)]
    x.XGetImage.argtypes=[P,U,I,I,UI,UI,U,I]; x.XGetImage.restype=P
    x.XGetPixel.argtypes=[P,I,I]; x.XGetPixel.restype=U
    x.XDestroyImage.argtypes=[P]
    root=x.XDefaultRootWindow(d)
    def property32(w,name):
        t,f,n,remaining,ptr=U(),I(),U(),U(),P()
        rc=x.XGetWindowProperty(d,w,x.XInternAtom(d,name,0),0,256,0,0,C.byref(t),C.byref(f),C.byref(n),C.byref(remaining),C.byref(ptr))
        try:return list(C.cast(ptr,C.POINTER(U))[:n.value]) if rc==0 and f.value==32 and ptr else []
        finally:
            if ptr:x.XFree(ptr)
    def clients():return set(property32(root,b'_NET_CLIENT_LIST'))
    def geometry(w):
        r=U(); xx=I(); yy=I(); width=UI(); height=UI(); border=UI(); depth=UI()
        assert x.XGetGeometry(d,w,C.byref(r),C.byref(xx),C.byref(yy),C.byref(width),C.byref(height),C.byref(border),C.byref(depth)),w
        return width.value,height.value
    def nonblank(w,size):
        # Sample only this mapped client's pixels, in a bounded test display.
        width,height=size
        rx,ry,child=I(),I(),U()
        assert x.XTranslateCoordinates(d,w,root,0,0,C.byref(rx),C.byref(ry),C.byref(child)),w
        rw,rh=geometry(root)
        ox=max(0,-rx.value);oy=max(0,-ry.value)
        width=min(width-ox,rw-rx.value-ox);height=min(height-oy,rh-ry.value-oy)
        assert width>0 and height>0,'client entirely off screen'
        img=x.XGetImage(d,w,ox,oy,width,height,U(-1).value,2)
        assert img,'client image unavailable after resize'
        try:
            colors={x.XGetPixel(img,px,py) for px in range(0,width,max(1,width//32)) for py in range(0,height,max(1,height//24))}
            return len(colors)>1
        finally:x.XDestroyImage(img)
    def resize_check(w, label, inspect_pixels=True):
        start=geometry(w)
        hints=property32(w,b'WM_NORMAL_HINTS')
        flags=hints[0] if hints else 0
        lo=tuple(hints[5:7]) if flags&16 and len(hints)>=7 else (80,32)
        hi=tuple(hints[7:9]) if flags&32 and len(hints)>=9 else (1400,900)
        fixed=lo==hi
        # Choose a visible growth within declared limits and a smaller size.
        larger=tuple(max(m,min(h,s+180)) for s,m,h in zip(start,lo,hi))
        smaller=tuple(max(m,min(h,s-100)) for s,m,h in zip(start,lo,hi))
        if larger==start and smaller==start and not fixed:
            # A large size increment may legitimately leave one axis unchanged;
            # the other requested operation must actually be possible.
            assert lo==hi, f'{label}: no resize range {start} hints={lo}/{hi}'
        measured=[]
        for requested in (larger,smaller,start):
            x.XResizeWindow(d,w,*requested);x.XSync(d,0);time.sleep(.23)
            actual=geometry(w)
            assert all(m<=v<=h for m,v,h in zip(lo,actual,hi)),(label,requested,actual,lo,hi)
            if inspect_pixels:
                # A slow client can clear the window before painting its new size.
                # Require real non-blank pixels, with a bounded repaint deadline.
                wait(lambda: nonblank(w,actual), (label,'blank client',actual), timeout=3)
            measured.append(actual)
        if fixed: assert all(v==lo for v in measured),(label,measured,lo)
        else: assert len(set(measured+[start]))>1,(label,'did not resize',start,measured)
        print('RUST_APP_RESIZE_PASS',label,'fixed' if fixed else 'adaptive',start,measured,flush=True)
    def close_active():
        alt=x.XKeysymToKeycode(d,0xffe9); f4=x.XKeysymToKeycode(d,0xffc1)
        for code,down in [(alt,1),(f4,1),(f4,0),(alt,0)]:xt.XTestFakeKeyEvent(d,code,down,0)
        x.XSync(d,0)
    try:
        with tempfile.TemporaryDirectory(prefix='winui-rust-only-') as td:
            t=Path(td);home=t/'home';home.mkdir();session=t/'session'
            env=dict(os.environ,HOME=str(home),XDG_CONFIG_HOME=str(t/'config'),WINUI_ROOT=str(repo),WINUI_BIN_DIR=str(b),WINUI_SESSION_DIR=str(session))
            p=subprocess.Popen([b/'winui','session'],cwd=t,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
            failures=[]; counts=0
            try:
                base=wait(lambda:probe.visible_groups() if len(probe.visible_groups())==4 else None,'four Program Manager windows did not appear')
                base_ids=clients()
                if a.resize:
                    for w in base_ids: resize_check(w,f'Program Manager {w}',inspect_pixels=False)
                for name in ('Main','Accessories','Games','Desktop'):
                    for row in (session/f'{name}.launch.tsv').read_text().splitlines():
                        _,exe,*args=row.split('\t')
                        logfile=t/f'{Path(exe).name}.log'
                        with logfile.open('w+') as log:
                            q=subprocess.Popen([exe,*args],cwd=t,env=env,stdout=log,stderr=log)
                            names=None
                            try:
                                names=wait(lambda:probe.visible_groups()-base,'new window not visible: '+Path(exe).name)
                                print('RUST_APP_LAUNCH_PASS',Path(exe).name,names,flush=True)
                                if a.resize:
                                    target=wait(lambda:clients()-base_ids,'app missing from managed list')
                                    assert len(target)==1,(Path(exe).name,target)
                                    resize_check(next(iter(target)),Path(exe).name)
                                counts+=1
                            except Exception as err:
                                log.seek(0);failures.append(f'{Path(exe).name}: {err}\n{log.read()}')
                            finally:
                                if q.poll() is None:
                                    if names: close_active()
                                    else: q.terminate()
                                    try:q.wait(timeout=3)
                                    except subprocess.TimeoutExpired:q.terminate();q.wait(timeout=5)
                                wait(lambda:probe.visible_groups()==base,'app window did not close')
                assert not failures,'\n'.join(failures)
                assert counts==22,counts
            finally:
                if p.poll() is None:p.terminate()
                out,_=p.communicate(timeout=10);print(out)
            assert p.returncode==0,p.returncode
            assert not errors,errors
            print(f'RUST_DESKTOP_ALL_APPS_PASS count={counts} resize={a.resize}')
    finally:x.XCloseDisplay(d)

if __name__=='__main__':main()
