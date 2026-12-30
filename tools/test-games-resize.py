#!/usr/bin/env python3
"""Real X11 resize + pointer regression; run only inside a private Xvfb."""
import ctypes as C
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import time

if len(sys.argv) != 2 or not os.environ.get('DISPLAY','').startswith(':'):
    raise SystemExit('usage: xvfb-run -a -s "-screen 0 1600x1200x24 -nolisten tcp" python3 tools/test-games-resize.py BIN_DIR')
bin_dir=Path(sys.argv[1]).resolve()
repo=Path(__file__).resolve().parents[1]
x=C.CDLL('libX11.so.6'); t=C.CDLL('libXtst.so.6')
P,U,I,UI=C.c_void_p,C.c_ulong,C.c_int,C.c_uint

def bind(lib,name,args,result=I):
    f=getattr(lib,name);f.argtypes=args;f.restype=result;return f
op=bind(x,'XOpenDisplay',[C.c_char_p],P); rootfn=bind(x,'XDefaultRootWindow',[P],U)
query=bind(x,'XQueryTree',[P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
fetch=bind(x,'XFetchName',[P,U,C.POINTER(P)]); free=bind(x,'XFree',[P]); close=bind(x,'XCloseDisplay',[P]); sync=bind(x,'XSync',[P,I])
geom=bind(x,'XGetGeometry',[P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I)]+[C.POINTER(UI)]*4)
resize=bind(x,'XResizeWindow',[P,U,UI,UI]); img=bind(x,'XGetImage',[P,U,I,I,UI,UI,U,I],P)
pixel=bind(x,'XGetPixel',[P,I,I],U); release=bind(x,'XDestroyImage',[P]); move=bind(t,'XTestFakeMotionEvent',[P,I,I,I,U]); button=bind(t,'XTestFakeButtonEvent',[P,UI,I,U])
d=op(None);assert d;root=rootfn(d)

def find(title):
    r,p,data,n=U(),U(),P(),UI();assert query(d,root,C.byref(r),C.byref(p),C.byref(data),C.byref(n))
    try:
        for w in C.cast(data,C.POINTER(U))[:n.value] if data else []:
            name=P()
            if fetch(d,w,C.byref(name)) and name:
                try:
                    if title in C.string_at(name).decode('latin1'):return w
                finally: free(name)
    finally:
        if data:free(data)

def geometry(w):
    r,xx,yy=U(),I(),I();ww,hh,bd,dep=(UI() for _ in range(4))
    assert geom(d,w,C.byref(r),C.byref(xx),C.byref(yy),C.byref(ww),C.byref(hh),C.byref(bd),C.byref(dep))
    return xx.value,yy.value,ww.value,hh.value

def wait(test,label,proc=None,timeout=60):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        sync(d,0);v=test()
        if v:return v
        if proc and proc.poll() is not None:raise AssertionError(f'{label}: process exited {proc.returncode}')
        time.sleep(.05)
    raise AssertionError(f'timeout: {label}')

def viewport(logical,actual):
    lw,lh=logical;w,h=actual;cw,ch=min(w,lw*3),min(h,lh*3)
    if cw*lh<=ch*lw:dw,dh=cw,max(1,cw*lh//lw)
    else:dw,dh=max(1,ch*lw//lh),ch
    return (w-dw)//2,(h-dh)//2,dw,dh

def click(w,logical,actual,pos,b=1):
    ox,oy,_,_=geometry(w); x,y,dw,dh=viewport(logical,actual);lw,lh=logical
    px=x+(pos[0]*dw+lw//2)//lw;py=y+(pos[1]*dh+lh//2)//lh
    move(d,0,ox+px,oy+py,0);button(d,b,1,0);button(d,b,0,0);sync(d,0)

def screenshot(w,actual):
    image=img(d,w,0,0,*actual,U(-1).value,2)
    assert image
    return image

def resize_and_compare(w,logical,new,proc):
    # Compare a deterministic sample across the entire visible logical canvas.
    # All inputs here use the real X server: image equality detects stale or
    # incorrectly offset drawers, not only model geometry arithmetic.
    old=screenshot(w,logical);resize(d,w,*new);sync(d,0)
    wait(lambda:geometry(w)[2:]==new,'resize geometry',proc)
    x,y,dw,dh=viewport(logical,new);lw,lh=logical
    rng=random.Random(2026)
    points=[(rng.randrange(dw),rng.randrange(dh)) for _ in range(512)]
    def same():
        after=screenshot(w,new)
        try:return all(pixel(after,x+dx,y+dy)==pixel(old,dx*lw//dw,dy*lh//dh) for dx,dy in points)
        finally:release(after)
    try:wait(same,'nearest-neighbour visible canvas matches',proc)
    finally:release(old)

def check_geometry(w,size):
    time.sleep(.15);sync(d,0);assert geometry(w)[2:]==size,geometry(w)

def launch(args,title,body):
    with tempfile.TemporaryDirectory(prefix='winui-resize-') as tmp:
        log=Path(tmp)/'stdout'
        with log.open('w') as f:
            p=subprocess.Popen([str(bin_dir/args[0]),*map(str,args[1:])],stdout=f,stderr=subprocess.STDOUT)
            try:
                w=wait(lambda:find(title),title,p);time.sleep(.4);sync(d,0)
                # Original assets are uploaded synchronously on some slow X servers.
                # Wait for actual painting before trying to click.
                def painted():
                    actual=geometry(w)[2:]; image=screenshot(w,actual)
                    try:return len({pixel(image,xx,yy) for xx in range(3,actual[0],9) for yy in range(3,actual[1],9)})>2
                    finally:release(image)
                wait(painted,'painted original interface',p)
                body(p,w,lambda:log.read_text(errors='replace'))
            except Exception:
                print(log.read_text(errors='replace'),file=sys.stderr);raise
            finally:
                p.terminate();p.wait(timeout=5)

def mines(proc,w,log):
    size=geometry(w)[2:];assert size==(152,221),size
    click(w,size,size,(20,89),3)
    wait(lambda:'bombs_left=9' in log(),'first flag',proc)
    large=(350,500);resize_and_compare(w,size,large,proc)
    click(w,size,large,(36,89),3)
    wait(lambda:'bombs_left=8' in log(),'second flag after resize',proc);check_geometry(w,large)
    resize(d,w,*size);sync(d,0);wait(lambda:geometry(w)[2:]==size,'return native',proc);time.sleep(.3)
    small=(114,166);resize_and_compare(w,size,small,proc)
    click(w,size,small,(52,89),3)
    wait(lambda:'bombs_left=7' in log(),'third flag after shrinking',proc);check_geometry(w,small)
    assert log().count('visited=0')>=3
    print('WINMINE_RESIZE_POINTER_PASS native, expanded and smaller coordinates; flags 10→9→8→7; no reset')

def solitaire(proc,w,log):
    size=geometry(w)[2:];assert size==(580,520),size
    click(w,size,size,(45,78));wait(lambda:'stock=21 waste=3' in log(),'initial stock',proc)
    large=(1100,880);resize_and_compare(w,size,large,proc)
    click(w,size,large,(45,78));wait(lambda:'stock=18 waste=6' in log(),'stock after enlarge',proc);check_geometry(w,large)
    resize(d,w,*size);sync(d,0);wait(lambda:geometry(w)[2:]==size,'return native',proc);time.sleep(.3)
    small=(410,340);resize_and_compare(w,size,small,proc)
    click(w,size,small,(45,78));wait(lambda:'stock=15 waste=9' in log(),'stock after shrink',proc);check_geometry(w,small)
    print('SOLITAIRE_RESIZE_POINTER_PASS original card pixels, stock 24→21→18→15; no redeal')

def calc(proc,w,log):
    size=geometry(w)[2:];assert size==(260,250),size
    click(w,size,size,(67,176));wait(lambda:'CALC_RESULT 1\n' in log(),'digit one',proc)
    large=(550,520);resize_and_compare(w,size,large,proc)
    click(w,size,large,(109,176));wait(lambda:'CALC_RESULT 12\n' in log(),'digit two after enlarge',proc);check_geometry(w,large)
    click(w,size,large,(193,208));time.sleep(.2)
    resize(d,w,*size);sync(d,0);wait(lambda:geometry(w)[2:]==size,'return native',proc);time.sleep(.3)
    small=(210,200);resize_and_compare(w,size,small,proc)
    click(w,size,small,(151,176));wait(lambda:'CALC_RESULT 3\n' in log(),'digit three after shrinking',proc)
    click(w,size,small,(235,208));wait(lambda:'CALC_RESULT 15\n' in log(),'equals after shrinking',proc);check_geometry(w,small)
    print('CALCULATOR_RESIZE_POINTER_PASS 1→12 + 3 =15 across resize, no reset')

try:
    launch(['winmine-native',repo/'local-original/apps/games/winmine'],'Minesweeper',mines)
    launch(['solitaire-native',repo/'local-original/apps/games/sol','--seed','1234'],'Solitaire',solitaire)
    launch(['accessory-calc',repo/'local-original/apps/calc/messages/usa/CALC.RC',repo/'local-original/apps/calc/messages/usa/CALC.DLG'],'Calculator',calc)
finally:close(d)
