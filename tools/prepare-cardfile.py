#!/usr/bin/env python3
"""Compile authorized original Cardfile and shared text-search routines locally."""
from pathlib import Path
import re,sys,hashlib,subprocess
if len(sys.argv)!=3:raise SystemExit("usage: prepare-cardfile.py SOURCE PRIVATE_BUILD")
src=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();repo=Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents:raise SystemExit("private build must be outside Git repository")
out.mkdir(parents=True,exist_ok=True)
spec={src/"CARD.C":("AddCurCard","DeleteCard"),src/"FIND.C":("ForwardSearch","ReverseSearch","DoGoto"),
      src.parent/"common"/"LSTRFNS.C":("StrStr","StrStrI","StrRStr","StrRStrI")}
lex=re.compile(r"""//[^\r\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[{}]""",re.S)
def extract(text,name):
    m=re.search(r"(?m)^(?:LPSTR\s+PASCAL|void|int)\s+"+name+r"\s*\(",text)
    if not m:raise ValueError(name)
    begin=text.index("{",m.end());depth=0
    for t in lex.finditer(text,begin):
        if t.group()=="{":depth+=1
        elif t.group()=="}":
            depth-=1
            if depth==0:return text[m.start():t.end()]
    raise ValueError(name)
header=r'''
#define PASCAL
#define FAR
#define far
#define NULL ((void*)0)
#define TRUE 1
#define FALSE 0
#define CARDTEXTSIZE 451
#define CCARDFILE 141
#define ECANTFIND 34
#define EM_GETSEL 0xb0
#define EM_SETSEL 0xb1
#define LB_SETCURSEL 0x186
#define SB_THUMBPOSITION 4
#define MB_OK 0
#define MB_ICONHAND 0x10
#define MB_SYSTEMMODAL 0x1000
#define LOWORD(x) ((WORD)(x))
#define HIWORD(x) ((WORD)((DWORD)(x)>>16))
#define MAKELONG(a,b) ((DWORD)(WORD)(a)|((DWORD)(WORD)(b)<<16))
#define OFFSET(x) ((__UINTPTR_TYPE__)(x))
#define AnsiNext(x) ((x)+1)
typedef __UINT16_TYPE__ WORD,*LPWORD;
typedef __UINT32_TYPE__ DWORD,HWND,HCURSOR,HANDLE;
typedef unsigned char BYTE;
typedef int BOOL;
typedef char *LPSTR;
typedef struct {DWORD lfData;char line[41];} CARDHEADER,*LPCARDHEADER;
typedef struct {void *lpObject;} CARD;
extern CARDHEADER CurCardHead;
extern int cCards,iFirstCard,CardPhone;
extern BOOL fRepeatSearch,fCase;
extern HANDLE hCards;
extern HWND hListWnd,hEditWnd,hCardWnd,hIndexWnd,hDlgFind;
extern HCURSOR hWaitCurs;
extern char szSearch[40],native_text[2048],NotEnoughMem[64],szCardfile[64];
#define szText (native_text+512)
extern void *GlobalLock(HANDLE);
extern BOOL GlobalUnlock(HANDLE);
extern void RepMov(void*,const void*,int),RepMovDown(void*,const void*,int);
extern void InitPhoneList(HWND,int);
extern int lstrcmp(const char*,const char*),lstrlen(const char*);
extern HCURSOR SetCursor(HCURSOR);
extern int GetWindowText(HWND,char*,int);
extern DWORD SendMessage(HWND,unsigned,DWORD,DWORD);
extern int ReadCurCardData(CARDHEADER*,CARD*,char*);
extern void PicDelete(CARD*);
extern BOOL ScrollCards(HWND,int,int);
extern int MessageBox(HWND,const char*,const char*,unsigned);
extern int wsprintf(char*,const char*,const char*);
extern int EnableWindow(HWND,int);
extern void BuildAndDisplayMsg(int,const char*);
extern HWND SetFocus(HWND);
extern LPSTR StrStr(LPSTR,LPSTR),StrStrI(LPSTR,LPSTR),StrRStr(LPSTR,LPSTR,LPSTR),StrRStrI(LPSTR,LPSTR,LPSTR);
extern LPSTR StrChr(LPSTR,WORD),StrChrI(LPSTR,WORD),ReverseScan(LPSTR,int,BYTE),StrEndN(LPSTR,int);
extern short StrCmpN(LPSTR,LPSTR,short),StrCmpNI(LPSTR,LPSTR,short);
'''
parts=[]
for file,names in spec.items():
    raw=file.read_bytes();print(file.name,hashlib.sha256(raw).hexdigest())
    for name in names:
        code=extract(raw.decode("latin-1"),name).encode("latin-1");parts.append(code);print(name,hashlib.sha256(code).hexdigest())
c=out/"cardfile-local.c";c.write_bytes(header.encode("ascii")+b"\n".join(parts)+b"\n")
o=out/"cardfile-local.o"
subprocess.run(["gcc","-std=gnu89","-ffreestanding","-fPIC","-fno-stack-protector","-O2","-c",str(c),"-o",str(o)],check=True)
print("object",hashlib.sha256(o.read_bytes()).hexdigest())
