#!/usr/bin/env python3
"""Extract original Packager routines into a private local C build."""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

def routine(path,name):
    data=path.read_bytes(); text=data.decode("latin-1")
    matches=list(re.finditer(r"(?m)^\w+\s+FAR\s+(?:PASCAL\s+)?"+name+r"\([^;]*?\)\s*\{",text))
    if len(matches)!=1:
        raise ValueError(f"expected one definition of {name}")
    start=matches[0].start(); first=text.index("{",start)
    tok=re.compile(r'/\*[\s\S]*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]')
    depth=1
    for m in tok.finditer(text,first+1):
        if m.group()=="{": depth+=1
        elif m.group()=="}":
            depth-=1
            if depth==0:
                result=data[start:m.end()]
                print(name,"SHA256",hashlib.sha256(result).hexdigest())
                return result
    raise ValueError("incomplete function")
def main():
    if len(sys.argv)!=3:
        raise SystemExit("usage: prepare-packager.py PACKAGER_SOURCE PRIVATE_BUILD")
    src=Path(sys.argv[1]).resolve(strict=True); out=Path(sys.argv[2]).resolve()
    repo=Path(__file__).resolve().parent.parent
    if any(out==p or p in out.parents for p in (repo,src)):
        raise SystemExit("private build must be outside both source and repository")
    out.mkdir(parents=True,exist_ok=True)
    defs={}
    for header in ("CMDLINK.H","DIALOG.H","OLERC.H"):
        for n,v in re.findall(r"(?m)^#define\s+(\w+)\s+(0x[0-9a-fA-F]+|\d+)\b",(src/header).read_text(encoding="latin-1")):
            defs[n]=int(v,0)
    names=["CBCMDLINKMAX","CBPATHMAX","CBMESSAGEMAX","IDD_COMMAND","IDD_ICONTEXT","IDD_LABEL"]
    if any(n not in defs for n in names):
        raise ValueError("required ABI constants missing")
    if defs["CBCMDLINKMAX"]!=500 or defs["CBPATHMAX"]!=64:
        raise ValueError("unexpected original capacities")
    shim=r"""
#include <stdint.h>
#include <stddef.h>
#define FAR
#define PASCAL
typedef uint16_t HWND;
typedef uint16_t WORD;
typedef int16_t BOOL;
typedef int32_t LONG;
typedef uint32_t DWORD;
typedef char *LPSTR;
#define FALSE 0
#define WM_INITDIALOG 0x0110
#define WM_COMMAND 0x0111
#define WM_NEXTDLGCTL 0x0028
#define EM_LIMITTEXT 0x00c5
#define IDOK 1
#define IDCANCEL 2
extern char szIconText[64], szCommand[500];
extern int SetDlgItemText(HWND,WORD,LPSTR);
extern LONG SendDlgItemMessage(HWND,WORD,WORD,WORD,LONG);
extern int PostMessage(HWND,WORD,WORD,LONG);
extern HWND GetDlgItem(HWND,WORD);
extern int GetDlgItemText(HWND,WORD,LPSTR,int);
extern int EndDialog(HWND,int);
extern int lstrlen(LPSTR);
extern DWORD MemWrite(LPSTR*,LPSTR,DWORD);
typedef struct { BOOL fCmdIsLink; char szCommand[500]; } CML,*LPCML;
_Static_assert(sizeof(BOOL)==2 && offsetof(CML,szCommand)==2,"native package field widths");
"""
    shim+="\n".join(f"#define {n} {defs[n]}" for n in names)+"\n"
    d=shim.encode("ascii")+b"\n".join(routine(src/file,name) for file,name in [
        ("DIALOGS.C","fnChangeText"),("DIALOGS.C","fnChangeCmdText"),("CMDLINK.C","CmlWriteToNative")
    ])+b"\n"
    c=out/"packager-local.c";obj=out/"packager-local.o"
    c.write_bytes(d)
    subprocess.run(["gcc","-std=gnu11","-O2","-fno-strict-aliasing","-ffreestanding","-fPIC","-fno-stack-protector","-Wno-int-conversion","-c",str(c),"-o",str(obj)],check=True)
    print(obj,"SHA256",hashlib.sha256(obj.read_bytes()).hexdigest())
if __name__=="__main__":
    main()
