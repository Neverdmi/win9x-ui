#!/usr/bin/env python3
"""Build locally supplied Control Panel applet enumeration and dispatcher."""
import hashlib
from pathlib import Path
import re
import subprocess
import sys

if len(sys.argv) != 3:
    raise SystemExit("usage: prepare-control-panel.py WIN31_SOURCE_ROOT PRIVATE_BUILD_DIR")
root, out = (Path(a).resolve() for a in sys.argv[1:])
repo = Path(__file__).resolve().parents[1]
if out == repo or repo in out.parents:
    raise SystemExit("build directory must be outside repository")
source = root / "core/shell/control"
out.mkdir(parents=True, exist_ok=True)
raw = (source / "CPL.C").read_bytes()
text = raw.decode("latin-1")

def extract(prefix, suffix=""):
    start = text.index(prefix)
    opening = text.index("{", start)
    depth = 0
    token = re.compile(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]', re.S)
    for match in token.finditer(text, opening):
        if match.group() == "{":
            depth += 1
        elif match.group() == "}":
            depth -= 1
            if depth == 0:
                return text[start:match.end()] + suffix
    raise ValueError("unterminated source")

handler = extract("LONG API CplApplet(HWND hWnd, WORD Msg, LONG lParam1, LONG lParam2)")
applets = extract("APPLET_INFO applets[] = {", ";")
help_decl = re.search(r'(?m)^char szControlHlp\[\].*?;', text).group()
needs = """COLORICON FONTICON PORTSICON MOUSEICON OTHERICON KEYBRDICON PRNICON INTLICON DATETIMEICON NETICON
CHILDREN INFO CHILD_COLOR CHILD_PRINTER CHILD_FONT CHILD_INTL CHILD_PORTS CHILD_KEYBOARD CHILD_MOUSE
CHILD_DATETIME CHILD_OTHER CHILD_NETWORK IDH_HELPFIRST IDH_CHILD_COLOR IDH_CHILD_PRINTER IDH_CHILD_FONT
IDH_CHILD_INTL IDH_CHILD_PORTS IDH_CHILD_KEYBOARD IDH_CHILD_MOUSE IDH_CHILD_DATETIME IDH_CHILD_OTHER
IDH_CHILD_NETWORK CPL_INIT CPL_GETCOUNT CPL_INQUIRE CPL_NEWINQUIRE CPL_DBLCLK CPL_EXIT
CPL_DO_PRINTER_SETUP CPL_DO_NETPRN_SETUP WNNC_NET_TYPE PRN PATHMAX APP_MOUSE APP_NETWORK NUM_APPLETS""".split()
defines = {}
for data in (text, (source/"CONTROL.H").read_text(encoding="latin-1"),
             (source/"CPHELP.H").read_text(encoding="latin-1"),
             (root/"core/inc/CPL.H").read_text(encoding="latin-1"),
             (root/"core/inc/WINNET.H").read_text(encoding="latin-1")):
    for n,v in re.findall(r'(?m)^\s*#define[ \t]+(\w+)[ \t]+([^\r\n]+)',data):
        if n in needs:
            v=v.split("//")[0].split("/*")[0].strip()
            if not re.fullmatch(r'[A-Za-z0-9_+() \t\-/\[\]]+',v):
                raise ValueError("unsupported declaration "+n)
            defines[n]=v
if missing:=set(needs)-defines.keys():
    raise ValueError("missing constants "+repr(missing))
# Win16's array count is small; match the original signed int loop index.
defines["NUM_APPLETS"] = "(int)(" + defines["NUM_APPLETS"] + ")"
# The original K&R-era implicit int is explicit in the generated host C.
local_handler = re.sub(r"\bstatic\s+iInitCount\b", "static int iInitCount", handler, count=1)
# The non-SOUNDAPP source branch uses the final APP_NETWORK declaration.
header = """
#include <stdint.h>
typedef uint16_t WORD, HWND, HANDLE, HICON;
typedef uint32_t DWORD;
typedef intptr_t LONG; /* native host pointer-sized lParam, no Win16 binary ABI */
typedef int BOOL;
typedef char *PSTR, *LPSTR;
typedef void *APPLET_PROC;
#define API
#define TRUE 1
#define FALSE 0
#define NULL 0
#define LOWORD(v) ((WORD)(v))
#define HIWORD(v) ((WORD)(((uintptr_t)(v)) >> 16))
#define MAKEINTRESOURCE(v) ((const char *)(uintptr_t)(WORD)(v))
typedef struct { int idIcon,idName,idInfo,idChild; BOOL bEnabled; DWORD dwContext; PSTR pszHelp; } APPLET_INFO;
typedef struct { int idIcon,idName,idInfo; LONG lData; } CPLINFO,*LPCPLINFO;
typedef struct { DWORD dwSize,dwFlags,dwHelpContext; LONG lData; HICON hIcon; char szName[32],szInfo[64],szHelpFile[128]; } NEWCPLINFO,*LPNEWCPLINFO;
extern BOOL InitControlPanel(HWND);
extern void TermControlPanel(void);
extern DWORD WNetGetCaps(WORD);
extern HICON LoadIcon(HANDLE,const char *);
extern int LoadString(HANDLE,int,char *,int);
extern char *lstrcpy(char *,const char *);
extern APPLET_PROC GetDriverStuff(char *,LPNEWCPLINFO);
extern void RunApplet(HWND,int);
extern void *GlobalLock(WORD);
extern BOOL GlobalUnlock(WORD);
extern void DoNetworkConnects(HWND,LPSTR);
extern HANDLE hInst,hSetup,hAutoInstall;
extern DWORD dwContext;
extern BOOL fDoUpgrade,fSpoolerCalling;
extern APPLET_PROC lpfnMouse;
extern char szSetupDir[],szNull[];
""" + "\n".join(f"#define {n} {defines[n]}" for n in needs)
cfile=out/"panel-local.c"
obj=out/"panel-local.o"
cfile.write_bytes((header+"\n"+help_decl+"\n"+applets+"\n"+local_handler+"\n").encode("latin-1"))
subprocess.run(["gcc","-std=gnu89","-Wall","-Wextra","-ffreestanding","-fPIC","-O2","-fno-stack-protector","-c",str(cfile),"-o",str(obj)],check=True)
for n,d in [("source",raw),("CplApplet",handler.encode("latin-1")),("applets",applets.encode("latin-1")),("object",obj.read_bytes())]:
    print(n,hashlib.sha256(d).hexdigest())
