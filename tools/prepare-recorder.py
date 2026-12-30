#!/usr/bin/env python3
"""Build unchanged local Recorder lifecycle functions; no OS hooks."""
import sys,pathlib,re,hashlib,subprocess
if len(sys.argv)!=3:raise SystemExit("usage: prepare-recorder.py RECORDER_SOURCE PRIVATE_BUILD")
src=pathlib.Path(sys.argv[1]).resolve();out=pathlib.Path(sys.argv[2]).resolve()
repo=pathlib.Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents:raise SystemExit("private build required")
out.mkdir(parents=True,exist_ok=True)
record=(src/"RECORD.C").read_bytes().decode("latin-1")
util=(src/"UTIL.C").read_bytes().decode("latin-1")
def func(text,name):
    start=text.index("void "+name+"(");first=text.index("{",start);depth=0
    for token in re.finditer(r'/\*.*?\*/|//[^\r\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]',text[first:],re.S):
        if token.group()=="{":depth+=1
        elif token.group()=="}":
            depth-=1
            if depth==0:return text[start:first+token.end()]
    raise ValueError(name)
body="\n\n".join([func(record,n) for n in ["RecordStart","RecordStop","PlayStart","PlayStop"]]+[func(util,n) for n in ["AddMacro","FreeMacroList"]])
bridge=r"""
#include <stdint.h>
#include <stddef.h>
#undef NULL
#define NULL 0
typedef uint16_t HWND,HANDLE,WORD;
typedef uint8_t BYTE;
typedef int32_t BOOL;
typedef void (*FARPROC)(void);
#define TRUE 1
#define FALSE 0
#define GMEM_MOVEABLE 2
#define GMEM_NOT_BANKED 0x1000
#define CEVENTALLOC 25
#define FLASHTIMER 500
#define VK_CAPITAL 0x14
#define VK_NUMLOCK 0x90
#define VK_SCROLLLOCK 0x91
#define B_CAPSLOCK 0x100
#define B_NUMLOCK 0x200
#define B_SCRLOCK 0x400
#define B_PLAYTOWINDOW 0x10
#define E_NOMEM 2000
#define E_TOOMANYHOT 2007
#define E_TOONESTED 2011
#define WM_POSTERROR 0x432
#define LB_SETCURSEL 0x407
#define LB_GETCOUNT 0x40b
#define GWL_STYLE (-16)
#define WS_CHILD 0x40000000
#define SW_MINIMIZE 6
typedef struct { unsigned message; WORD paramL,paramH,time; void *u; } RECORDERMSG,*LPRECORDERMSG;
typedef struct { BYTE hotkey;WORD flags,cchCode; } FILEMACRO;
typedef struct macro {struct macro *pmNext;HANDLE hMemCode,hMemDesc;FILEMACRO f;BYTE id;} MACRO,*PMACRO;
extern BOOL bNotBanked,bRecording,bFileChanged,bMinimize;
extern HWND hWndRecorder,hWndList,hWndPrevActive;
extern FARPROC lpfnWndProc;
extern WORD wTimerID;
extern BYTE MouseMode,pbID;
extern PMACRO pmNew,pmFirst;
extern HANDLE GlobalAlloc(WORD,long);
extern void *GlobalLock(HANDLE);
extern BOOL GlobalUnlock(HANDLE);
extern HANDLE GlobalFree(HANDLE);
extern void ErrMsg(HWND,WORD);
extern int GetKeyState(int);
extern void StartRecord(HANDLE,int,WORD);
extern int StopRecord(PMACRO,BOOL);
extern int StartPlayback(HANDLE,BYTE);
extern void StopPlayback(BOOL,BOOL);
extern WORD SetTimer(HWND,WORD,WORD,FARPROC);
extern BOOL KillTimer(HWND,WORD);
extern BOOL FlashWindow(HWND,BOOL);
extern void FreeMacro(PMACRO,BOOL);
extern BOOL PostMessage(HWND,WORD,WORD,long);
extern void lmemcpy(void*,void*,int);
extern void AddMacro(PMACRO);
extern BOOL AddHotKey(BYTE,WORD,BYTE);
extern void LoadMacroList(void);
extern long SendMessage(HWND,WORD,WORD,long);
extern int LoadMacro(PMACRO);
extern HWND GetActiveWindow(void);
extern BOOL IsWindow(HWND);
extern BOOL IsIconic(HWND);
extern long GetWindowLong(HWND,int);
extern HWND SetActiveWindow(HWND);
extern BOOL ShowWindow(HWND,int);
extern void ReleaseCode(PMACRO);
extern void PlayStop(void);
extern BOOL EnableWindow(HWND,BOOL);
extern HWND GetFocus(void);
extern HWND SetFocus(HWND);
"""
c=out/"recorder-local.c";obj=out/"recorder-local.o"
c.write_bytes((bridge+"\n"+body+"\n").encode("latin-1"))
subprocess.run(["gcc","-std=gnu89","-fPIC","-ffreestanding","-fno-stack-protector","-O2","-c",str(c),"-o",str(obj)],check=True)
print("original functions SHA256",hashlib.sha256(body.encode("latin-1")).hexdigest())
print("object SHA256",hashlib.sha256(obj.read_bytes()).hexdigest())
