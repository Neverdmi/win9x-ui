"""Real Xvfb events for native window controls, resize, configurable shortcuts."""
import ctypes as C
import os
import pathlib
import subprocess
import sys
import tempfile
import time
if len(sys.argv) not in (4,7) or not os.environ.get("DISPLAY","").startswith(":"):
    raise SystemExit("usage: xvfb-run -a python3 tools/test-wm-modern.py WM CONFIG.ASM RC_MED.RC [TASKMAN TASKMAN.H TASKMAN.RC]")
x=C.CDLL("libX11.so.6"); t=C.CDLL("libXtst.so.6")
P=C.c_void_p;U=C.c_ulong;I=C.c_int;UI=C.c_uint
def bind(name,args,ret=I):
    f=getattr(x,name);f.argtypes=args;f.restype=ret;return f
op=bind("XOpenDisplay",[C.c_char_p],P);rootfn=bind("XDefaultRootWindow",[P],U)
create=bind("XCreateSimpleWindow",[P,U,I,I,UI,UI,UI,U,U],U)
store=bind("XStoreName",[P,U,C.c_char_p]);mapw=bind("XMapWindow",[P,U]);destroy=bind("XDestroyWindow",[P,U]);resize=bind("XResizeWindow",[P,U,UI,UI])
query=bind("XQueryTree",[P,U,C.POINTER(U),C.POINTER(U),C.POINTER(P),C.POINTER(UI)])
geom=bind("XGetGeometry",[P,U,C.POINTER(U),C.POINTER(I),C.POINTER(I)]+[C.POINTER(UI)]*4)
focus=bind("XGetInputFocus",[P,C.POINTER(U),C.POINTER(I)])
atom=bind("XInternAtom",[P,C.c_char_p,I],U);protocol=bind("XSetWMProtocols",[P,U,C.POINTER(U),I])
select_input=bind("XSelectInput",[P,U,C.c_long]);pending=bind("XPending",[P]);nextev=bind("XNextEvent",[P,P]);free=bind("XFree",[P])
sync=bind("XSync",[P,I]);close=bind("XCloseDisplay",[P])
keycode=bind("XKeysymToKeycode",[P,U],UI)
prop=bind("XChangeProperty",[P,U,U,U,I,I,P,I])
getprop=bind("XGetWindowProperty",[P,U,U,C.c_long,C.c_long,I,U,C.POINTER(U),C.POINTER(I),C.POINTER(U),C.POINTER(U),C.POINTER(P)])
class Attr(C.Structure):
    _fields_=[("x",I),("y",I),("width",I),("height",I),("border_width",I),("depth",I),("visual",P),("root",U),("kind",I),("bit_gravity",I),("win_gravity",I),("backing_store",I),("backing_planes",U),("backing_pixel",U),("save_under",I),("colormap",U),("map_installed",I),("map_state",I),("all_event_masks",C.c_long),("your_event_mask",C.c_long),("do_not_propagate_mask",C.c_long),("override_redirect",I),("screen",P)]
attrs=bind("XGetWindowAttributes",[P,U,C.POINTER(Attr)])
t.XTestFakeMotionEvent.argtypes=[P,I,I,I,U]
t.XTestFakeButtonEvent.argtypes=[P,UI,I,U]
t.XTestFakeKeyEvent.argtypes=[P,UI,I,U]
display=op(None);assert display
root=rootfn(display)
def wait(pred,label):
    for _ in range(180):
        sync(display,0)
        v=pred()
        if v:return v
        if proc.poll() is not None:raise RuntimeError("WM exited: "+label)
        time.sleep(.04)
    raise AssertionError("timed out: "+label)
def parent(w):
    r,p,ptr,n=U(),U(),P(),UI()
    if not query(display,w,C.byref(r),C.byref(p),C.byref(ptr),C.byref(n)):return None
    if ptr:free(ptr)
    return p.value if p.value!=root else None
def geometry(w):
    r,xx,yy=U(),I(),I();a,b,bd,dep=(UI() for _ in range(4))
    assert geom(display,w,C.byref(r),C.byref(xx),C.byref(yy),C.byref(a),C.byref(b),C.byref(bd),C.byref(dep))
    return xx.value,yy.value,a.value,b.value
def is_mapped(w):
    a=Attr();assert attrs(display,w,C.byref(a))
    return a.map_state
def selected():
    f,r=U(),I();focus(display,C.byref(f),C.byref(r));return f.value
