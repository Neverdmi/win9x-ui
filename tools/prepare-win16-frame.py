"""Compile exact local original USER drawing bodies into a private object."""
import hashlib
from pathlib import Path
import re
import subprocess
import sys

def function(path,name):
    raw=path.read_bytes()
    m=re.search(rb"(?m)^[^\r\n/*]+[\t ]+"+name.encode()+rb"\(",raw)
    if not m: raise RuntimeError("routine not found "+name)
    opening=raw.index(b"{",m.end())
    closing=re.search(rb"(?m)^}\r?$",raw[opening:])
    if not closing: raise RuntimeError("routine end not found "+name)
    body=raw[m.start():opening+closing.start()+1]
    print(name+" function_sha256="+hashlib.sha256(body).hexdigest())
    return body

def macro(path,name):
    s=path.read_text(encoding="latin-1")
    m=re.search(r"(?m)^#define[ \t]+"+name+r"[ \t]+([^\r\n]+)$",s)
    if not m: raise RuntimeError("macro missing "+name)
    value=m.group(1).split("//")[0].split("/*")[0].strip()
    return "#define "+name+" "+value+"\n"

def fields(path,tag,typ):
    s=path.read_text(encoding="latin-1")
    m=re.search(r"typedef struct tag"+tag+r"\s*\{(.*?)\}\s*"+tag, s, re.S)
    if not m:raise RuntimeError("struct absent "+tag)
    names=re.findall(r"\b"+typ+r"\s+(\w+)\s*;",m.group(1))
    if len(names)!=21:raise RuntimeError("unexpected color field count")
    return "typedef struct { "+" ".join(typ+" "+n+";" for n in names)+" } "+tag+";\n"

