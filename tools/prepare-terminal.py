#!/usr/bin/env python3
"""Compile unchanged local Terminal parser/display primitives."""
import sys,pathlib,re,hashlib,subprocess
if len(sys.argv)!=3:raise SystemExit("usage: prepare-terminal.py TERMINAL_SOURCE PRIVATE_BUILD")
src=pathlib.Path(sys.argv[1]).resolve();out=pathlib.Path(sys.argv[2]).resolve()
repo=pathlib.Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents:raise SystemExit("private build required")
out.mkdir(parents=True,exist_ok=True)
text=(src/"MODEMINP.C").read_bytes().decode("latin-1")
names="putChar pCursHome pCursRelative pCR pBackSpace pTab pSetTab pClearTab pClearAllTabs pSaveCursorPos pRestoreCursorPos pNullState pEscSequence getParms pAnsi pAnsiState ansiArgument ansiDelimiter ansiHeathPrivate ansiDecPrivate aCursor aCursUp aCursDn aCursRt aCursLt aClearTabs aVideo pClrBol pClrBop pClrEol pClrEop aClrEol aClrEop".split()
def func(name):
    start=re.search(r"(?m)^proc +"+name+r"\s*\(",text).start() if name!="pClrScr" else text.index("VOID NEAR pClrScr()")
    first=text.index("{",start);depth=0
    for token in re.finditer(r'/\*.*?\*/|//[^\r\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]',text[first:],re.S):
        if token.group()=="{":depth+=1
        elif token.group()=="}":
            depth-=1
            if depth==0:return text[start:first+token.end()]
    raise ValueError(name)
names+=["pClrScr"]
body="\n\n".join(func(n) for n in names)
table=re.search(r"(?ms)^procPtr\s+ansiParseTable\[\]\s*=\s*\{.*?\};",(src/"DCDATA.H").read_bytes().decode("latin-1")).group(0)
bridge=r"""
#include <stdint.h>
#define proc void
#define VOID void
#define NEAR
#define FAR
#define NULL 0
#define TRUE 1
#define FALSE 0
#define repeat do
#define until(cond) while(!(cond))
typedef uint8_t BYTE,*LPBYTE;
typedef int32_t BOOL;
typedef void (*procPtr)(void);
#define ADIRTY 0x40
#define ABOLD 1
#define AUNDERLINE 8
#define ABLINK 4
#define AREVERSE 2
#define AGRAPHICS 0x20
#define LNORMAL 0
#define LATTRIB 132
#define LFLAGS 133
#define LCLEAR 2
#define LDIRTY 1
#define ATTRROWLEN 134
#define TF_DIM 0x2000
#define SP 32
#define ITMDELTA 19
#define MAXANSIARGS 10
#define getArg ((argNdx < argCount) ? argList[argNdx++] : 0)
typedef struct {uint16_t hText;} HostText;
typedef struct {uint32_t flags;} HostTerm;
typedef struct {int emulate;} HostParams;
extern HostText hTE;
extern HostTerm termData;
extern HostParams trmParams;
extern int curLin,curCol,saveLin,saveCol,maxChars,maxScreenLine,savTopLine,scrRgnBeg,scrRgnEnd;
extern int statusLine,originMode,protectMode,chInsMode,termDirty,decPrivate,heathPrivate;
extern int argNdx,argCount,ansiArg,argList[11],p1,p2;
extern BYTE curAttrib,chAscii,ch;
extern BYTE attrib[25][134],line25[82],tabs[132];
extern procPtr termState,pEscTable[128],aEscTable[128];
extern LPBYTE GlobalLock(uint16_t);
extern void GlobalUnlock(uint16_t);
extern void blockMove(LPBYTE,LPBYTE,int);
extern void termCleanUp(void);
extern void clrChars(int,int,int);
extern void clrLines(int,int);
extern void getUnprot(int,int,int*,int*);
"""
for name in names:
    if name=="putChar": bridge+="\nvoid putChar(BYTE);\n"
    elif name=="pCursRelative":bridge+="\nvoid pCursRelative(int,int);\n"
    else: bridge+=f"\nvoid {name}(void);\n"
# K&R byte parameter promotes to int in a non-prototype definition.
bridge=bridge.replace("void putChar(BYTE);","void putChar();")
c=out/"terminal-local.c";obj=out/"terminal-local.o"
c.write_bytes((bridge+table+"\n"+body+"\n").encode("latin-1"))
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-c",str(c),"-o",str(obj)],check=True)
print("original function SHA256",hashlib.sha256(body.encode("latin-1")).hexdigest())
print("original ANSI table SHA256",hashlib.sha256(table.encode("latin-1")).hexdigest())
print("object SHA256",hashlib.sha256(obj.read_bytes()).hexdigest())
