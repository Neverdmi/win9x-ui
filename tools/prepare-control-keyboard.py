#!/usr/bin/env python3
"""Compile two locally supplied Win16 keyboard applet routines without editing them."""
from pathlib import Path
import hashlib
import re
import subprocess
import sys

if len(sys.argv) != 3:
    raise SystemExit("usage: prepare-control-keyboard.py WIN31_SOURCE_ROOT PRIVATE_BUILD_DIR")
root, out = (Path(a).resolve() for a in sys.argv[1:])
repo = Path(__file__).resolve().parents[1]
if out == repo or repo in out.parents:
    raise SystemExit("original materials and build output must stay outside repository")
source = root / "core/shell/control"
out.mkdir(parents=True, exist_ok=True)
raw = (source / "CPKBD.C").read_bytes()
text = raw.decode("latin-1")

def extract(prefix):
    start = text.index(prefix)
    opening = text.index("{", start)
    depth = 0
    # Skip quoted strings and comments while counting braces.
    token = re.compile(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]', re.S)
    for match in token.finditer(text, opening):
        if match.group() == "{":
            depth += 1
        elif match.group() == "}":
            depth -= 1
            if depth == 0:
                return text[start:match.end()]
    raise ValueError("unterminated source function")

functions = [extract("BOOL CALLBACK KeyboardDlg("), extract("BOOL NEAR PASCAL KeyboardSpeedSupported()")]
need = """KSPEED_EDIT KSPEED_SCROLL KDELAY_SCROLL IDD_HELP KBD WININIWINDOWS
SPI_GETKEYBOARDSPEED SPI_SETKEYBOARDSPEED SPI_GETKEYBOARDDELAY SPI_SETKEYBOARDDELAY WM_INITDIALOG
WM_HSCROLL WM_COMMAND SB_LINEUP SB_LINEDOWN SB_PAGEUP SB_PAGEDOWN SB_THUMBPOSITION
SB_TOP SB_BOTTOM SB_ENDSCROLL SB_CTL MB_OK MB_ICONINFORMATION MB_ICONASTERISK IDOK IDCANCEL
KSPEED_MIN KSPEED_MAX KSPEED_RANGE KDELAY_MIN KDELAY_MAX KDELAY_RANGE""".split()
defines = {}
for data in (text, (source / "CONTROL.H").read_text(encoding="latin-1"), (root / "core/inc/WINDOWS.H").read_text(encoding="latin-1")):
    for name, value in re.findall(r"(?m)^\s*#define[ \t]+(\w+)[ \t]+([^\r\n]+)", data):
        if name in need:
            value = value.split("//")[0].split("/*")[0].strip()
            if not re.fullmatch(r'[A-Za-z0-9_+() \t-]+', value):
                raise ValueError("unsupported declaration for " + name)
            defines[name] = value
missing = set(need) - defines.keys()
if missing:
    raise ValueError("missing constants: " + repr(missing))
header = """
#include <stdint.h>
typedef uint16_t WORD, HWND, HANDLE;
typedef int32_t LONG;
typedef int BOOL;
#define CALLBACK
#define NEAR
#define PASCAL
#define FAR
#define TRUE 1
#define FALSE 0
#define NULL 0
#define MYNUL szNull
#define HIWORD(v) ((WORD)(((uint32_t)(v)) >> 16))
#define LOWORD(v) ((WORD)(v))
extern WORD wHelpMessage, hInst;
extern char szCtlPanel[30], szNull[1];
int nSpeedScrollPos, nDelayScrollPos;
extern BOOL KeyboardSpeedSupported(void);
extern void HourGlass(BOOL);
extern int LoadString(HANDLE, WORD, char *, int);
extern void ErrMemDlg(HWND);
extern int MessageBox(HWND, const char *, const char *, WORD);
extern BOOL SystemParametersInfo(WORD, WORD, void *, BOOL);
extern void SetScrollRange(HWND, int, int, int, BOOL);
extern int SetScrollPos(HWND, int, int, BOOL);
extern HWND GetDlgItem(HWND, int);
extern void SetDlgItemText(HWND, int, const char *);
extern void SendWinIniChange(short);
extern BOOL EndDialog(HWND, int);
extern void CPHelp(HWND);
extern HANDLE GetModuleHandle(const char *);
extern void *GetProcAddress(HANDLE, const char *);
""" + "\n".join(f"#define {n} {defines[n]}" for n in need)
file = out / "keyboard-local.c"
file.write_bytes((header + "\n" + "\n\n".join(functions) + "\n").encode("latin-1"))
obj = out / "keyboard-local.o"
subprocess.run(["gcc", "-std=gnu89", "-Wall", "-Wextra", "-ffreestanding", "-fPIC", "-O2",
                "-fno-stack-protector", "-c", str(file), "-o", str(obj)], check=True)
for name, data in [("source", raw), ("KeyboardDlg", functions[0].encode("latin-1")),
                   ("KeyboardSpeedSupported", functions[1].encode("latin-1")), ("object", obj.read_bytes())]:
    print(name, hashlib.sha256(data).hexdigest())
