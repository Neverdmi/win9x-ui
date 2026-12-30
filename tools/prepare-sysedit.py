#!/usr/bin/env python3
"""Prepare original SysEdit Find/Search and shared string routines locally."""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

def extract(path,name):
    data=path.read_bytes(); text=data.decode("latin-1")
    pattern=r"(?m)^(?:STATIC\s+)?\w+\s+(?:(?:FAR|NEAR|FASTCALL|PASCAL)\s+)*"+name+r"\([^;]*?\)\s*\{"
    matches=list(re.finditer(pattern,text))
    if len(matches)!=1: raise ValueError("definition count for "+name)
    start=matches[0].start();i=text.index("{",start);depth=1
    for m in re.compile(r'/\*[\s\S]*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]').finditer(text,i+1):
        if m.group()=="{":depth+=1
        elif m.group()=="}":
            depth-=1
            if depth==0:
                body=data[start:m.end()]
                print(name,"SHA256",hashlib.sha256(body).hexdigest())
                return body
    raise ValueError("unclosed function")

def main():
    if len(sys.argv)!=3:raise SystemExit("usage: prepare-sysedit.py SYSEDIT_SOURCE PRIVATE_BUILD")
    s=Path(sys.argv[1]).resolve(strict=True);o=Path(sys.argv[2]).resolve()
    repo=Path(__file__).resolve().parent.parent
    if any(o==p or p in o.parents for p in (repo,s,s.parent/"common")):
        raise SystemExit("private build must be outside source and repository")
    o.mkdir(parents=True,exist_ok=True)
    vals={n:int(v,0) for n,v in re.findall(r"(?m)^#define\s+(\w+)\s+(0x[0-9a-fA-F]+|\d+)\b",(s/"SYSEDIT.H").read_text(encoding="latin-1"))}
    needed=["IDD_CASE","IDD_SEARCH","IDD_PREV","IDS_CANTFIND"]
    if any(n not in vals for n in needed):raise ValueError("required SysEdit IDs missing")
    shim=r"""
#include <stdint.h>
#include <stddef.h>
#define FAR
#define NEAR
#define PASCAL
#define FASTCALL
#define STATIC static
#define TRUE 1
#define FALSE 0
typedef uint16_t WORD,HWND,HANDLE,*LPWORD;
typedef uint8_t BYTE;
typedef int16_t BOOL;
typedef int32_t LONG;
typedef uint32_t DWORD;
typedef char *LPSTR;
#define LOBYTE(x) ((BYTE)(x))
#define HIBYTE(x) ((BYTE)((x)>>8))
#define LOWORD(x) ((WORD)(x))
#define HIWORD(x) ((WORD)((x)>>16))
#define MAKELONG(a,b) ((LONG)(((DWORD)(WORD)(a))|((DWORD)(WORD)(b)<<16)))
/* Platform shim: flat host addresses, not a segmented low-word offset.
   Input is bounded ASCII. The original SBCS branch was AnsiNext(x)=x+1. */
#define OFFSET(x) ((uintptr_t)(x))
#define AnsiNext(x) ((x)+1)
#define IsDBCSLeadByte(x) ((x),FALSE)
#define WM_INITDIALOG 0x0110
#define WM_COMMAND 0x0111
#define WM_SETFOCUS 0x0007
#define WM_GETTEXTLENGTH 0x000e
#define EM_GETSEL 0x00b0
#define EM_SETSEL 0x00b1
#define EM_LINEFROMCHAR 0x00c9
#define EM_LINEINDEX 0x00bb
#define EM_GETHANDLE 0x00bd
#define EN_CHANGE 0x0300
#define MB_OK 0
#define MB_ICONEXCLAMATION 0x30
#define IDOK 1
#define IDCANCEL 2
extern int lstrlen(LPSTR);
extern int lstrcmp(LPSTR,LPSTR);
extern int lstrcmpi(LPSTR,LPSTR);
extern LPSTR ReverseScan(LPSTR,WORD,BYTE);
static WORD gwMatch;
extern HWND hwndActiveEdit, hwndFrame;
extern BOOL fCase,fReverse;
extern char szSearch[160];
extern LONG SendMessage(HWND,WORD,WORD,LONG);
extern LPSTR LocalLock(HANDLE);
extern int LocalUnlock(HANDLE);
extern void MPError(HWND,WORD,WORD,LPSTR);
extern int PostMessage(HWND,WORD,WORD,LONG);
extern int CheckDlgButton(HWND,WORD,WORD);
extern int SetDlgItemText(HWND,WORD,LPSTR);
extern int EnableWindow(HWND,BOOL);
extern HWND GetDlgItem(HWND,WORD);
extern LONG SendDlgItemMessage(HWND,WORD,WORD,WORD,LONG);
extern WORD IsDlgButtonChecked(HWND,WORD);
extern WORD GetDlgItemText(HWND,WORD,LPSTR,int);
extern BOOL EndDialog(HWND,int);
"""
    shim+="\n".join(f"#define {n} {vals[n]}" for n in needed)+"\n"
    common=s.parent/"common"/"LSTRFNS.C"
    bodies=[extract(common,n) for n in ["ChrCmp","ChrCmpI","StrEndN","StrChr","StrChrI","StrCmpN","StrCmpNI","StrStr","StrRStr","StrStrI","StrRStrI"]]
    bodies.extend(extract(s/"FIND.C",n) for n in ("Search","FindDlgProc"))
    c=o/"sysedit-local.c";obj=o/"sysedit-local.o"
    c.write_bytes(shim.encode("ascii")+b"\n".join(bodies)+b"\n")
    subprocess.run(["gcc","-std=gnu11","-O2","-fPIC","-ffreestanding","-fno-strict-aliasing","-fno-stack-protector","-c",str(c),"-o",str(obj)],check=True)
    print(obj,"SHA256",hashlib.sha256(obj.read_bytes()).hexdigest())
if __name__=="__main__":
    main()
