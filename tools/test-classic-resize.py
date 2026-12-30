#!/usr/bin/env python3
"""Resize the five classic native apps with real X11 ConfigureNotify and mouse clicks.
Run in an isolated Xvfb: xvfb-run -a -s '-screen 0 1280x900x24 -nolisten tcp' python3 tools/test-classic-resize.py BIN_DIR RESOURCE_DIR
"""
import ctypes as C
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

assert len(sys.argv)==3 and os.environ.get('DISPLAY','').startswith(':')
bin_dir=Path(sys.argv[1]).resolve()
source=Path(sys.argv[2]).resolve()
x=C.CDLL('libX11.so.6');xt=C.CDLL('libXtst.so.6')
P,U,I,UI=C.c_void_p,C.c_ulong,C.c_int,C.c_uint

def bind(lib,name,args,result=I):
    fn=getattr(lib,name);fn.argtypes=args;fn.restype=result;return fn
open_display=bind(x,'XOpenDisplay',[C.c_char_p],P)
root_fn=bind(x,'XDefaultRootWindow',[P],U)
query=bind(x,'XQueryTree',[P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
fetch=bind(x,'XFetchName',[P,U,C.POINTER(P)])
free=bind(x,'XFree',[P])
sync=bind(x,'XSync',[P,I]);close=bind(x,'XCloseDisplay',[P])
resize=bind(x,'XResizeWindow',[P,U,UI,UI])
geom=bind(x,'XGetGeometry',[P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I)]+[C.POINTER(UI)]*4)
image=bind(x,'XGetImage',[P,U,I,I,UI,UI,U,I],P)
pixel=bind(x,'XGetPixel',[P,I,I],U)
destroy_image=bind(x,'XDestroyImage',[P])
atom=bind(x,'XInternAtom',[P,C.c_char_p,I],U)
getprop=bind(x,'XGetWindowProperty',[P,U,U,C.c_long,C.c_long,I,U,C.POINTER(U),C.POINTER(I),C.POINTER(U),C.POINTER(U),C.POINTER(P)])
move=bind(xt,'XTestFakeMotionEvent',[P,I,I,I,U]);button=bind(xt,'XTestFakeButtonEvent',[P,UI,I,U])
d=open_display(None);assert d;root=root_fn(d)

def locate(title):
    r,p,data,n=U(),U(),P(),UI()
    if not query(d,root,C.byref(r),C.byref(p),C.byref(data),C.byref(n)):return None
    try:
        for w in C.cast(data,C.POINTER(U))[:n.value] if data else []:
            name=P()
            if fetch(d,w,C.byref(name)) and name:
                try:
                    if title in C.string_at(name).decode('latin1'):return w
                finally:free(name)
    finally:
        if data:free(data)

def wait(fn,what,seconds=20):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        v=fn()
        if v:return v
        time.sleep(.08)
    raise AssertionError('timeout: '+what)

def size(w):
    r=U();xx,yy=I(),I();ww,hh,b,depth=(UI() for _ in range(4))
    assert geom(d,w,C.byref(r),C.byref(xx),C.byref(yy),C.byref(ww),C.byref(hh),C.byref(b),C.byref(depth))
    return ww.value,hh.value

def check_hints(w):
    kind=U();fmt=I();n=U();rest=U();data=P()
    assert getprop(d,w,atom(d,b'WM_NORMAL_HINTS',0),0,18,0,0,C.byref(kind),C.byref(fmt),C.byref(n),C.byref(rest),C.byref(data))==0
    try:
        if fmt.value!=32 or n.value!=18:return False
        a=list(C.cast(data,C.POINTER(U))[:n.value]);assert a[0]&48==48 and 0<a[5]<a[7] and 0<a[6]<a[8],a
        return True
    finally:
        if data:free(data)

def set_size(w,ww,hh):
    resize(d,w,ww,hh);sync(d,0)
    wait(lambda:size(w)==(ww,hh),'resize geometry')
    time.sleep(.35)

def sample(w,x0,y0,ww,hh,step=4):
    im=image(d,w,x0,y0,ww,hh,0xffffffff,2);assert im
    try:return tuple(pixel(im,a,b)&0xffffff for b in range(0,hh,step) for a in range(0,ww,step))
    finally:destroy_image(im)

def click(xx,yy):
    move(d,0,xx,yy,0);sync(d,0);button(d,1,1,0);button(d,1,0,0);sync(d,0);time.sleep(.20)

def log_has(f,s):
    return s in f.read_text(encoding='utf-8',errors='replace')

def run(td,name,title,args,test):
    log=td/(name+'.log')
    with log.open('w') as out:
        proc=subprocess.Popen([str(bin_dir/name),*map(str,args)],stdout=out,stderr=subprocess.STDOUT)
        try:
            w=wait(lambda:locate(title),title)
            wait(lambda:check_hints(w),title+" size hints")
            time.sleep(.25)
            test(w,log)
            assert proc.poll() is None,log.read_text()
            print(name+' RESIZE_X11_PASS',flush=True)
        finally:
            if proc.poll() is None:proc.terminate()
            proc.wait(timeout=5)
            print(log.read_text(encoding="utf-8",errors="replace"),end="")
    # The next app reuses the same private display after the previous closes.
    sync(d,0)

def clock_test(w,log):
    for ww,hh in [(540,260),(260,500)]:
        set_size(w,ww,hh);time.sleep(.45)
        s=sample(w,0,0,ww,hh,4);bg=s[0];cols=(ww+3)//4
        coords=[((i%cols)*4,(i//cols)*4) for i,v in enumerate(s) if v!=bg]
        assert len(coords)>40
        xs,ys=zip(*coords)
        assert abs((min(xs)+max(xs))/2-ww/2)<18,(ww,hh,min(xs),max(xs))
        assert abs((min(ys)+max(ys))/2-hh/2)<18
        assert max(xs)-min(xs)<=min(ww,hh) and max(ys)-min(ys)<=min(ww,hh)

def calendar_test(w,log):
    for ww,hh,day in [(820,620,29),(420,330,12)]:
        set_size(w,ww,hh)
        gw=ww-32;gh=hh-84-81;idx=4+day-1;col=idx%7;row=idx//7
        xx=16+(gw*col//7+gw*(col+1)//7)//2;yy=84+(gh*row//5+gh*(row+1)//5)//2
        click(xx,yy)
        wait(lambda:log_has(log,f'ORIGINAL_CALENDAR_SELECTED 2024-02-{day:02d}'),'resized calendar day click')
        # Pick a quiet corner inside the selected day cell, away from the digits.
        left=16+gw*col//7;top=84+gh*row//5
        assert sample(w,left+5,top+5,1,1)==(0x88,),sample(w,left+5,top+5,1,1)

def card_test(w,log):
    for ww,hh,direction in [(760,560,1),(340,260,-1)]:
        set_size(w,ww,hh)
        # The resized card body and newly anchored navigation must be painted.
        assert sample(w,80,hh-80,1,1)==(0xffffff,)
        before=sample(w,31,66,160,18,1)
        click(ww-18 if direction==1 else 15,hh-24)
        wait(lambda:sample(w,31,66,160,18,1)!=before,'resized card navigation')
    set_size(w,760,560)
    click(130,12);click(130,62) # View > List
    # Card31 starts at row 27 (28 visible cards). Choose the twentieth row,
    # beyond the old hard-coded 14 rows; it becomes Card24 after reflow.
    click(100,42+20*17+8)
    wait(lambda:sample(w,300,42+24*17+5,1,1)==(0x88,),'resized list selection past original viewport')
    set_size(w,340,260)
    wait(lambda:sample(w,200,42+9*17+5,1,1)==(0x88,),'resized list selected row reflow')

def charmap_test(w,log):
    for ww,hh,ch in [(900,400,65),(640,230,66)]:
        set_size(w,ww,hh)
        left=614*ww//696;right=690*ww//696;cw=(left-7)//32;chh=(hh-22-41)//7
        idx=ch-32
        cx=4+(idx%32)*cw;cy=41+(idx//32)*chh
        click(cx+cw//2,cy+chh//2)
        wait(lambda:sample(w,cx+2,cy+2,1,1)==(0x80,),'resized grid selection redraw')
        click((left+right)//2,56);click((left+right)//2,90)
        wanted='[65]' if ch==65 else '[65, 66]'
        wait(lambda:log_has(log,'scratch_bytes='+wanted),'resized character map selection/copy')

def tutor_test(w,log):
    for count,(ww,hh) in enumerate([(900,680),(620,500)],1):
        set_size(w,ww,hh)
        click(272*ww//574,179*(hh-20)//446)
        wait(lambda:log.read_text().count('TUTOR_ORIGINAL_LESSON_TOPIC')>=count,'resized lesson button')
        assert sample(w,ww-25,hh-80,1,1)==(0xffffff,)
        click(55,hh-23)
        time.sleep(.25)

def fixture(path):
    cards=[(f'Card{i:02d}',f'Card body number {i}') for i in range(32)]
    data=bytearray(5+52*len(cards));data[:3]=b'MGC';struct.pack_into('<H',data,3,len(cards))
    for i,(title,body) in enumerate(cards):
        h=5+52*i;struct.pack_into('<I',data,h+6,len(data));data[h+11:h+11+len(title)]=title.encode();data.extend(struct.pack('<HH',0,len(body)));data.extend(body.encode())
    path.write_bytes(data)

try:
    with tempfile.TemporaryDirectory(prefix='winui-classic-resize-') as tmp:
        td=Path(tmp);crd=td/'fixture.crd';fixture(crd)
        c=source/'apps/clock';run(td,'accessory-clock','Clock',[c/'CLOCKDAT.ASM',c/'messages/usa/CLOCK.RC'],clock_test)
        c=source/'apps/calendar';run(td,'accessory-calendar','Calendar',[c/'messages/usa/CALENDAR.RC',c/'CAL.H','--date','2024-02-01'],calendar_test)
        c=source/'apps/cardfile';run(td,'accessory-cardfile','Cardfile',[c/'messages/usa/CARDFILE.RC',c/'CARDFILE.H','--open',crd],card_test)
        run(td,'charmap-native','Character Map',[source/'apps/charmap','--x11'],charmap_test)
        run(td,'tutor-native','Windows Tutorial',[source/'apps/tutor','--x11'],tutor_test)
finally:close(d)
