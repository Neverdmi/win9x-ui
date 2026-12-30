"""Compile only selected original routines into a private Linux object."""
import sys,re,hashlib,subprocess
from pathlib import Path
if len(sys.argv)!=3: raise SystemExit("usage: prepare-accessory-notepad.py SOURCE PRIVATE_BUILD")
source,target=(Path(x).resolve() for x in sys.argv[1:])
repo=Path(__file__).resolve().parents[1]
if target==repo or repo in target.parents or target==source or source in target.parents: raise SystemExit("build outside source and repository")
target.mkdir(parents=True,exist_ok=True)
def find(filename,name):
    text=(source/filename).read_bytes().decode("latin-1")
    m=re.search(r"(?m)^(?:BOOL|void) FAR "+name+r"\([^;]*?\)\s*\{",text)
    if not m: raise ValueError("missing "+name)
    at=text.index("{",m.start());d=0
    for i in range(at,len(text)):
        if text[i]=="{":d+=1
        if text[i]=="}":
            d-=1
            if d==0:
                result=text[m.start():i+1]
                print(filename,name,hashlib.sha256(result.encode("latin-1")).hexdigest())
                return result
    raise ValueError("unclosed function")
header=r"""
#include <stdint.h>
#include <stddef.h>
extern int sprintf(char*,const char*,...);
#define FAR
#define PASCAL
typedef uint16_t WORD;
typedef int32_t BOOL, HWND, HANDLE, HCURSOR;
typedef uint32_t DWORD;
typedef intptr_t LONG;
typedef char *LPSTR;
typedef void *LPRECT;
typedef struct { char szPathName[128]; } OFSTRUCT;
extern OFSTRUCT rgbOpen;
extern HANDLE hEdit;
extern HWND hwndEdit,hwndNP,hDlgFind;
extern HCURSOR hWaitCursor;
extern int32_t fp,fUntitled,fCase,fReverse;
extern WORD wEmSetHandle;
extern char szFileName[128],szSearch[32];
extern char *szNN,*szCREATEERR,*szWE,*szFTL,*szDiskError,*szINF,*szUntitled,*szCFS;
#define TRUE 1
#define FALSE 0
#define LOWORD(x) ((WORD)(x))
#define HIWORD(x) ((WORD)(((uint32_t)(x))>>16))
#define MAKELONG(a,b) ((LONG)(((uint32_t)(WORD)(a)) | ((uint32_t)(WORD)(b)<<16)))
#define WM_SETREDRAW 0x000b
#define WM_SETTEXT 0x000c
#define WM_GETTEXTLENGTH 0x000e
#define WM_VSCROLL 0x0115
#define EM_GETSEL 0x0400
#define EM_SETSEL 0x0401
#define EM_SETMODIFY 0x0409
#define EM_LINEINDEX 0x040b
#define EM_SETHANDLE 0x040c
#define EM_GETHANDLE 0x040d
#define EM_GETTHUMB 0x040e
#define EM_REPLACESEL 0x0412
#define EM_LIMITTEXT 0x0415
#define EM_FMTLINES 0x0418
#define EM_LINEFROMCHAR 0x0419
#define LHND 0x42
#define SB_VERT 1
#define MB_APPLMODAL 0
#define MB_OK 0
#define MB_ICONEXCLAMATION 0x30
#define MB_ICONASTERISK 0x40
#define READ_WRITE 2
#define OF_REOPEN 0x8000
#define OF_PROMPT 0x2000
#define OF_CANCEL 0x0800
#define OF_READWRITE 2
#define OF_SHARE_DENY_WRITE 0x20
#define OF_READ 0
#define CCHFILENAMEMAX 128
#define CCHNPMAX 65535
#define SETHANDLEINPROGRESS 1
#define SETHANDLEFAILED 2
#define CCHTIME 12
#define CCHDATE 11
#define wsprintf sprintf
extern LONG SendMessage(HWND,WORD,WORD,LONG);
extern LONG PostMessage(HWND,WORD,WORD,LONG);
extern HCURSOR SetCursor(HCURSOR);
extern int32_t AlertBox(HWND,const char*,const char*,const char*,int32_t);
extern HANDLE LocalReAlloc(HANDLE,unsigned,int32_t);
extern char *LocalLock(HANDLE);
extern int32_t LocalUnlock(HANDLE);
extern long _llseek(int32_t,long,int32_t);
extern unsigned _lread(int32_t,char*,unsigned);
extern unsigned _lwrite(int32_t,const char*,unsigned);
extern int32_t _lclose(int32_t);
extern int32_t _lopen(const char*,int32_t);
extern int32_t _lcreat(const char*,int32_t);
extern int32_t OpenFile(const char*,OFSTRUCT*,unsigned);
extern BOOL Remove(LPSTR);
extern LPSTR AnsiToOem(LPSTR,LPSTR);
extern LPSTR OemToAnsi(LPSTR,LPSTR);
extern int32_t SetScrollPos(HWND,int32_t,int32_t,BOOL);
extern BOOL InvalidateRect(HWND,LPRECT,BOOL);
extern BOOL UpdateWindow(HWND);
extern BOOL CheckSave(BOOL);
extern void SetTitle(const char*);
extern int32_t lstrlen(const char*);
extern char *lstrcpy(char*,const char*);
extern char *lstrcat(char*,const char*);
extern char *AnsiPrev(const char*,char*);
extern char *StrStr(char*,const char*);
extern char *StrStrI(char*,const char*);
extern char *StrRStr(char*,char*,const char*);
extern char *StrRStrI(char*,char*,const char*);
extern void GetDateTime(char*,char*);
void New(BOOL);
void InsertDateTime(BOOL);
"""
spec=[("NPFILE.C",n) for n in ("SaveFile","LoadFile","New","AddExt")]+[("NPMISC.C","Search"),("NPDATE.C","InsertDateTime")]
c=target/"notepad-local.c"
c.write_bytes((header+"\n\n".join(find(*f) for f in spec)+"\n").encode("latin-1"))
obj=target/"notepad-local.o"
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-c",str(c),"-o",str(obj)],check=True)
print("notepad-local.o",hashlib.sha256(obj.read_bytes()).hexdigest())