def main():
    if len(sys.argv)!=3:raise SystemExit("usage: prepare-win16-frame.py CORE_SOURCE PRIVATE_BUILD")
    core=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();repo=Path(__file__).resolve().parents[1]
    if out==repo or repo in out.parents or out==core or core in out.parents:raise SystemExit("build outside source and repo")
    out.mkdir(parents=True,exist_ok=True)
    user=core/"user";inc=core/"inc"/"WINDOWS.H";userh=user/"USER.H";sysfile=user/"WMSYSERR.C";cap=user/"WMCAP3.C"
    h="""
#include <stdint.h>
#define API
#define FAR
#define PASCAL
#define NULL 0
#define TRUE 1
#define FALSE 0
#define LOWORD(x) ((uint16_t)(x))
#define LOBYTE(x) ((uint8_t)(x))
typedef uint8_t BYTE;
typedef uint16_t WORD;
typedef uint16_t HBRUSH;
typedef uint16_t HDC;
typedef uint16_t HMENU;
typedef int32_t LONG;
typedef uint32_t DWORD;
typedef int BOOL;
typedef int *LPINT;
typedef char *LPSTR;
typedef struct { int left,top,right,bottom; } RECT, *LPRECT;
typedef struct { char *hName; } WND, *HWND;
typedef struct {int cx,cy;} SIZE_HOST;
typedef struct {SIZE_HOST bmRestore,bmZoom,bmReduce;} OEM_HOST;
typedef struct {int dxClose,dxRestore,dxZoom,dxReduce;} RES_HOST;
"""
    for n in ["COLOR_ACTIVECAPTION","COLOR_INACTIVECAPTION","COLOR_WINDOWFRAME","COLOR_ACTIVEBORDER","COLOR_INACTIVEBORDER","COLOR_APPWORKSPACE","PATCOPY","PATINVERT","SRCCOPY","BS_DEFPUSHBUTTON","TRANSPARENT","ETO_CLIPPED"]:
        h+=macro(inc,n)
    for n in ["WFMINIMIZED","WFBORDERMASK","WFDLGFRAME","WFCAPTION","WEFDLGMODALFRAME","WFSIZEBOX","WFMINBOX","WFMAXBOX","WFSYSMENU","WFMAXIMIZED","NC_DRAWCAPTION","NC_DRAWFRAME","CLDLGFRAME","DF_SHIFT0","DF_SHIFT1","DF_SHIFT2","DF_SHIFT3","DF_PATCOPY","DF_PATINVERT","DF_WINDOWFRAME","DF_ACTIVECAPTION","DF_INACTIVECAPTION","DF_ACTIVEBORDER","DF_INACTIVEBORDER","DF_APPWORKSPACE","DF_GRAY","WFHPRESENT","WFVPRESENT","WFCPRESENT","WFMPRESENT","WFBORDER","WFHSCROLL","WFVSCROLL","CLDLGFRAMEWHITE"]:
        h+=macro(userh,n)
    for n in ["DF_SHIFTMASK","DF_ROPMASK","DF_HBRMASK"]:
        h+=macro(sysfile,n)
    h+=macro(cap,"CCHCAPTIONMAX")
    h+=fields(userh,"SYSCLROBJECTS","HBRUSH")+fields(userh,"SYSCOLORS","LONG")
    h+="""
static SYSCLROBJECTS sysClrObjects;
static SYSCOLORS sysColors;
static HBRUSH hbrGray,hbrWhite;
static int cxBorder,cyBorder,clBorder,cxSzBorder,cySzBorder,cxSzBorderPlus1,cySzBorderPlus1;
static int cxSize,cySize,cyCaption,cySysFontChar,cyHScroll,cxVScroll;
static HDC hdcBits=2;
static OEM_HOST oemInfo;
static RES_HOST resInfo;
static HWND hwndAltTab=0;
extern HBRUSH win16_frame_host_select(HDC,HBRUSH);
extern BOOL win16_frame_host_unrealize(HBRUSH);
extern BOOL win16_frame_host_fast(HDC,LPRECT,int,int,LONG);
extern BOOL win16_frame_host_pat(HDC,int,int,int,int,LONG);
extern BOOL win16_frame_host_fill(HDC,LPRECT,HBRUSH);
extern BOOL win16_frame_host_copy_rect(LPRECT,LPRECT);
extern BOOL win16_frame_host_inflate_rect(LPRECT,int,int);
extern BOOL win16_frame_host_offset_rect(LPRECT,int,int);
extern int win16_frame_host_test_wf(HWND,WORD);
extern BOOL win16_frame_host_visible(HWND,BOOL);
extern BOOL win16_frame_host_child(HWND);
extern BOOL win16_frame_host_window_rect(HWND,LPRECT);
extern LONG win16_frame_host_bk_color(HDC,LONG);
extern LONG win16_frame_host_text_color(HDC,LONG);
extern BOOL win16_frame_host_blt(HDC,int,int,int,int,HDC,int,int,DWORD);
extern int win16_frame_host_text_copy(char*,char*,int);
extern int win16_frame_host_window_text(HWND,char*,int);
extern DWORD win16_frame_host_text_extent(HDC,char*,int);
extern int win16_frame_host_bk_mode(HDC,int);
extern BOOL win16_frame_host_text_out(HDC,int,int,WORD,LPRECT,char*,int,LPINT);
#define SelectObject win16_frame_host_select
#define UnrealizeObject win16_frame_host_unrealize
#define FastWindowFrame win16_frame_host_fast
#define PatBlt win16_frame_host_pat
#define FillRect win16_frame_host_fill
#define CopyRect win16_frame_host_copy_rect
#define InflateRect win16_frame_host_inflate_rect
#define OffsetRect win16_frame_host_offset_rect
#define TestWF win16_frame_host_test_wf
#define IsVisible win16_frame_host_visible
#define TestwndChild win16_frame_host_child
#define GetWindowRect win16_frame_host_window_rect
#define SetBkColor win16_frame_host_bk_color
#define SetTextColor win16_frame_host_text_color
#define BitBlt win16_frame_host_blt
#define TextCopy win16_frame_host_text_copy
#define GetWindowText win16_frame_host_window_text
#define GetTextExtent win16_frame_host_text_extent
#define SetBkMode win16_frame_host_bk_mode
#define ExtTextOut win16_frame_host_text_out
extern void win16_frame_host_clr_wf(HWND,WORD);
extern void win16_frame_host_set_wf(HWND,WORD);
extern HMENU win16_frame_host_get_menu(HWND);
extern int win16_frame_host_menu_compute(HMENU,HWND,int,int,int);
#define ClrWF win16_frame_host_clr_wf
#define SetWF win16_frame_host_set_wf
#define GetMenu win16_frame_host_get_menu
#define MenuBarCompute win16_frame_host_menu_compute
"""
    ending="""
// New host adapter setup; no Windows application logic in this wrapper.
void win16_frame_configure(const uint32_t *colors, int border_x, int border_y,
 int sizing_count, int size_x, int size_y, int font_height,
 int close_x, int reduce_x, int zoom_x,int restore_x,
 int reduce_width, int zoom_width,int restore_width)
{
    int i;
    HBRUSH *brushes = (HBRUSH *)&sysClrObjects;
    LONG *rgb = (LONG *)&sysColors;
    for(i=0;i<21;i++){brushes[i]=(HBRUSH)(i+1);rgb[i]=(LONG)colors[i];}
    hbrGray=22;hbrWhite=23;
    cxBorder=border_x;cyBorder=border_y;clBorder=sizing_count;
    cxSzBorder=cxBorder*clBorder;cySzBorder=cyBorder*clBorder;
    cxSzBorderPlus1=cxSzBorder+cxBorder;cySzBorderPlus1=cySzBorder+cyBorder;
    cxSize=size_x;cySize=size_y;cySysFontChar=font_height;
    cyCaption=(size_y+border_y>font_height?size_y+border_y:font_height)+border_y;
    resInfo.dxClose=close_x;resInfo.dxReduce=reduce_x;resInfo.dxZoom=zoom_x;resInfo.dxRestore=restore_x;
    oemInfo.bmReduce.cx=reduce_width;oemInfo.bmZoom.cx=zoom_width;oemInfo.bmRestore.cx=restore_width;
}
void win16_frame_client_rect(LPRECT r){
    WND w;w.hName=0;
    CalcClientRect(&w,r);
}
void win16_frame_draw_caption(int active){
    WND w;w.hName=0;
    DrawCaption(&w,1,NC_DRAWFRAME|NC_DRAWCAPTION,active);
}
void win16_frame_draw_button(LPRECT r,int def,int pressed,HBRUSH bk){
    DrawPushButton(1,r,def?BS_DEFPUSHBUTTON:0,pressed,bk,0);
}
void win16_frame_draw_border(LPRECT r,int count, int command){
    DrawFrame(1,r,count,command);
}
"""
    c=out/"win16-frame-original.c";o=out/"win16-frame-original.o"
    c.write_bytes(h.encode("ascii")+b"\n\n".join([function(sysfile,"DrawFrame"),function(sysfile,"DrawPushButton"),function(cap,"DrawCaption"),function(user/"WMCLIENT.C","CalcClientRect")])+ending.encode("ascii"))
    subprocess.run(["gcc","-std=gnu89","-ffreestanding","-fno-stack-protector","-fPIC","-O2","-fno-strict-aliasing","-c",str(c),"-o",str(o)],check=True)
    print("object_sha256="+hashlib.sha256(o.read_bytes()).hexdigest())

if __name__=="__main__":main()
