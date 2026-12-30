"""Compile genuine local Paintbrush drawing procedures into a private ELF object."""
from pathlib import Path
import hashlib
import re
import subprocess
import sys

def extract(p,name):
    raw=p.read_bytes()
    m=re.search(rb"(?m)^(?:void|BOOL|DWORD|int|HDC|long)[^\r\n/*]*?[\t ]+"+name.encode()+rb"\(",raw)
    if not m: raise RuntimeError("missing "+name)
    i=raw.index(b"{",m.end())
    end=re.search(rb"(?m)^}\r?$",raw[i:])
    if not end: raise RuntimeError("unbalanced "+name)
    body=raw[m.start():i+end.start()+1]
    print(name,hashlib.sha256(body).hexdigest())
    return body

def macro(p,name):
    s=p.read_text(encoding="latin-1")
    m=re.search(r"(?m)^#define[ \t]+"+name+r"[ \t]+([^\r\n]+)",s)
    if not m:raise RuntimeError("missing "+name)
    return "#define "+name+" "+m.group(1).split("/*")[0].split("//")[0].strip()+"\n"

def main():
    if len(sys.argv)!=3:raise SystemExit("usage: prepare-pbrush.py APPS_PBRUSH_SOURCE PRIVATE_BUILD")
    src=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();repo=Path(__file__).resolve().parents[1]
    if out==repo or repo in out.parents or out==src or src in out.parents:raise SystemExit("build outside source and git")
    out.mkdir(parents=True,exist_ok=True);header=src/"PBRUSH.H";win=src.parent.parent/"core"/"inc"/"WINDOWS.H"
    h="""
#include <stdint.h>
#define NULL 0
#define abs(x) ((x)<0?-(x):(x))
#define FAR
#define PASCAL
#define PRIVATE
#define PUBLIC
#define TRUE 1
#define FALSE 0
#define LOWORD(x) ((uint16_t)(x))
#define HIWORD(x) ((uint16_t)((uint32_t)(x)>>16))
#define RGB(r,g,b) ((uint32_t)(r)|((uint32_t)(g)<<8)|((uint32_t)(b)<<16))
#define min(a,b) ((a)<(b)?(a):(b))
#define max(a,b) ((a)>(b)?(a):(b))
typedef uint16_t HDC, HWND, HBRUSH, HPEN, HCURSOR, HPALETTE, HRGN, HANDLE, HBITMAP, WORD;
typedef uint32_t DWORD, LONG;
typedef int BOOL;
typedef struct {int x,y;} POINT,*LPPOINT;
typedef struct {int left,top,right,bottom;} RECT,*LPRECT;
typedef struct {HBITMAP hBM;} DBM;
static int horzDotsMM=100,vertDotsMM=100,theSize=1,theTool,theForeg,theBackg;
static DWORD colors[28];
static DWORD *rgbColor=colors;
static RECT imageView,zoomView;
static POINT viewOrg;
static const BOOL bColor=TRUE, inMagnify=FALSE;
static HDC hMonoDC;
static int xMonoPos,yMonoPos,zoomWid,zoomHgt,zoomAmount;
static DBM dMonoBM;
static HWND pbrushWnd[16];
static HPALETTE hPalette;
static POINT polyPts[16];
static int xRoundMax,yRoundMax;
"""
    for name in ["PAINTid","TOOLid","MAXtools","ROUNDmax","ROUNDdiv","WM_TERMINATE","IDSNotEnufMem","IDSNoDC","IDSNoBrush","LINEtool","RECTFRAMEtool","RECTFILLtool","RNDRECTFRAMEtool","RNDRECTFILLtool","OVALFRAMEtool","OVALFILLtool","ROLLERtool","BRUSHtool","ERASERtool"]:
        h+=macro(header,name)
    for name in ["WM_USER","WM_LBUTTONDOWN","WM_LBUTTONUP","WM_RBUTTONDOWN","MK_SHIFT","R2_COPYPEN","PS_INSIDEFRAME","NULL_BRUSH","NULL_PEN","WHITE_BRUSH","OPAQUE","MB_OK","MB_ICONEXCLAMATION","FLOODFILLSURFACE","FLOODFILLBORDER","PATCOPY"]:
        h+=macro(win,name)
    # IDC_WAIT is a resource pointer in original headers; host never dereferences.
    h+="""
#define IDC_WAIT 32514
extern int pbrush_host_track(LPRECT,WORD*);
extern HDC pbrush_host_display(HWND);
extern int pbrush_host_save(HDC);
extern BOOL pbrush_host_restore(HDC,int);
extern BOOL pbrush_host_window_rect(HWND,LPRECT);
extern DWORD pbrush_host_set_brush_org(HDC,int,int);
extern int pbrush_host_set_rop(HDC,int);
extern int pbrush_host_get_rop(HDC);
extern HPEN pbrush_host_create_pen(int,int,DWORD);
extern HBRUSH pbrush_host_create_brush(DWORD);
extern HANDLE pbrush_host_select(HDC,HANDLE);
extern HANDLE pbrush_host_stock(int);
extern BOOL pbrush_host_delete(HANDLE);
extern BOOL pbrush_host_release(HWND,HDC);
extern int pbrush_host_bk_mode(HDC,int);
extern BOOL pbrush_host_rectangle(HDC,int,int,int,int);
extern BOOL pbrush_host_ellipse(HDC,int,int,int,int);
extern BOOL pbrush_host_round_rect(HDC,int,int,int,int,int,int);
extern DWORD pbrush_host_move(HDC,int,int);
extern BOOL pbrush_host_line(HDC,int,int);
extern BOOL pbrush_host_polygon(HDC,LPPOINT,int);
extern BOOL pbrush_host_polyline(HDC,LPPOINT,int);
extern BOOL pbrush_host_copy_rect(LPRECT,LPRECT);
extern BOOL pbrush_host_inflate(LPRECT,int,int);
extern BOOL pbrush_host_intersect(LPRECT,LPRECT,LPRECT);
extern DWORD pbrush_host_window_org(HDC,int,int);
extern BOOL pbrush_host_lp_to_dp(HDC,LPPOINT,int);
extern void pbrush_host_dirty(int,int,int,int);
extern void pbrush_host_message(int,void*,int);
extern DWORD pbrush_host_pixel(HDC,int,int);
extern BOOL pbrush_host_flood(HDC,int,int,DWORD,WORD);
extern HCURSOR pbrush_host_load_cursor(HANDLE,int);
extern HCURSOR pbrush_host_set_cursor(HCURSOR);
extern BOOL pbrush_host_client_rect(HWND,LPRECT);
extern BOOL pbrush_host_invert_rect(HDC,LPRECT);
#define GetDisplayDC pbrush_host_display
#define SaveDC pbrush_host_save
#define RestoreDC pbrush_host_restore
#define GetWindowRect pbrush_host_window_rect
#define SetBrushOrg pbrush_host_set_brush_org
#define SetROP2 pbrush_host_set_rop
#define GetROP2 pbrush_host_get_rop
#define CreatePen pbrush_host_create_pen
#define CreateSolidBrush pbrush_host_create_brush
#define SelectObject pbrush_host_select
#define GetStockObject pbrush_host_stock
#define DeleteObject pbrush_host_delete
#define ReleaseDC pbrush_host_release
#define SetBkMode pbrush_host_bk_mode
#define Rectangle pbrush_host_rectangle
#define Ellipse pbrush_host_ellipse
#define RoundRect pbrush_host_round_rect
#define MoveTo pbrush_host_move
#define LineTo pbrush_host_line
#define Polygon pbrush_host_polygon
#define Polyline pbrush_host_polyline
#define CopyRect pbrush_host_copy_rect
#define InflateRect pbrush_host_inflate
#define IntersectRect pbrush_host_intersect
#define SetWindowOrg pbrush_host_window_org
#define LPtoDP pbrush_host_lp_to_dp
#define CopyToWork pbrush_host_dirty
#define SimpleMessage pbrush_host_message
#define GetPixel pbrush_host_pixel
#define ExtFloodFill pbrush_host_flood
#define LoadCursor pbrush_host_load_cursor
#define SetCursor pbrush_host_set_cursor
#define GetClientRect pbrush_host_client_rect
#define InvertRect pbrush_host_invert_rect
/* Declarations for dormant monochrome/magnification alternatives.
   Build explicitly enables color/non-magnified mode. */
extern void SetupMonoBlt(HDC,int,int,int,int);
extern void PerformMonoBlt(HDC,int,int,int,int);
extern HDC LockDiscardableBM(DBM*,int,int);
extern BOOL UnlockDiscardableBM(DBM*);
extern DWORD SetTextColor(HDC,DWORD),SetBkColor(HDC,DWORD);
extern BOOL UnrealizeObject(HBRUSH),PatBlt(HDC,int,int,int,int,DWORD);
extern HBRUSH CreatePatternBrush(HBITMAP);
extern HRGN CreateRectRgn(int,int,int,int);
extern int SelectClipRgn(HDC,HRGN);
static WORD TrackTool(HWND w,int (*draw)(HDC,LPRECT,WORD),LPRECT r,void *flags,void *unused){
    WORD f=0;int message=pbrush_host_track(r,&f);
    if(theTool==LINEtool) *(WORD*)flags=f; else *(unsigned*)flags=f;
    return message;
}
"""
    pairs=[("PTOOLS.C","NormalizeRect"),("PTOOLS.C","ConstrainRect"),("GETASPCT.C","GetAspct"),("POLYRECT.C","PolyRect"),
           ("SHAPELIB.C","CompensateForPen"),("SHAPELIB.C","PBRectangle"),("SHAPELIB.C","PBRoundRect"),("SHAPELIB.C","PBEllipse"),
           ("SHAPELIB.C","PBMoveTo"),("SHAPELIB.C","PBLineTo"),("SHAPELIB.C","PBPolygon"),("SHAPELIB.C","PBPolyline"),
           ("SHAPELIB.C","PBExtFloodFill"),("POLYTO.C","PolyTo"),("LINEDP.C","DrawLine"),("LINEDP.C","LineDP"),
           ("RECTDP.C","DrawRect"),("RECTDP.C","RectDP"),("OVALDP.C","DrawOval"),("OVALDP.C","OvalDP"),
           ("RNDRCTDP.C","DrawRndRct"),("RNDRCTDP.C","RndRctDP"),("ROLLERDP.C","RollerDP"),("TOOLWP.C","InvertButton")]
    # C adapter: execute actual original application DPs with final native drag
    # coordinates supplied by host TrackTool. No original function bodies changed.
    tail="""
void pbrush_native_tool(int tool,int width,const uint32_t *palette,int foreground,int background,int x,int y){
    int i;POINT p;p.x=x;p.y=y;
    for(i=0;i<28;i++)colors[i]=palette[i];
    theTool=tool;theSize=width;theForeg=foreground;theBackg=background;
    switch(tool){
        case LINEtool: LineDP(1,WM_LBUTTONDOWN,0,p);break;
        case RECTFRAMEtool:case RECTFILLtool:RectDP(1,WM_LBUTTONDOWN,0,p);break;
        case OVALFRAMEtool:case OVALFILLtool:OvalDP(1,WM_LBUTTONDOWN,0,p);break;
        case RNDRECTFRAMEtool:case RNDRECTFILLtool:RndRctDP(1,WM_LBUTTONDOWN,0,p);break;
        case ROLLERtool:RollerDP(1,WM_LBUTTONDOWN,0,p);break;
    }
}
void pbrush_native_brush(int x1,int y1,int x2,int y2,int diameter){
    POINT a,b;theSize=1;a.x=x1;a.y=y1;b.x=x2;b.y=y2;
    PolyTo(1,a,b,diameter,diameter);
}
void pbrush_native_tool_highlight(int tool){InvertButton(1,tool);}
"""
    c=out/"pbrush-original.c";o=out/"pbrush-original.o"
    c.write_bytes(h.encode("ascii")+b"\n\n".join(extract(src/p,n) for p,n in pairs)+tail.encode("ascii"))
    subprocess.run(["gcc","-std=gnu89","-ffreestanding","-fno-stack-protector","-fPIC","-O2","-fno-strict-aliasing","-ffunction-sections","-c",str(c),"-o",str(o)],check=True)
    print("object_sha256",hashlib.sha256(o.read_bytes()).hexdigest())
if __name__=="__main__":main()
