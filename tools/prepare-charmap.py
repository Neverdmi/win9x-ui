#!/usr/bin/env python3
"""Compile local Character Map selection/copy routines; no original code committed."""
import hashlib,re,subprocess,sys
from pathlib import Path
if len(sys.argv)!=3:raise SystemExit("usage: prepare-charmap.py WIN31_SOURCE_ROOT PRIVATE_BUILD_DIR")
root,out=(Path(s).resolve() for s in sys.argv[1:])
repo=Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents:raise SystemExit("build outside repository")
out.mkdir(parents=True,exist_ok=True)
src=root/"apps/charmap";raw=(src/"CHARMAP.C").read_bytes();text=raw.decode("latin-1")
def extract(prefix):
 start=text.index(prefix);opening=text.index("{",start);depth=0
 token=re.compile(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]',re.S)
 for m in token.finditer(text,opening):
  if m.group()=="{":depth+=1
  if m.group()=="}":
   depth-=1
   if not depth:return text[start:m.end()]
 raise ValueError("unterminated function "+prefix)
functions=[extract(p) for p in ("int ChFromSymLParam(psycm, lParam)","HANDLE GetEditText(hwndDlg)","void CopyString(hwndDlg)","void SendRTFToClip(hwndDlg, lpstrText)")]
typedefs=(src/"CHARMAP.H").read_text(encoding="latin-1")
structs=[re.search(r'typedef struct tag'+name+r'\s*\{.*?\}\s*'+name+r';',typedefs,re.S).group() for name in ("SYCM","ITEMDATA")]
names="ID_STRING ID_FONT IDS_RTF WM_USER EM_GETSEL CB_GETCURSEL CB_GETITEMDATA CB_GETLBTEXT CF_TEXT CF_OWNERDISPLAY LF_FACESIZE SYMBOL_CHARSET FF_DECORATIVE FF_MODERN FF_ROMAN FF_SCRIPT FF_SWISS".split()
defines={}
for dat in ((src/"CMDLG.H").read_text(encoding="latin-1"),(root/"core/inc/WINDOWS.H").read_text(encoding="latin-1")):
 for n,v in re.findall(r"(?m)^\s*#define[ \t]+(\w+)[ \t]+([^\n\r]+)",dat):
  if n in names:
   v=v.split("//")[0].split("/*")[0].strip()
   if not re.fullmatch(r'[A-Za-z0-9_+*() \t-]+',v):raise ValueError(n)
   defines[n]=v
if missing:=set(names)-defines.keys():raise ValueError(missing)
globals_text="\n".join(re.search(r'(?m)^'+prefix+r'[^;]*;',text).group() for prefix in ("int cchSymRow","int cchSymCol","UCHAR chSymFirst","UCHAR chSymLast","SYCM sycm"))
header="""
#include <stdint.h>
typedef uint16_t HANDLE,HWND,HDC,HFONT,HBITMAP,WORD;
typedef uint32_t DWORD;
typedef uint8_t UCHAR,BYTE;
typedef intptr_t LPARAM;
typedef int BOOL;
typedef char *LPSTR;
#define NULL 0
#define TRUE 1
#define FALSE 0
#define FAR
#define LOWORD(v) ((WORD)(v))
#define HIWORD(v) ((WORD)(((uint32_t)(v))>>16))
#define min(a,b) ((a)<(b)?(a):(b))
#define max(a,b) ((a)>(b)?(a):(b))
extern HANDLE hInst,hstrClipboard;
extern HFONT hFontClipboard;
extern WORD wCFRichText;
extern BOOL fDelClipboardFont;
extern HWND GetDlgItem(HWND,int);
extern int GetWindowTextLength(HWND);
extern HANDLE GlobalAlloc(WORD,int);
extern void *GlobalLock(HANDLE);
extern BOOL GlobalUnlock(HANDLE);
extern HANDLE GlobalFree(HANDLE);
extern int GetWindowText(HWND,char *,int);
extern DWORD SendMessage(HWND,WORD,WORD,LPARAM);
extern DWORD SendDlgItemMessage(HWND,int,WORD,WORD,LPARAM);
extern char *lstrcpy(char *,const char *);
extern char *lstrcat(char *,const char *);
extern int lstrlen(const char *);
extern BOOL OpenClipboard(HWND);
extern BOOL EmptyClipboard(void);
extern HANDLE SetClipboardData(WORD,HANDLE);
extern BOOL CloseClipboard(void);
extern BOOL DeleteObject(HFONT);
extern char *itoa(int,char *,int);
extern int LoadString(HANDLE,WORD,char *,int);
extern WORD RegisterClipboardFormat(const char *);
extern void SendRTFToClip(HWND,LPSTR);
"""+"\n".join(f"#define {n} {defines[n]}" for n in names)+"\n"+structs[0]+"\ntypedef SYCM *PSYCM;\n"+structs[1]+"\n"+globals_text
wrapper="""
int charmap_hit(int x, int y, int dx, int dy){
  sycm.dxpBox=dx; sycm.dypBox=dy;
  return ChFromSymLParam(&sycm, ((uint32_t)(uint16_t)y<<16)|(uint16_t)x);
}
int charmap_dimension(int tag){
  switch(tag){case 0:return cchSymRow;case 1:return cchSymCol;case 2:return chSymFirst;default:return chSymLast;}
}
"""
c=out/"charmap-local.c";o=out/"charmap-local.o"
# Explicit parentheses preserve the intentional assignments in conditions.
local_functions = [
    f.replace("if (hmem = GetEditText(hwndDlg))", "if ((hmem = GetEditText(hwndDlg)))")
     .replace("if (hmemClip  = GlobalAlloc(0, lstrlen(lpstrText) + 1))",
              "if ((hmemClip  = GlobalAlloc(0, lstrlen(lpstrText) + 1)))")
    for f in functions
]
c.write_bytes((header+"\n"+"\n\n".join(local_functions)+"\n"+wrapper).encode("latin-1"))
subprocess.run(["gcc","-std=gnu89","-Wall","-Wextra","-fno-strict-aliasing","-ffreestanding","-fPIC","-O2","-fno-stack-protector","-c",str(c),"-o",str(o)],check=True)
for name,data in [("source",raw)]+[(f.split("(")[0],f.encode("latin-1")) for f in functions]+[("object",o.read_bytes())]:print(name,hashlib.sha256(data).hexdigest())
