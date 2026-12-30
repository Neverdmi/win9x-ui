#!/usr/bin/env python3
"""Locally extract and compile a small set of original Program Manager routines."""
import re
import sys
import subprocess
import hashlib
from pathlib import Path

if len(sys.argv) != 3:
    raise SystemExit("usage: prepare-progman-group.py SOURCE PRIVATE_BUILD")
source = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
repo = Path(__file__).resolve().parents[1]
if out == repo or repo in out.parents:
    raise SystemExit("choose a private output outside this Git repository")
out.mkdir(parents=True, exist_ok=True)
src = (source / "PMGROUP.C").read_bytes()
text = src.decode("latin-1")

names = ("MakeFirstItemLast", "ItemHitTest", "IconExcludedRgn",
         "BringItemToTop", "OfficialRect", "IconOverlaps", "ComputeIconPosition")

# The matcher skips comments and quoted literals when locating closing braces.
lexemes = re.compile(r"""//[^\r\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[{}]""", re.S)

def function(name):
    start = re.search(r"(?m)^(?:PITEM|HRGN|BOOL|void)\s+(?:FAR|NEAR)\s+PASCAL\s+" + name + r"\s*\(", text)
    if not start:
        raise ValueError("no original definition of " + name)
    first = text.index("{", start.end())
    depth = 0
    for tok in lexemes.finditer(text, first):
        if tok.group() == "{":
            depth += 1
        elif tok.group() == "}":
            depth -= 1
            if depth == 0:
                return text[start.start():tok.end()]
    raise ValueError("unterminated definition of " + name)

# Independent native host declarations, not the original segmented structures.
header = r'''
#define int32_t __INT32_TYPE__
#define uint32_t __UINT32_TYPE__
#define NULL 0 /* valid null pointer constant and zero Win16 handle */
#define NEAR
#define FAR
#define PASCAL
#define TRUE 1
#define FALSE 0
#define WS_MINIMIZE 0x20000000u
#define WS_HSCROLL 0x00100000u
#define WS_VSCROLL 0x00200000u
#define GWL_STYLE (-16)
#define SB_HORZ 0
#define SB_VERT 1
#define DT_WORDBREAK 0x10
#define DT_SINGLELINE 0x20
#define DT_NOPREFIX 0x800
#define DT_CALCRECT 0x400
#define RGN_OR 2
typedef int32_t BOOL;
typedef uint32_t HWND, HRGN, HDC, HFONT, DWORD;
typedef char *LPSTR;
typedef struct { int32_t x, y; } POINT;
typedef struct { int32_t left,top,right,bottom; } RECT, *LPRECT;
typedef struct { uint32_t length; RECT rcNormalPosition; } WINDOWPLACEMENT;
typedef struct item_node { struct item_node *pNext; int32_t iItem; RECT rcIcon,rcTitle; } ITEM, *PITEM;
typedef struct { HWND hwnd; PITEM pItems; } GROUP, *PGROUP;
extern int32_t cxIconSpace, cyIconSpace, cxArrange, cyArrange, cxOffset, dyBorder, bIconTitleWrap;
extern HFONT hFontTitle;
extern BOOL PtInRect(const RECT *, POINT);
extern BOOL IntersectRect(LPRECT,const RECT *, const RECT *);
extern BOOL OffsetRect(LPRECT,int,int);
extern BOOL SetRect(LPRECT,int,int,int,int);
extern BOOL IsRectEmpty(const RECT *);
extern HRGN CreateRectRgn(int,int,int,int);
extern BOOL SetRectRgn(HRGN,int,int,int,int);
extern int CombineRgn(HRGN, HRGN, HRGN,int);
extern BOOL DeleteObject(HRGN);
extern BOOL InvalidateRgn(HWND,HRGN,BOOL);
extern BOOL InvalidateRect(HWND,const RECT *,BOOL);
extern DWORD GetWindowLong(HWND,int);
extern BOOL GetWindowPlacement(HWND,WINDOWPLACEMENT *);
extern BOOL GetClientRect(HWND,LPRECT);
extern int GetScrollPos(HWND,int);
extern BOOL GetScrollRange(HWND,int,int *,int *);
extern int lstrlen(const char *);
extern HDC GetDC(HWND);
extern HFONT SelectObject(HDC,HFONT);
extern int DrawText(HDC,const char *,int,LPRECT,uint32_t);
extern int ReleaseDC(HWND,HDC);
'''
parts=[]
for name in names:
    f = function(name)
    parts.append(f)
    print(name, hashlib.sha256(f.encode("latin-1")).hexdigest())
local = out / "progman-group-local.c"
local.write_bytes(header.encode("ascii") + b"\n".join(p.encode("latin-1") for p in parts) + b"\n")
obj = out / "progman-group-local.o"
subprocess.run(["gcc","-std=gnu89","-ffreestanding","-fno-stack-protector","-fPIC","-O2","-c",str(local),"-o",str(obj)],check=True)
print("original source",hashlib.sha256(src).hexdigest())
print("object", hashlib.sha256(obj.read_bytes()).hexdigest())
