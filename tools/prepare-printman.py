#!/usr/bin/env python3
"""Prepare unchanged Print Manager routines from a private local source tree."""
import sys, pathlib, re, hashlib, subprocess
if len(sys.argv)!=3: raise SystemExit("usage: prepare-printman.py PRINTMAN_SOURCE PRIVATE_BUILD")
src=pathlib.Path(sys.argv[1]).resolve()
out=pathlib.Path(sys.argv[2]).resolve()
repo=pathlib.Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents: raise SystemExit("private output required")
out.mkdir(parents=True,exist_ok=True)
text=(src/"SPOOLUSR.C").read_bytes().decode("latin-1")
def func(signature):
    start=text.index(signature)
    first=text.index("{",start)
    depth=0
    for token in re.finditer(r'/\*.*?\*/|//[^\r\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]',text[first:],re.S):
        if token.group()=="{": depth+=1
        elif token.group()=="}":
            depth-=1
            if depth==0: return text[start:first+token.end()]
    raise ValueError(signature)
body="\n\n".join(func(s) for s in ["long pascal JobAndPortFromLine(register short i)", "void far pascal SpoolerCommand(hWnd, id)"])
names="LINE_INDEX LINE_BLANK LINE_PORT LINE_JOB SP_USERPAUSE SP_SYSTEMPAUSE SP_QUEUESTALL BTNSTATE SHOW_QUEUE SHOW_OTHER NETWORK UPDATE ID_PAUSE ID_RESUME ID_ABORT ABOUT EXIT PRIORITY ALERT_ALWAYS ALERT_FLASH ALERT_IGNORE SHOW_TIME SHOW_SIZE PRT_SETUP NETWK_CONNECTIONS HELP_NDEX HELP_HELP HELP_SEARCH IDS_NAME IDS_TERMINATE IDS_SPOOLER IDS_PRIO IDS_PHIGH IDS_ALERT IDS_FIRSTALERT IDS_ALERTALWAYS IDS_NO IDS_DISPTIME IDS_DISPSIZE IDS_NOHELPTITLE IDS_NOHELPMSG IDH_HELPFIRST EOF".split()
constants={}
pool="\n".join((src/n).read_text(encoding="latin-1") for n in ["SPOOLER.H","SPOOLIDS.H","SPHELP.H","SPOOLUSR.C"])
for name in names:
    constants[name]=re.search(r"(?m)^\s*#define\s+"+name+r"\s+([^\s/]+)",pool).group(1)
bridge=r"""
#include <stdint.h>
#include <stddef.h>
typedef uint16_t HWND,WORD,HANDLE;
typedef int32_t LONG,BOOL;
typedef uintptr_t DWORD;
typedef char* LPSTR;
#define far
#define pascal
#define TRUE 1
#define FALSE 0
#define WN_SUCCESS 0
#define SP_QUEUECHANGED 0x500
#define WM_COMMAND 0x111
#define WM_CLOSE 0x10
#define MB_ICONEXCLAMATION 0x30
#define MB_OKCANCEL 1
#define MB_OK 0
#define IDCANCEL 2
#define HELP_INDEX 3
#define HELP_HELPONHELP 4
#define HELP_PARTIALKEY 0x105
#define CPL_DO_PRINTER_SETUP 100
#define CPL_DO_NETPRN_SETUP 101
#define MAKELONG(lo,hi) ((LONG)(((uint32_t)(WORD)(hi)<<16)|(WORD)(lo)))
#define MAKEINTRESOURCE(v) ((LPSTR)(uintptr_t)(WORD)(v))
typedef struct { char jobName[80]; } JCB, *FJCB;
typedef struct {
    char portname[80];
    LPSTR remotename;
    int16_t pause;
    int16_t type;
    void *portfn;
    WORD queue[16];
} SERVER;
extern SERVER *servers[];
extern WORD screen[];
extern short cSpoolLines,iPort,iJob,wNetJobid,wPrio,iAlertMode,fTime,fSize;
extern BOOL fWatchingQueues;
extern LONG dwContext;
extern HWND hInst;
extern char szHelpFile[];
extern int DoNetDialog(WORD);
extern int checkconnection(short);
extern BOOL PostMessage(HWND,WORD,WORD,LONG);
extern WORD WNetHoldJob(LPSTR,WORD);
extern WORD WNetReleaseJob(LPSTR,WORD);
extern WORD WNetCancelJob(LPSTR,WORD);
extern void NetError(HWND,int);
extern void InvalidatePort(void);
extern void *GlobalLock(HANDLE);
extern BOOL GlobalUnlock(HANDLE);
extern LPSTR lstrcpy(LPSTR,LPSTR);
extern int SpoolerError(short,short,short,LPSTR);
extern void DeleteSpoolJob(SERVER*,HANDLE);
extern void ResetPort(void*);
extern int GetWindowText(HWND,LPSTR,int);
extern WORD ShellAbout(HWND,LPSTR,LPSTR,HANDLE);
extern HANDLE LoadIcon(HWND,LPSTR);
extern void SetWinIni(short,short,LPSTR);
extern void SetCBTrans(void);
extern void MakeScreen(void);
extern BOOL PrinterSetup(HWND,WORD);
extern LONG SendMessage(HWND,WORD,WORD,LONG);
extern BOOL WinHelp(HWND,LPSTR,WORD,DWORD);
"""
for n,v in constants.items():bridge+=f"#define {n} {v}\n"
c=out/"printman-local.c"
c.write_bytes((bridge+"\n"+body+"\n").encode("latin-1"))
obj=out/"printman-local.o"
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-Wno-int-to-pointer-cast","-c",str(c),"-o",str(obj)],check=True)
print("original function sha256",hashlib.sha256(body.encode("latin-1")).hexdigest())
print("object sha256",hashlib.sha256(obj.read_bytes()).hexdigest())