def property32(w,name):
    ty,fmt,n,more,data=U(),I(),U(),U(),P()
    assert getprop(display,w,atom(display,name,0),0,32,0,0,C.byref(ty),C.byref(fmt),C.byref(n),C.byref(more),C.byref(data))==0
    out=[]
    if data:
        if fmt.value==32:out=list(C.cast(data,C.POINTER(U))[:n.value])
        free(data)
    return out
def point(xx,yy):
    t.XTestFakeMotionEvent(display,0,xx,yy,0);sync(display,0);time.sleep(.10)
def button(down):
    t.XTestFakeButtonEvent(display,1,int(down),0);sync(display,0);time.sleep(.08)
def click(xx,yy):
    point(xx,yy);button(True);button(False)
def double(xx,yy):
    point(xx,yy);button(True);button(False);button(True);button(False)
def chord(mod,key):
    for sym in [mod,key]:
        k=keycode(display,sym);assert k
        t.XTestFakeKeyEvent(display,k,1,0)
    for sym in [key,mod]:t.XTestFakeKeyEvent(display,keycode(display,sym),0,0)
    sync(display,0);time.sleep(.10)
ALT=0xffe9;SUPER=0xffeb;CTRL=0xffe3
UP=0xff52;DOWN=0xff54;TAB=0xff09;F4=0xffc1;F3=0xffc0
class Message(C.Structure):
    _fields_=[("type",I),("serial",U),("send_event",I),("display",P),("window",U),("message_type",U),("format",I),("data",C.c_long*5)]
class ButtonEvent(C.Structure):
    _fields_=[("type",I),("serial",U),("send_event",I),("display",P),("window",U),("root",U),("subwindow",U),("time",U),("x",I),("y",I),("x_root",I),("y_root",I),("state",UI),("button",UI),("same_screen",I)]
def button_events(w):
    out=[]
    while pending(display):
        raw=C.create_string_buffer(192);nextev(display,raw)
        if C.cast(raw,C.POINTER(I)).contents.value in (4,5):
            ev=C.cast(raw,C.POINTER(ButtonEvent)).contents
            if ev.window==w:out.append((ev.type,ev.button,ev.send_event))
    return out
def stack():
    r,p,ptr,n=U(),U(),P(),UI()
    assert query(display,root,C.byref(r),C.byref(p),C.byref(ptr),C.byref(n))
    out=list(C.cast(ptr,C.POINTER(U))[:n.value]) if ptr else []
    if ptr:free(ptr)
    return out
def close_message(w,delete):
    while pending(display):
        raw=C.create_string_buffer(192);nextev(display,raw)
        if C.cast(raw,C.POINTER(I)).contents.value==33:
            m=C.cast(raw,C.POINTER(Message)).contents
            if m.window==w and m.data[0]==delete:return True
    return False
def reload(config,text):
    config.write_text(text,encoding="utf8")
    type_=atom(display,b"CARDINAL",0);name=atom(display,b"_WINUI_RELOAD_BINDINGS",0)
    value=U(time.time_ns()&0xffffffff)
    prop(display,root,name,type_,32,0,C.cast(C.byref(value),P),1);sync(display,0);time.sleep(.4)
