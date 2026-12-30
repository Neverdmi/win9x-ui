#!/usr/bin/env python3
"""Compile a user-supplied local Taskman UI handler without storing source in Git."""
import hashlib
import pathlib
import re
import subprocess
import sys

if len(sys.argv) != 3:
    raise SystemExit("usage: prepare-taskman.py TASKMAN_SOURCE PRIVATE_BUILD")
src = pathlib.Path(sys.argv[1]).resolve()
out = pathlib.Path(sys.argv[2]).resolve()
repo = pathlib.Path(__file__).resolve().parents[1]
if repo == out or repo in out.parents:
    raise SystemExit("private build must be outside the repository")
out.mkdir(parents=True, exist_ok=True)
text = (src / "TASKMAN.C").read_bytes().decode("latin-1")
def routine(signature):
    start = text.index(signature)
    first = text.index("{", start)
    depth = 0
    # Ignore comments and literals while locating the closing brace.
    tokens = re.finditer(r'/\*.*?\*/|//[^\r\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]', text[first:], re.S)
    for token in tokens:
        if token.group() == "{":
            depth += 1
        elif token.group() == "}":
            depth -= 1
            if depth == 0:
                return text[start:first+token.end()]
    raise ValueError(signature)
body = "\n\n".join(routine(n) for n in [
    "void NEAR PASCAL ActivateSelectedWindow(",
    "LONG FAR PASCAL TaskmanDlgProc(",
])
header = (src / "TASKMAN.H").read_text(encoding="latin-1")
constants = {}
for n in ("MAXTASKNAMELEN", "IDD_TASKLISTBOX", "IDD_TERMINATE", "IDD_CASCADE", "IDD_TILE", "IDD_ARRANGEICONS"):
    constants[n] = int(re.search(r"(?m)^#define\s+" + n + r"\s+(\d+)", header).group(1))
# Bridge declarations: HWND/WORD are 16 bit, LONG is 32 bit and the
# local-only LPSTR carrier needs native pointer width.
bridge = r"""
#include <stdint.h>
#include <stddef.h>
typedef uint16_t HWND, WORD, HANDLE;
typedef int32_t LONG, BOOL;
typedef uintptr_t DWORD;
typedef char *LPSTR;
typedef struct { int left, top, right, bottom; } RECT, *LPRECT;
#define NEAR
#define FAR
#define PASCAL
#define TRUE 1
#define FALSE 0
#define WM_ACTIVATEAPP 0x1c
#define WM_INITDIALOG 0x110
#define WM_COMMAND 0x111
#define WM_USER 0x400
#define WM_CLOSE 0x10
#define IDOK 1
#define IDCANCEL 2
#define SM_CXSCREEN 0
#define SM_CYSCREEN 1
#define SM_CYCAPTION 4
#define GW_HWNDFIRST 0
#define GW_HWNDNEXT 2
#define GW_OWNER 4
#define LB_ADDSTRING (WM_USER+1)
#define LB_SETCURSEL (WM_USER+7)
#define LB_GETCURSEL (WM_USER+9)
#define LB_GETITEMDATA (WM_USER+26)
#define LB_SETITEMDATA (WM_USER+27)
#define LBN_DBLCLK 2
#define GWL_STYLE (-16)
#define WS_DISABLED 0x08000000UL
#define SWP_NOSIZE 1
#define SWP_NOMOVE 2
#define SW_HIDE 0
#define VK_SHIFT 0x10
#define MDITILE_VERTICAL 0
#define MDITILE_HORIZONTAL 1
#define HIWORD(x) ((WORD)((uint32_t)(x)>>16))
#define min(a,b) ((a)<(b)?(a):(b))
#define max(a,b) ((a)>(b)?(a):(b))
int MyX=0, MyY=0;
extern intptr_t SendMessage(HWND, WORD, WORD, DWORD);
extern BOOL IsWindow(HWND);
extern HWND GetLastActivePopup(HWND);
extern LONG GetWindowLong(HWND,int);
extern void SwitchToThisWindow(HWND,BOOL);
extern BOOL MessageBeep(WORD);
extern HWND GetDlgItem(HWND,WORD);
extern BOOL GetWindowRect(HWND,LPRECT);
extern int GetSystemMetrics(int);
extern BOOL MoveWindow(HWND,int,int,int,int,BOOL);
extern HWND GetWindow(HWND,WORD);
extern BOOL IsWindowVisible(HWND);
extern int GetWindowText(HWND,LPSTR,int);
extern BOOL SetWindowPos(HWND,HWND,int,int,int,int,WORD);
extern BOOL PostMessage(HWND,WORD,WORD,LONG);
extern BOOL EndDialog(HWND,BOOL);
extern HANDLE GetWindowTask(HWND);
extern BOOL IsWinoldapTask(HANDLE);
extern BOOL ShowWindow(HWND,int);
extern HWND GetDesktopWindow(void);
extern void CascadeChildWindows(HWND,WORD);
extern void TileChildWindows(HWND,WORD);
extern WORD GetKeyState(int);
extern WORD ArrangeIconicWindows(HWND);
"""
for name,value in constants.items():
    bridge += f"#define {name} {value}\n"
c = out / "taskman-local.c"
c.write_bytes((bridge + "\n" + body + "\n").encode("latin-1"))
obj = out / "taskman-local.o"
subprocess.run(["gcc","-std=gnu89","-fPIC","-ffreestanding","-fno-stack-protector","-O2","-Wall","-Wextra","-c",str(c),"-o",str(obj)], check=True)
print("unchanged function bytes sha256",hashlib.sha256(body.encode("latin-1")).hexdigest())
print("object sha256",hashlib.sha256(obj.read_bytes()).hexdigest())
