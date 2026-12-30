#!/usr/bin/env python3
"""Compile original local Clipboard Viewer routines, not redistributing them."""
import sys,pathlib,re,hashlib,subprocess
if len(sys.argv)!=3: raise SystemExit("usage: prepare-clipboard.py CLIPBRD_SOURCE PRIVATE_BUILD")
src=pathlib.Path(sys.argv[1]).resolve();out=pathlib.Path(sys.argv[2]).resolve()
repo=pathlib.Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents: raise SystemExit("private output required")
out.mkdir(parents=True,exist_ok=True)
text=(src/"CLIPBRD.C").read_bytes().decode("latin-1")
def func(signature):
    start=text.index(signature); first=text.index("{",start); depth=0
    for token in re.finditer(r'/\*.*?\*/|//[^\r\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]',text[first:],re.S):
        if token.group()=="{": depth+=1
        elif token.group()=="}":
            depth-=1
            if depth==0:return text[start:first+token.end()]
    raise ValueError(signature)
body="\n\n".join(func(n) for n in [
"LONG NEAR PASCAL CchLine(",
"WORD NEAR PASCAL GetBestFormat(",
"BOOL NEAR PASCAL ClearClipboard(",
"void NEAR PASCAL GetClipboardName(",
"void NEAR PASCAL UpdateCBMenu(",
])
# Maintain the original private format preference table, byte-for-byte.
table=re.search(r"(?ms)^WORD\s+rgfmt\[\]\s*=\s*\{.*?\};",text).group(0)
names="CBM_AUTO CBM_CLEAR CBM_SAVEAS IDS_CLEARTITLE IDS_CONFIRMCLEAR IDS_ERROR IDS_CLEAR SMALLBUFFERLEN BUFFERLEN".split()
header=(src/"CLIPBRD.H").read_text(encoding="latin-1")
constants={n:re.search(r"(?m)^#define\s+"+n+r"\s+(\S+)",header).group(1) for n in names}
bridge=r"""
#include <stdint.h>
#include <stddef.h>
#undef NULL
#define NULL 0
#define NEAR
#define PASCAL
#define huge
#define TRUE 1
#define FALSE 0
typedef uint16_t HWND,HDC,HMENU,HANDLE,WORD;
typedef int32_t LONG,BOOL;
typedef uint32_t DWORD;
typedef char *LPSTR;
#define WM_USER 0x400
#define CF_TEXT 1
#define CF_BITMAP 2
#define CF_METAFILEPICT 3
#define CF_SYLK 4
#define CF_DIF 5
#define CF_TIFF 6
#define CF_OEMTEXT 7
#define CF_DIB 8
#define CF_PALETTE 9
#define CF_PENDATA 10
#define CF_RIFF 11
#define CF_WAVE 12
#define CF_OWNERDISPLAY 0x80
#define CF_DSPTEXT 0x81
#define CF_DSPBITMAP 0x82
#define CF_DSPMETAFILEPICT 0x83
#define MF_APPEND 0x100
#define MF_DELETE 0x200
#define MF_BYCOMMAND 0
#define MF_BYPOSITION 0x400
#define MF_GRAYED 1
#define MF_ENABLED 0
#define MF_CHECKED 8
#define GMEM_MOVEABLE 2
#define GMEM_LOWER 0x1000
#define WM_ASKCBFORMATNAME 0x30c
#define MB_YESNO 4
#define MB_ICONEXCLAMATION 0x30
#define MB_OK 0
#define MB_SYSTEMMODAL 0x1000
#define MB_ICONHAND 0x10
#define IDYES 6
#define LOWORD(d) ((WORD)(d))
#define MAKELONG(lo,hi) ((LONG)(((DWORD)(WORD)(hi)<<16)|(WORD)(lo)))
extern WORD CurSelFormat;
extern HMENU hMainMenu,hDispMenu;
extern HANDLE hInst;
extern int cxChar,cxMaxCharWidth;
extern DWORD GetTextExtent(HDC,char*,int);
extern BOOL IsClipboardFormatAvailable(WORD);
extern int CountClipboardFormats(void);
extern int LoadString(HANDLE,WORD,LPSTR,int);
extern int MessageBox(HWND,LPSTR,LPSTR,WORD);
extern BOOL OpenClipboard(HWND);
extern BOOL EmptyClipboard(void);
extern BOOL CloseClipboard(void);
extern BOOL InvalidateRect(HWND,void*,BOOL);
extern HANDLE GlobalAlloc(WORD,LONG);
extern LPSTR GlobalLock(HANDLE);
extern BOOL GlobalUnlock(HANDLE);
extern HANDLE GlobalFree(HANDLE);
extern void SendOwnerMessage(int,WORD,LONG);
extern int GetClipboardFormatName(int,LPSTR,int);
extern LPSTR lstrcpy(LPSTR,LPSTR);
extern WORD EnableMenuItem(HMENU,WORD,WORD);
extern HMENU GetSubMenu(HMENU,int);
extern HMENU GetMenu(HWND);
extern int GetMenuItemCount(HMENU);
extern BOOL ChangeMenu(HMENU,WORD,LPSTR,WORD,WORD);
extern WORD EnumClipboardFormats(WORD);
extern WORD CheckMenuItem(HMENU,WORD,WORD);
extern BOOL DrawMenuBar(HWND);
"""
for n,v in constants.items():bridge+=f"#define {n} {v}\n"
bridge+="\n"+table+"\n#define ifmtMax (sizeof(rgfmt)/sizeof(WORD))\n"
c=out/"clipboard-local.c";obj=out/"clipboard-local.o"
c.write_bytes((bridge+"\n"+body+"\n").encode("latin-1"))
subprocess.run(["gcc","-std=gnu89","-fPIC","-ffreestanding","-fno-stack-protector","-O2","-Wno-pointer-to-int-cast","-c",str(c),"-o",str(obj)],check=True)
print("original function SHA256",hashlib.sha256(body.encode("latin-1")).hexdigest())
print("original format table SHA256",hashlib.sha256(table.encode("latin-1")).hexdigest())
print("object SHA256",hashlib.sha256(obj.read_bytes()).hexdigest())