with tempfile.TemporaryDirectory(prefix="winui-wm-qa-") as td:
    directory=pathlib.Path(td);cfg=directory/"xdg/winui/keybindings.conf";cfg.parent.mkdir(parents=True)
    marker=directory/"marker.py";marker.write_text("import pathlib,sys\npathlib.Path(sys.argv[1]).write_text(sys.argv[2])\n")
    launcher=directory/"launch.tsv"
    launcher.write_text(f"terminal\t{sys.executable}\t{marker}\t{directory/'terminal.hit'}\tnative-terminal\nsettings\t{sys.executable}\t{marker}\t{directory/'settings.hit'}\tnative-settings\n")
    env=dict(os.environ,XDG_CONFIG_HOME=str(directory/"xdg"),WINUI_LAUNCH_MAP=str(launcher))
    proc=subprocess.Popen([sys.argv[1],sys.argv[2],sys.argv[3],"--display",os.environ["DISPLAY"]],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
    try:
        assert proc.stdout.readline().startswith("NATIVE_X11_HOST_WM_READY original_frame=true")
        a=create(display,root,30,40,240,120,0,0,0xc0c0c0);store(display,a,b"First native client")
        b=create(display,root,410,100,180,90,0,0,0xc0c0c0);store(display,b,b"Second native client")
        delete=U(atom(display,b"WM_DELETE_WINDOW",0))
        assert protocol(display,a,C.byref(delete),1) and protocol(display,b,C.byref(delete),1)
        mapw(display,a);sync(display,0);fa=wait(lambda:parent(a),"adopt a")
        mapw(display,b);sync(display,0);fb=wait(lambda:parent(b),"adopt b")
        wait(lambda:selected()==b,"focus b")
        ca=geometry(a);normal=geometry(fa);rw,rh=geometry(root)[2:]
        # Real mouse transit over another title or client must not steal focus.
        # The first click must focus AND arrive once at the application's child.
        child=create(display,a,12,12,60,32,0,0,0xaaaaaa)
        select_input(display,child,(1<<2)|(1<<3));mapw(display,child);sync(display,0)
        fx,fy,_,_=normal
        point(fx+80,fy+12);time.sleep(.2);assert selected()==b
        point(fx+ca[0]+20,fy+ca[1]+20);time.sleep(.2)
        assert selected()==b and stack().index(fa)<stack().index(fb)
        button(True);button(False)
        wait(lambda:selected()==a,"client click focus")
        assert stack().index(fa)>stack().index(fb)
        events=button_events(child);assert events==[(4,1,0),(5,1,0)],events
        point(430,140);time.sleep(.2);assert selected()==a
        click(430,140);wait(lambda:selected()==b,"click selects second client")
        destroy(display,child);sync(display,0)

        # Original maximize bitmap and original restore bitmap.
        fx,fy,fw,fh=normal
        click(fx+fw-ca[0]-10,fy+ca[0]+6)
        wait(lambda:geometry(fa)==(0,0,rw,rh),"maximize glyph")
        click(rw-ca[0]-10,ca[0]+6)
        wait(lambda:geometry(fa)==normal,"restore glyph")
        # Edge/corner motion, retaining original client inset.
        fx,fy,fw,fh=normal;point(fx+fw-2,fy+fh-2);button(True);point(fx+fw+43,fy+fh+33);button(False)
        wait(lambda:geometry(a)[2:]==(285,155),"corner resize")
        resized=geometry(fa)
        # Another corner preserves far right/bottom.
        fx,fy,fw,fh=resized
        point(fx+1,fy+1);button(True);point(fx-9,fy-7);button(False)
        wait(lambda:geometry(fa)==(fx-10,fy-8,fw+10,fh+8),"top-left resize")
        resized=geometry(fa);fx,fy,fw,fh=resized
        # Original minimize glyph. Child remains managed and Alt+Tab restores.
        click(fx+fw-ca[0]-29,fy+ca[0]+6)
        wait(lambda:is_mapped(fa)==0 and is_mapped(a)==1 and property32(a,b"WM_STATE")[:1]==[3],"minimize glyph")
        assert parent(a)==fa
        wait(lambda:selected()==b,"focus visible fallback")
        chord(ALT,TAB)
        wait(lambda:is_mapped(fa)==2 and is_mapped(a)==2 and selected()==a and property32(a,b"WM_STATE")[:1]==[1],"Alt+Tab restores")
        assert geometry(fa)==resized
        # Double-click the original caption bar, then restore with a hotkey.
        fx,fy,fw,fh=resized;double(fx+80,fy+ca[0]+6)
        wait(lambda:geometry(fa)==(0,0,rw,rh),"caption double-click")
        chord(SUPER,UP);wait(lambda:geometry(fa)==resized,"Super Up restore")
        chord(SUPER,UP);wait(lambda:geometry(fa)==(0,0,rw,rh),"Super Up maximize")
        chord(SUPER,DOWN);wait(lambda:is_mapped(fa)==0,"Super Down minimize")
        chord(ALT,TAB);wait(lambda:is_mapped(fa)==2 and selected()==a,"restore maximized hidden window")
        assert geometry(fa)==(0,0,rw,rh)
        chord(SUPER,UP);wait(lambda:geometry(fa)==resized,"restore saved normal geometry")
        chord(ALT,F4);wait(lambda:close_message(a,delete.value),"default Alt+F4 cooperative close")
        assert parent(a)==fa and is_mapped(a)==2
        # Only explicitly supplied local executable + argv launch.
        chord(SUPER,0xff0d);wait(lambda:(directory/"terminal.hit").is_file(),"terminal launcher")
        chord(SUPER,ord("s"));wait(lambda:(directory/"settings.hit").is_file(),"settings launcher")
        assert (directory/"terminal.hit").read_text()=="native-terminal"
        assert (directory/"settings.hit").read_text()=="native-settings"
        # Live reload from per-user config, using changed CARDINAL root property.
        reload(cfg,"close=Alt+F3\nmaximize=Ctrl+Up\nminimize=Ctrl+Down\n")
        chord(ALT,F4);time.sleep(.2);assert not close_message(a,delete.value),"old grabbed key still active"
        chord(ALT,F3);wait(lambda:close_message(a,delete.value),"reloaded close key")
        chord(CTRL,UP);wait(lambda:geometry(fa)==(0,0,rw,rh),"reloaded maximize")
        chord(CTRL,UP);wait(lambda:geometry(fa)==resized,"reloaded restore")
        chord(CTRL,DOWN);wait(lambda:is_mapped(fa)==0,"reloaded minimize")
        chord(ALT,TAB);wait(lambda:is_mapped(fa)==2 and selected()==a,"unchanged cycle restores")
        # Invalid duplicate config atomically falls back to defaults.
        reload(cfg,"close=Alt+Tab\n")
        chord(SUPER,UP);wait(lambda:geometry(fa)==(0,0,rw,rh),"invalid config fallback")
        chord(SUPER,UP);wait(lambda:geometry(fa)==resized,"fallback restore")
        chord(ALT,F4);wait(lambda:close_message(a,delete.value),"fallback cooperative close")
        # Fixed-coordinate program groups must not open beyond a smaller root.
        off=create(display,root,rw-40,rh-10,140,90,0,0,0xc0c0c0)
        store(display,off,b"Offscreen group fixture");mapw(display,off);sync(display,0)
        of=wait(lambda:parent(off),"adopt offscreen group")
        ox,oy,ow,oh=geometry(of)
        assert ox>=0 and oy>=0 and ox+ow<=rw and oy+oh<=rh,(ox,oy,ow,oh)
        destroy(display,off);sync(display,0)
        wait(lambda:off not in property32(root,b"_NET_CLIENT_LIST"),"remove offscreen fixture")
        if len(sys.argv)==7:
            task=subprocess.Popen(sys.argv[4:7],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
            try:
                task_id=wait(lambda:next((w for w in property32(root,b"_NET_CLIENT_LIST") if w not in (a,b)),None),"Task Manager opens")
                tf=wait(lambda:parent(task_id),"Task Manager framed")
                wait(lambda:selected()==task_id,"Task Manager focused")
                point(430,140);time.sleep(.3)
                assert selected()==task_id and task.poll() is None and is_mapped(tf)==2
                # Clicking normal application changes focus, but not Task Manager
                # lifetime or its original topmost stacking state.
                click(430,140);wait(lambda:selected()==b,"click second with Task Manager open")
                time.sleep(.3)
                assert task.poll() is None and is_mapped(tf)==2 and is_mapped(task_id)==2
                above=atom(display,b"_NET_WM_STATE_ABOVE",0)
                assert above in property32(task_id,b"_NET_WM_STATE")
                assert stack().index(tf)>stack().index(fb)
                # Task List now expands its list area and anchors both rows
                # of original command buttons to the bottom after resizing.
                resize(display,task_id,500,350);sync(display,0)
                wait(lambda:geometry(task_id)[2:]==(500,350),"Task List resized")
                tx,ty,_,_=geometry(tf);cx,cy,_,_=geometry(task_id)
                click(tx+cx+370,ty+cy+286) # reflowed Cancel button
                wait(lambda:task.poll() is not None,"Task Manager mouse Cancel")
                assert task.returncode==0
                print("TASKMAN_MOUSE_PASS hover retains focus, click changes focus, original topmost preserved, actual resized Cancel")
            finally:
                if task.poll() is None:task.terminate()
                out,err=task.communicate(timeout=5)
                if out:print(out)
                if err:print(err,file=sys.stderr)
        if len(sys.argv)==7:
            # A minimized client remains a task; selecting it restores its frame.
            click(430,140);wait(lambda:selected()==b,"focus second before minimizing")
            chord(SUPER,DOWN);wait(lambda:is_mapped(fb)==0,"minimize second for Task List")
            task=subprocess.Popen(sys.argv[4:7],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
            try:
                task_id=wait(lambda:next((w for w in property32(root,b"_NET_CLIENT_LIST") if w not in (a,b)),None),"Task Manager minimized client")
                tf=wait(lambda:parent(task_id),"Task Manager framed again")
                tx,ty,_,_=geometry(tf);cx,cy,_,_=geometry(task_id)
                # The original list box enumerates First native client, Second native client.
                click(tx+cx+50,ty+cy+29)
                click(tx+cx+30,ty+cy+150)
                wait(lambda:is_mapped(fb)==2 and selected()==b,"Task List restores minimized client")
                wait(lambda:task.poll() is not None,"Task List switch completes")
                print("TASKMAN_MINIMIZED_RESTORE_PASS")
            finally:
                if task.poll() is None:task.terminate()
                out,err=task.communicate(timeout=5)
                if out:print(out)
                if err:print(err,file=sys.stderr)
        # The shelf is private WM UI, never a managed application itself.
        shelf=property32(root,b"_WINUI_MINIMIZED_SHELF")[0]
        assert shelf not in property32(root,b"_NET_CLIENT_LIST") and is_mapped(shelf)==0
        click(430,140);wait(lambda:selected()==b,"focus b before shelf test")
        chord(SUPER,DOWN);wait(lambda:property32(shelf,b"_WINUI_MINIMIZED_WINDOWS")==[b],"shelf first tile")
        click(50,65);wait(lambda:selected()==a,"focus a before second tile")
        chord(SUPER,DOWN);wait(lambda:property32(shelf,b"_WINUI_MINIMIZED_WINDOWS")==[a,b],"shelf two ordered tiles")
        sx,sy,sw,sh=geometry(shelf)
        assert (sx,sw)==(0,rw) and sy+sh==rh and sh>20 and is_mapped(shelf)==2
        assert stack()[-1]==shelf
        if capture:=os.environ.get("WINUI_SHELF_SCREENSHOT"):
            image=bind("XGetImage",[P,U,I,I,UI,UI,U,I],P)
            pixel=bind("XGetPixel",[P,I,I],U)
            delimage=bind("XDestroyImage",[P])
            im=image(display,root,0,0,rw,rh,(1<<64)-1,2);assert im
            try:
                raster=bytearray()
                for y in range(rh):
                    for x1 in range(rw):
                        px=pixel(im,x1,y);raster.extend(((px>>16)&255,(px>>8)&255,px&255))
                pathlib.Path(capture).write_bytes(f"P6\n{rw} {rh}\n255\n".encode()+raster)
            finally:delimage(im)
        click(45,sy+sh//2);wait(lambda:selected()==a and is_mapped(fa)==2 and property32(shelf,b"_WINUI_MINIMIZED_WINDOWS")==[b],"click shelf tile restores a")
        chord(SUPER,UP);wait(lambda:geometry(fa)==(0,0,rw,rh-sh),"maximized client reserves existing shelf")
        assert stack()[-1]==shelf
        click(45,sy+sh//2);wait(lambda:selected()==b and is_mapped(fb)==2 and is_mapped(shelf)==0 and not property32(shelf,b"_WINUI_MINIMIZED_WINDOWS"),"last tile restores b and hides shelf")
        wait(lambda:geometry(fa)==(0,0,rw,rh),"maximized client regains freed work area")
        click(70,12);wait(lambda:selected()==a,"focus maximized a")
        chord(SUPER,UP);wait(lambda:geometry(fa)==resized,"normal geometry unchanged by shelf reflow")

        # A fixed-size client cannot be resized from either the WM frame or a
        # client configure request; programmatic live hint updates work too.
        def size_hints(w,minw,minh,maxw,maxh,incw=1,inch=1):
            hints=(U*18)();hints[0]=(1<<4)|(1<<5)|(1<<6)|(1<<8)
            hints[5],hints[6],hints[7],hints[8]=minw,minh,maxw,maxh
            hints[9],hints[10]=incw,inch;hints[15]=0;hints[16]=0
            prop(display,w,atom(display,b"WM_NORMAL_HINTS",0),atom(display,b"WM_SIZE_HINTS",0),32,0,C.cast(hints,P),18);sync(display,0)
        fixed=create(display,root,600,150,180,110,0,0,0xc0c0c0);store(display,fixed,b"Fixed dialog")
        size_hints(fixed,180,110,180,110);mapw(display,fixed);sync(display,0)
        ff=wait(lambda:parent(fixed),"fixed dialog adopted")
        wait(lambda:selected()==fixed,"fixed focused");original=geometry(ff)
        assert geometry(fixed)[2:]==(180,110)
        fx,fy,fw,fh=original;point(fx+fw-2,fy+fh-2);button(True);point(fx+fw+50,fy+fh+45);button(False)
        assert geometry(ff)==original
        resize(display,fixed,240,160);sync(display,0);time.sleep(.2);assert geometry(fixed)[2:]==(180,110)
        chord(SUPER,UP);assert geometry(ff)==original and atom(display,b"_NET_WM_STATE_MAXIMIZED_HORZ",0) not in property32(fixed,b"_NET_WM_STATE")
        size_hints(fixed,140,90,260,170,10,5);time.sleep(.2)
        resize(display,fixed,243,131);sync(display,0);wait(lambda:geometry(fixed)[2:]==(240,130),"client resize snapped to live increments")
        normal_hint=geometry(ff);fx,fy,fw,fh=normal_hint
        point(fx+1,fy+1);button(True);point(fx-80,fy-100);button(False)
        wait(lambda:geometry(fixed)[2:]==(260,170),"hinted mouse resize clamps max")
        gx,gy,gw,gh=geometry(ff);assert gx+gw==fx+fw and gy+gh==fy+fh
        resize(display,fixed,1,1);sync(display,0);wait(lambda:geometry(fixed)[2:]==(140,90),"minimum client size respected")
        before_max=geometry(ff);chord(SUPER,UP);wait(lambda:geometry(fixed)[2:]==(260,170) and geometry(ff)[:2]==(0,0),"hinted maximize respects max")
        chord(SUPER,UP);wait(lambda:geometry(ff)==before_max,"hinted restore")
        destroy(display,fixed);sync(display,0);wait(lambda:fixed not in property32(root,b"_NET_CLIENT_LIST"),"fixed fixture removed")

        # More tiles than fit on one page. Navigate by the right arrow and
        # restore a visible tile by real pointer click; destroying a minimized
        # client removes the stale tile without requiring it to be restored.
        many=[]
        n=max(12,rw//100+4)
        for i in range(n):
            w=create(display,root,120,200,160,100,0,0,0xc0c0c0)
            store(display,w,("Minimized fixture %02d"%i).encode());mapw(display,w);sync(display,0)
            f=wait(lambda:parent(w),"overflow fixture adopted")
            wait(lambda:selected()==w,"overflow fixture focused")
            chord(SUPER,DOWN);wait(lambda:is_mapped(f)==0,"overflow fixture minimized")
            many.append(w)
        wait(lambda:property32(shelf,b"_WINUI_MINIMIZED_WINDOWS")==many,"overflow complete list")
        first_page=property32(shelf,b"_WINUI_SHELF_VISIBLE")
        assert 0<len(first_page)<len(many) and first_page[0]==many[0]
        sx,sy,sw,sh=geometry(shelf)
        click(rw-14,sy+sh//2)
        second_page=wait(lambda:(v if v and v[0]!=first_page[0] else None) if (v:=property32(shelf,b"_WINUI_SHELF_VISIBLE")) else None,"shelf next page")
        chosen=second_page[0]
        click(50,sy+sh//2);wait(lambda:selected()==chosen and chosen not in property32(shelf,b"_WINUI_MINIMIZED_WINDOWS"),"second-page tile click restores correct client")
        remaining=property32(shelf,b"_WINUI_MINIMIZED_WINDOWS");stale=remaining[-1]
        destroy(display,stale);sync(display,0);wait(lambda:stale not in property32(shelf,b"_WINUI_MINIMIZED_WINDOWS") and stale not in property32(root,b"_NET_CLIENT_LIST"),"destroyed minimized client removes tile")
        for w in many:
            if w!=stale:destroy(display,w)
        sync(display,0);wait(lambda:not property32(shelf,b"_WINUI_MINIMIZED_WINDOWS") and is_mapped(shelf)==0,"shelf hides after cleanup")
        print("WM_SHELF_HINTS_PASS two tiles, restore by click, maximize work area, fixed/min/max/increment hints, live hints, overflow and stale cleanup")
        destroy(display,a);destroy(display,b);sync(display,0)
        print("WM_MODERN_X11_PASS original min/max/restore, edges/corners, hidden restore, double-click, four default bindings, live reload + duplicate fallback, explicit launcher argv")
    finally:
        if proc.poll() is None:proc.terminate()
        stdout,stderr=proc.communicate(timeout=10);close(display)
        if stdout:print(stdout)
        if stderr:print(stderr,file=sys.stderr)
