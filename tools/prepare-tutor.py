#!/usr/bin/env python3
"""Compile the original release Contents and Instructions dialog procedures locally."""
import hashlib,re,subprocess,sys
from pathlib import Path
if len(sys.argv)!=3:raise SystemExit("usage: prepare-tutor.py WIN31_SOURCE_ROOT PRIVATE_BUILD_DIR")
root,out=(Path(s).resolve() for s in sys.argv[1:])
repo=Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents:raise SystemExit("build outside repository")
out.mkdir(parents=True,exist_ok=True)
src=root/"apps/tutor";raw=(src/"DIALOG.C").read_bytes();text=raw.decode("latin-1")
def extract(prefix):
 start=text.index(prefix);opening=text.index("{", start);depth=0
 for m in re.compile(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]',re.S).finditer(text,opening):
  if m.group()=="{":depth+=1
  if m.group()=="}":
   depth-=1
   if not depth:return text[start:m.end()]
 raise ValueError(prefix)
fn=[extract("BOOL CALLBACK MenuDlgProc("),extract("BOOL CALLBACK InstructionDlgProc(")]
needs="""WM_INITDIALOG WM_COMMAND WM_LBUTTONUP WM_SETFONT IDCANCEL IDOK
IDMTXT_START IDMTXT_BEGIN_MOUSE IDM_CONTENTS IDMTXT_WINDOW IDMTXT_MOUSE_LESSONS
CUR_DIALOG_CONTENTS ID_RESTART ID_START ID_MOVE ID_MENUS ID_DIALOG_BOXES ID_SWITCH ID_CLOSE ID_EXIT ID_INSTRUCTIONS IDD_MOUSE_LESSONS
CHG_MENU_NOCHANGE CHG_RESTART CHG_MENU_GROUP_INTRO CHG_MENU_MAX_INTRO CHG_MENU_MENU_INTRO CHG_MENU_DLG_CONTROLS_INTRO CHG_MENU_FOCUS_INTRO CHG_MENU_CLOSING_INTRO CHG_MENU_EXIT_TUTORIAL CHG_MENU_INSTRUCTIONS CHG_MENU_MOUSE_INTRO
IDS_MENU_ERROR IDH_BMP_ESC_KEY IDTXT_CLICK1 IDTXT_EXIT IDTXT_INSTRUCTIONS IDTXT_TITLE_TEXT_BOX IDTXT_TITLE_NAV_BAR IDTXT_RETURN CUR_DIALOG_INSTRUCTIONS IDS_INSTRUCTION_ERROR IDS_INSTRUCTION_TXT_ERROR""".split()
defs={}
for p in (src/"DIALOGS.H",src/"MENU.H",src/"HEADER.H",src/"HELP.H",root/"core/inc/WINDOWS.H"):
 for n,v in re.findall(r"(?m)^\s*#define[ \t]+(\w+)[ \t]+([^\r\n]+)",p.read_text(encoding="latin-1")):
  if n in needs:
   v=v.split("//")[0].split("/*")[0].strip()
   if not re.fullmatch(r'[A-Za-z0-9_+() \t-]+',v):raise ValueError(n)
   defs[n]=v
if missing:=set(needs)-defs.keys():raise ValueError(missing)
header="""
#include <stdint.h>
typedef int BOOL;
typedef uint16_t HWND,HDC,HFONT,HBITMAP,UINT,WPARAM;
typedef intptr_t LPARAM;
typedef struct{int left,top,right,bottom;}RECT;
typedef struct{HBITMAP hbmp;}BMPDATA;
#define CALLBACK
#define TRUE 1
#define FALSE 0
#define NULL 0
#define REMOVEOBJECT(p) RemoveObject(p)
extern HWND hwndCurDlg;
extern HDC hdcClient,hdcDesktop;
extern HFONT hfontBold,hfontHelv10Normal,hfontTmsRmn22;
extern char txtHelv[],txtTmsRmn[];
extern UINT fsCurDialog;
extern BOOL fDrawCue;
extern int nCueClickStr;
extern RECT rcClickObject;
extern BMPDATA bpdEscKey;
extern HFONT CreateLogFont(HDC,char*,int,BOOL,BOOL);
extern intptr_t SendDlgItemMessage(HWND,int,UINT,WPARAM,LPARAM);
extern void RemoveCueMsg(void);
extern BOOL EndDialog(HWND,int);
extern BOOL SetRect(RECT*,int,int,int,int);
extern void DrawClickCue(HDC,void*,UINT);
extern void GetBmpFromTopic(UINT,BMPDATA*);
extern void RemoveObject(HFONT*);
extern void doHint(UINT);
"""+"\n".join(f"#define {n} {defs[n]}" for n in needs)
# Retain the callback ABI, explicitly consume its intentionally unused argument.
local_fn = [f.replace("{", "{\n    (void)lParam;", 1) for f in fn]
c=out/"tutor-local.c";o=out/"tutor-local.o";c.write_bytes((header+"\n"+"\n\n".join(local_fn)+"\n").encode("latin-1"))
subprocess.run(["gcc","-std=gnu89","-Wall","-Wextra","-ffreestanding","-fPIC","-O2","-fno-stack-protector","-c",str(c),"-o",str(o)],check=True)
for name,data in [("source",raw)]+[(f.split("(")[0],f.encode("latin-1"))for f in fn]+[("object",o.read_bytes())]:print(name,hashlib.sha256(data).hexdigest())
