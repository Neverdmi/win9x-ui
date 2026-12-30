"""Prepare exact local Calculator functions and original key-table data privately."""
import sys,re,hashlib,subprocess
from pathlib import Path
if len(sys.argv)!=3: raise SystemExit("usage: prepare-accessory-calc.py SOURCE PRIVATE_BUILD")
source,target=(Path(x).resolve() for x in sys.argv[1:])
repo=Path(__file__).resolve().parents[1]
if target==repo or repo in target.parents or target==source or source in target.parents: raise SystemExit("build outside repository and source")
target.mkdir(parents=True,exist_ok=True)
def extract(file,name):
    text=(source/file).read_bytes().decode("latin-1")
    m=re.search(r"(?m)^(?:void|double|short) (?:NEAR|FAR PASCAL) "+name+r"\s*\([^)]*\)\s*(?:WORD\s+wParam;\s*)?\{",text)
    if not m: raise ValueError("missing "+name)
    at=text.index("{",m.start());d=0
    for i in range(at,len(text)):
        if text[i]=="{":d+=1
        if text[i]=="}":
            d-=1
            if d==0:
                result=text[m.start():i+1]
                print(file,name,hashlib.sha256(result.encode("latin-1")).hexdigest())
                return result
    raise ValueError("unclosed function")
names="""TOPLONG CSTRINGS IDS_FIRSTKEY IDS_MODES IDS_ERRORS NUMKEYS IDM_COPY IDM_PASTE IDM_ABOUT IDM_SC IDM_SSC IDM_SEARCH IDM_USEHELP IDM_INDEX RSHF SIGN CLEAR CENTR BACK STAT PNT AND OR XOR LSHF DIV MUL ADD SUB MOD PWR CHOP COM SIN COS TAN LN LOG SQR CUB FAC REC DMS PERCENT FE PI EQU MCLEAR RECALL STORE MPLUS EXP AVE SUM DEV DATA BIN OCT DEC HEX INV HYP DEG RAD GRAD MEMTEXT PARTEXT DISPLAY SCERR_DIVIDEZERO SCERR_DOMAIN SCERR_UNDEFINED SCERR_OVERFLOW SCERR_UNDERFLOW PI_VAL MATHE ROW0 TOPROW SROW0 STOPROW HIGH1 SEP BORDER YV CONV isxu xwParam""".split()
header=(source/"SCICALC.H").read_bytes().decode("latin-1")
defs=[]
for name in names:
    m=re.search(r"(?m)^#define\s+"+name+r"(?=\s|\()[^\r\n]*",header)
    if not m: raise ValueError("missing definition "+name)
    defs.append(m.group())
prefix=r"""
#include <stdint.h>
#include <stddef.h>
#define FAR
#define NEAR
#define PASCAL
#define TRUE 1
#define FALSE 0
typedef int32_t BOOL,HWND;
typedef uint16_t WORD;
typedef uint8_t BYTE;
typedef uint32_t DWORD;
extern HWND hgWnd,hStatBox;
extern double fpNum,fpLastNum,fpParNum[25],fpPrecNum[25],fpMem,fpTrigType[3];
extern short nCalc,nRadix,nDecNum,nTempCom,nParNum,nPrecNum,nOpCode,nTrig,nOp[25],nPrecOp[25],nLastChar,nDecMode,nHexMode,nNumZeros;
extern BOOL bHyp,bInv,bError,bDecp,bFE;
extern char szBlank[6],szfpNum[50],szDec[5];
extern DWORD dwChop;
extern char *rgpsz[78];
extern short nLastCom,nPendingError;
extern short xLen,xBordAdd,tmy,tmw,yTr[2],yRo[2],nRow[2],nK[2];
typedef struct {
 unsigned int type:2;
 unsigned int tc:3;
 unsigned int kc:3;
 unsigned int id:8;
} KEY;
extern double fabs(double),pow(double,double),log(double),log10(double),fmod(double,double),modf(double,double*);
extern double sin(double),cos(double),tan(double),asin(double),acos(double),atan(double),sinh(double),cosh(double),tanh(double),sqrt(double);
extern void SetBox(WORD,BOOL),DisplayNum(void),SetRadix(WORD),MenuFunctions(WORD),StatFunctions(WORD),EnableToggles(BOOL),SetStat(BOOL);
extern BOOL ShowExponent(short),MessageBeep(int),SetDlgItemText(HWND,int,const char*);
extern HWND SetFocus(HWND);
extern BOOL CheckRadioButton(HWND,int,int,int);
extern char *lstrcpy(char*,const char*),*lstrcat(char*,const char*),*itoa(int,char*,int);
extern int lstrlen(const char*);
void ProcessCommands(WORD);
double DoOperation(short,double);
void SciCalcFunctions(WORD);
void DisplayError(short);
short GetKey(WORD,WORD);
"""
main=(source/"SCIMAIN.C").read_bytes().decode("latin-1")
m=re.search(r"(?m)^KEY\s+keys\[NUMKEYS\]\s*=\{[^}]*\};",main)
if not m:raise ValueError("missing key table")
table=m.group()
colors=re.search(r"(?m)^DWORD\s+color\[8\]\s*=\{[^}]*\};",main)
if not colors:raise ValueError("missing color table")
table+="\n#define RGB(r,g,b) ((DWORD)((r)|((g)<<8)|((b)<<16)))\n"+colors.group()
print("SCIMAIN.C key table",hashlib.sha256(table.encode("latin-1")).hexdigest())
body="\n\n".join(extract(*p) for p in [("SCICOMM.C","ProcessCommands"),("SCIOPER.C","DoOperation"),("SCIFUNC.C","SciCalcFunctions"),("SCIFUNC.C","DisplayError"),("SCIKEYS.C","GetKey")])
bridge=r"""
DWORD calc_color(int i) { return i>=0 && i<8 ? color[i] : 0; }
short nLastCom;
short nPendingError;
int32_t calc_key_index(unsigned id) {
  int i;
  for(i=0;i<NUMKEYS;i++)
    if(keys[i].id==id && keys[i].type!=nCalc) return i;
  return -1;
}
int32_t calc_key_color(int i) {return i>=0 && i<NUMKEYS ? keys[i].tc : -1;}
void calc_layout(int mode,int width,int font_height) {
  int cols=mode?6:11;
  nCalc=mode; xLen=width; tmy=font_height;
  tmw=(width-2*BORDER-(cols-1)*SEP)/cols;
  xBordAdd=(width-(tmw*cols+(cols-1)*SEP+2*BORDER))/2;
  yTr[0]=TOPROW; yTr[1]=STOPROW;
  yRo[0]=ROW0; yRo[1]=SROW0;
  nRow[0]=5;nRow[1]=4;
  nK[0]=58;nK[1]=27;
}
"""
c=target/"calc-local.c";c.write_bytes((prefix+"\n".join(defs)+"\n"+table+"\n"+body+"\n"+bridge).encode("latin-1"))
obj=target/"calc-local.o"
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-c",str(c),"-o",str(obj)],check=True)
print("calc-local.o",hashlib.sha256(obj.read_bytes()).hexdigest())
