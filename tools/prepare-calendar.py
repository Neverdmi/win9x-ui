#!/usr/bin/env python3
"""Extract authorized Calendar functions into a local native object (never into Git)."""
from pathlib import Path
import re,sys,hashlib,subprocess
if len(sys.argv)!=3:raise SystemExit("usage: prepare-calendar.py SOURCE PRIVATE_BUILD")
source=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve()
repo=Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents:raise SystemExit("private build must be outside repository")
out.mkdir(parents=True,exist_ok=True)
spec={
"CALMONTH.C":("GetWeekday","CDaysMonth","SetUpMonth","BuildMonthGrid","MapDayToRect","FMapCoToIGrid","DtFromPd3","GetMarkedDays"),
"CALMON2.C":("FMonthPrev","FMonthNext","ShowMonthPrevNext","UpdateMonth","MouseSelectDay","MoveSelCurMonth","MoveSelNewMonth","JumpDate","InvalidateMonth"),
"CAL2.C":("GetD3FromDt","ByteTo2Digs"),
"CALTDD.C":("FSearchTdd",),
"CALMARK.C":("CmdMark",)}
lex=re.compile(r"""//[^\r\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[{}]""",re.S)
def extract(text,name):
    m=re.search(r"(?m)^(?:WORD|int|VOID|BOOL|DT)\s+PASCAL\s+(?:far\s+)?"+name+r"\s*\(",text)
    if not m:raise ValueError("missing original function "+name)
    begin=text.index("{",m.end());depth=0
    for t in lex.finditer(text,begin):
        if t.group()=="{":depth+=1
        elif t.group()=="}":
            depth-=1
            if depth==0:return text[m.start():t.end()]
    raise ValueError(name)
header=r'''
#define PASCAL
#define far
#define FAR
#define TRUE 1
#define FALSE 0
#define NULL ((void*)0)
#define VOID void
#define min(a,b) ((a)<(b)?(a):(b))
#define MONTHJAN 0
#define MONTHFEB 1
#define MONTHDEC 11
#define YEAR1980 0
#define YEAR2099 119
#define TODAY 64
#define CLEARMARKEDBITS 127
#define CBMONTHARRAY 56
#define SB_VERT 1
typedef __UINT16_TYPE__ WORD,DT;
typedef unsigned char BYTE;
typedef int BOOL;
typedef unsigned HDC, HWND;
typedef struct {WORD wMonth,wDay,wYear;} D3;
typedef struct {int left,top,right,bottom;} RECT,*LPRECT;
typedef struct {int x,y;} POINT;
typedef struct {DT dt; int fMarked;} DD;
extern BYTE vrgcDaysMonth[12];
extern D3 vd3Sel,vd3Cur,vd3To;
extern WORD vwWeekdayFirst,vwDaySticky;
extern int vcDaysMonth,vcWeeksMonth,vrgbMonth[56],vrgxcoGrid[8],vrgycoGrid[7];
extern int vcxWnd2B,vcxBorder,vcxVScrollBar,vcxHScrollBar,vcyWnd2BBot,vcyBorder,vcyHScrollBar,vcyWnd2B,vcyWnd2BTop,vmScrollMax,hmScrollMax,vmScrollPos,hmScrollPos,vcddUsed;
extern HWND vhwnd2B,vhwnd2A,vhwnd0;
extern int viMarkSymbol;
extern BOOL vfDayMode,vfDirty;
extern WORD GetWeekday(D3*);
extern int CDaysMonth(D3*);
extern VOID SetUpMonth(void);
extern VOID BuildMonthGrid(void);
extern VOID MapDayToRect(WORD,RECT*);
extern BOOL FMapCoToIGrid(int,int*,int,int*);
extern DT DtFromPd3(D3*);
extern VOID GetMarkedDays(void);
extern BOOL FMonthPrev(void),FMonthNext(void);
extern VOID ShowMonthPrevNext(BOOL),UpdateMonth(void);
extern VOID MouseSelectDay(POINT,BOOL);
extern VOID MoveSelCurMonth(WORD),MoveSelNewMonth(WORD),JumpDate(D3*),InvalidateMonth(void);
extern VOID GetD3FromDt(DT,D3*);
extern VOID ByteTo2Digs(BYTE,char*);
extern BOOL FSearchTdd(DT,int*);
extern VOID CmdMark(void);
extern DD *TddLock(void);
extern VOID TddUnlock(void);
extern BOOL FFetchTargetDate(void);
extern int SetScrollPos(HWND,int,int,BOOL);
extern BOOL InvalidateRect(HWND,LPRECT,BOOL),UpdateWindow(HWND);
extern VOID SetNotesEc(void),DispDate(HDC,D3*),InvertDay(HDC,WORD),PositionCaret(void);
extern HDC CalGetDC(HWND);
extern int ReleaseDC(HWND,HDC);
extern HWND GetFocus(void);
extern VOID CalSetFocus(HWND),DayMode(D3*);
'''
chunks=[]
for file,names in spec.items():
    raw=(source/file).read_bytes()
    print(file,hashlib.sha256(raw).hexdigest())
    text=raw.decode("latin-1")
    for name in names:
        f=extract(text,name).encode("latin-1");chunks.append(f);print(name,hashlib.sha256(f).hexdigest())
c=out/"calendar-local.c";c.write_bytes(header.encode("ascii")+b"\n".join(chunks)+b"\n")
o=out/"calendar-local.o"
subprocess.run(["gcc","-std=gnu89","-ffreestanding","-fPIC","-fno-stack-protector","-O2","-c",str(c),"-o",str(o)],check=True)
print("object",hashlib.sha256(o.read_bytes()).hexdigest())
