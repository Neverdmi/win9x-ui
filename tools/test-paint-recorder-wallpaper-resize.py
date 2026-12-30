#!/usr/bin/env python3
"""Real X11 resize/input tests on Paintbrush, Recorder and Wallpaper Preview."""
import ctypes as C
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time

if len(sys.argv) != 5 or not os.environ.get('DISPLAY', '').startswith(':'):
    raise SystemExit('usage: xvfb-run -a python3 tools/test-paint-recorder-wallpaper-resize.py RESOURCE_ROOT PBRUSH_BINARY RECORDER_BINARY WALLPAPER_BINARY')
resources, paint, recorder, wallpaper = (Path(v).resolve() for v in sys.argv[1:])
xl, xt = C.CDLL('libX11.so.6'), C.CDLL('libXtst.so.6')
P, U, I, UI = C.c_void_p, C.c_ulong, C.c_int, C.c_uint

def bind(lib, name, args, ret=I):
    f = getattr(lib, name)
    f.argtypes, f.restype = args, ret
    return f

op = bind(xl, 'XOpenDisplay', [C.c_char_p], P)
root_fn = bind(xl, 'XDefaultRootWindow', [P], U)
query = bind(xl, 'XQueryTree', [P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
name = bind(xl, 'XFetchName', [P,U,C.POINTER(P)])
free = bind(xl, 'XFree',[P])
focus = bind(xl, 'XSetInputFocus',[P,U,I,U])
sync = bind(xl, 'XSync', [P,I])
close = bind(xl, 'XCloseDisplay',[P])
keysym = bind(xl, 'XKeysymToKeycode',[P,U],UI)
key = bind(xt, 'XTestFakeKeyEvent',[P,UI,I,U])
move = bind(xt, 'XTestFakeMotionEvent',[P,I,I,I,U])
button = bind(xt, 'XTestFakeButtonEvent',[P,UI,I,U])
get_img = bind(xl, 'XGetImage', [P,U,I,I,UI,UI,U,I],P)
get_pix = bind(xl, 'XGetPixel', [P,I,I],U)
destroy_img = bind(xl, 'XDestroyImage', [P])
d = op(None)
assert d
root = root_fn(d)

def locate(target):
    r,p,children,n = U(),U(),P(),UI()
    assert query(d,root,C.byref(r),C.byref(p),C.byref(children),C.byref(n))
    try:
        for w in C.cast(children,C.POINTER(U))[:n.value] if children else []:
            label=P()
            if name(d,w,C.byref(label)) and label:
                try:
                    if target in C.string_at(label): return w
                finally:
                    free(label)
    finally:
        if children: free(children)

def wait(pred, label):
    for _ in range(240):
        value = pred()
        if value: return value
        time.sleep(.05)
    raise AssertionError('timeout: '+label)

def pt(x,y):
    move(d,0,x,y,0);sync(d,0);time.sleep(.10)
def btn(pressed):
    button(d,1,int(pressed),0);sync(d,0);time.sleep(.12)
def click(x,y):
    pt(x,y);btn(True);btn(False)
def press(sym):
    k = keysym(d,sym); assert k
    key(d,k,1,0);key(d,k,0,0);sync(d,0);time.sleep(.10)

def pixel(w,x,y):
    img = get_img(d,w,x,y,1,1,0xffffffff,2)
    assert img
    try: return get_pix(img,0,0)&0xffffff
    finally: destroy_img(img)

def bmp_pixel(path,x,y):
    data = path.read_bytes()
    offset, = struct.unpack_from('<I', data,10)
    width,height = struct.unpack_from('<ii',data,18)
    stride = ((width*3+3)//4)*4
    p = offset + (height-1-y)*stride + x*3
    b,g,r = data[p:p+3]
    return (r<<16)|(g<<8)|b


class Attr(C.Structure):
    _fields_=[('x',I),('y',I),('width',I),('height',I),('border_width',I),('depth',I),('visual',P),('root',U),('class',I),('bit_gravity',I),('win_gravity',I),('backing_store',I),('backing_planes',U),('backing_pixel',U),('save_under',I),('colormap',U),('map_installed',I),('map_state',I),('all_event_masks',C.c_long),('your_event_mask',C.c_long),('do_not_propagate_mask',C.c_long),('override_redirect',I),('screen',P)]
get_attr=bind(xl,'XGetWindowAttributes',[P,U,C.POINTER(Attr)])
def mapped(w):
    a=Attr()
    return get_attr(d,w,C.byref(a)) and a.map_state==2

class Hints(C.Structure):
    _fields_ = [('flags',C.c_long)] + [(v,I) for v in ('x','y','width','height','min_width','min_height','max_width','max_height','width_inc','height_inc','min_aspect_x','min_aspect_y','max_aspect_x','max_aspect_y','base_width','base_height','win_gravity')]
get_hints=bind(xl,'XGetWMNormalHints',[P,U,C.POINTER(Hints),C.POINTER(C.c_long)])
resize_win=bind(xl,'XResizeWindow',[P,U,UI,UI])
geo=bind(xl,'XGetGeometry',[P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I),C.POINTER(UI),C.POINTER(UI),C.POINTER(UI),C.POINTER(UI)])

def geometry(w):
    r,x,y,a,b,border,depth=U(),I(),I(),UI(),UI(),UI(),UI()
    assert geo(d,w,C.byref(r),C.byref(x),C.byref(y),C.byref(a),C.byref(b),C.byref(border),C.byref(depth))
    return a.value,b.value

def resize(w,width,height):
    resize_win(d,w,width,height);sync(d,0)
    wait(lambda:geometry(w)==(width,height),'new window geometry')
    time.sleep(.3)

def hints(w,minimum,maximum):
    wait(lambda:mapped(w), "window mapped")
    h,flags=Hints(),C.c_long()
    assert get_hints(d,w,C.byref(h),C.byref(flags))
    assert h.flags&48==48
    assert (h.min_width,h.min_height)==minimum
    assert (h.max_width,h.max_height)==maximum

def wheel(x,y,direction):
    pt(x,y);detail=5 if direction>0 else 4
    button(d,detail,1,0);button(d,detail,0,0);sync(d,0);time.sleep(.2)

def bmp_fixture(path,color):
    # 2x2 indexed bitmap; both palette entries are valid and all pixels
    # use entry 1. Uniquely colored items make row selection testable.
    header=b'BM'+struct.pack('<IHHI',70,0,0,62)
    info=struct.pack('<IiiHHIIiiII',40,2,2,1,8,0,8,0,0,2,2)
    bgra=bytes((color&255,(color>>8)&255,(color>>16)&255,0))
    path.write_bytes(header+info+bytes(4)+bgra+bytes((1,1,0,0))*2)

try:
    with tempfile.TemporaryDirectory(prefix='winui-resize-') as tmp:
        tmp=Path(tmp)
        out=tmp/'resized.bmp'
        p=subprocess.Popen([paint,resources/'apps/pbrush','--scratch-out',out])
        try:
            w=wait(lambda:locate(b'Paintbrush'),'Paintbrush')
            hints(w,(350,380),(2128,2163));focus(d,w,2,0);sync(d,0)
            wait(lambda:pixel(w,138,404)==0xff0000,'initial palette ready')
            time.sleep(.3)
            click(138,404)
            pt(78,40);btn(True);pt(168,40);btn(False)
            wait(lambda:pixel(w,118,40)==0xff0000,'initial red stroke')
            resize(w,450,400)
            wait(lambda:pixel(w,98,36)==0xff0000,'red stroke visible after shrink')
            # Palette follows the bottom and its swatches get narrower. Click
            # blue index 12 (column 6, row 0) then draw in the scaled viewport.
            click(217,336)
            pt(160,130);btn(True);pt(200,130);btn(False)
            wait(lambda:pixel(w,180,130)==0x0000ff,'post-shrink blue stroke')
            resize(w,950,665)
            wait(lambda:pixel(w,139,45)==0xff0000,'red stroke visible after expansion')
            # width=870, height=491; y=168 maps to visible y=266.
            wait(lambda:pixel(w,332,266)==0x0000ff,'blue stroke visible after expansion')
            press(0xff1b);assert p.wait(timeout=10)==0
            assert struct.unpack_from('<ii',out.read_bytes(),18)==(620,350)
            assert bmp_pixel(out,50,10)==0xff0000
            assert bmp_pixel(out,187,168)==0x0000ff
            assert bmp_pixel(out,50,25)==0xffffff
            print('PBRUSH_RESIZE_PASS fixed logical bitmap, scaled real mouse hit-testing, reflowed palette, intact BMP export')
        finally:
            if p.poll() is None:p.terminate();p.wait(timeout=5)
        rec_rc=resources/'apps/recorder/messages/usa/RECORDER.RC'
        p=subprocess.Popen([recorder,rec_rc])
        try:
            w=wait(lambda:locate(b'Recorder'),'Recorder')
            hints(w,(440,240),(1600,1200));focus(d,w,2,0);sync(d,0)
            resize(w,650,550)
            for _ in range(10):
                click(79,12);click(81,62);click(65,53)
            click(500,281)
            wait(lambda:pixel(w,600,281)==0x000000,'10th entry selected in expanded list')
            resize(w,460,270)
            wait(lambda:pixel(w,440,155)==0x000000,'selection kept visible in smaller list')
            wheel(430,110,-1)
            wait(lambda:pixel(w,440,155)==0xffffff,'scroll to earlier rows')
            click(430,91)
            wait(lambda:pixel(w,440,91)==0x000000,'select visible scrolled row')
            click(79,12);click(81,38)
            wait(lambda:[pixel(w,x,187) for x in (150,205,260)]==[0xa00000,0x00a000,0x0000a0],'replay follows bottom after resize')
            print('RECORDER_RESIZE_PASS expanded rows beyond 8, selected row retained on shrink, wheel and replay reflow')
        finally:
            if p.poll() is None:p.terminate();p.wait(timeout=5)
        fixture=tmp/'wallpapers';fixture.mkdir()
        for i in range(35):bmp_fixture(fixture/f'{i:02d}.BMP',0x100000+i*0x000500)
        p=subprocess.Popen([wallpaper,fixture])
        try:
            w=wait(lambda:locate(b'Wallpaper Preview'),'Wallpaper')
            hints(w,(400,260),(2248,2138));focus(d,w,2,0);sync(d,0)
            resize(w,880,650)
            click(330,586)
            wait(lambda:pixel(w,840,504)==0x100000,'tile fills expanded preview')
            click(80,4+32*15+7)
            wait(lambda:pixel(w,840,504)==0x10a000,'select row beyond old 30-row limit')
            resize(w,430,300)
            wait(lambda:pixel(w,415,208)==0x10a000,'selected tile survives shrink')
            click(225,236)
            wait(lambda:pixel(w,190,4)==0x008080,'center mode at resized bottom button')
            # Center 2x2 image at x=190+114 y=4+104.
            assert pixel(w,304,108)==0x10a000
            # Scroll back to preceding items and select visible row.
            wheel(40,100,-1)
            click(40,4+7)
            click(330,236)
            # Selected item was 32; visible offset was 17, scroll up to 14.
            wait(lambda:pixel(w,415,208)==0x104600,'scrolled list click after shrink')
            press(0xff1b);assert p.wait(timeout=10)==0
            print('WALLPAPER_RESIZE_PASS extended list, center/tile resized preview, scroll and moved button hit-testing')
        finally:
            if p.poll() is None:p.terminate();p.wait(timeout=5)
finally:
    close(d)
