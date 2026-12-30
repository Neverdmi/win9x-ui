"""Extract exact original Klondike routines and compile a private host ABI shim."""
import sys,re,subprocess,hashlib
from pathlib import Path
if len(sys.argv)!=3:raise SystemExit("usage: prepare-solitaire.py SOL_SOURCE PRIVATE_BUILD")
source,target=(Path(x).resolve() for x in sys.argv[1:])
repo=Path(__file__).resolve().parents[1]
if target==repo or repo in target.parents or target==source or source in target.parents:raise SystemExit("build outside source and repository")
target.mkdir(parents=True,exist_ok=True)
def extract(file,name):
 text=(source/file).read_bytes().decode("latin-1")
 m=re.search(r"(?m)^(?:BOOL|int|void) "+name+r"\s*\([^)]*\)\s*\{",text)
 if not m:raise ValueError("missing "+name)
 at=text.index("{",m.start());d=0
 for i in range(at,len(text)):
  if text[i]=="{":d+=1
  if text[i]=="}":
   d-=1
   if d==0:
    p=text[m.start():i+1];print(file,name,hashlib.sha256(p.encode("latin-1")).hexdigest());return p
 raise ValueError("unclosed "+name)
names="""fTrue fFalse icrdNil icrdEmpty icrdToEnd ccrdToEnd icrdEnd bitFZip icrdMask icrdDeckMax icrdFoundMax icolNil suClub suDiamond suHeart suSpade raAce raKing SuFromCd RaFromCd msgcInit msgcClearCol msgcNumCards msgcHit msgcSel msgcEndSel msgcFlip msgcInvert msgcRemove msgcInsert msgcMove msgcRender msgcComputeCrdPos msgcShuffle msgcZip msggInit msggMouseDown msggSaveUndo msggKillUndo msggScore msggChangeScore idsNil ideScoreVegas smdVegas icolDeck icolDiscard icolFoundFirst ccolFound icolTabFirst ccolTab csKlondDeal FSelOfGm""".split()
header=(source/"SOL.H").read_bytes().decode("latin-1")
defs=[]
for name in names:
 m=re.search(r"(?m)^#define\s+"+name+r"(?=\s|\()[^\r\n]*",header)
 if not m:raise ValueError("missing define "+name)
 defs.append(m.group())
spec=[("KLOND.C",n)for n in ("FTabValidMove","FFoundValidMove","DeckInit","DeckHit","KlondDeal","KlondMouseDown","KlondIsWinner")]+[("COL.C",n)for n in ("DefRemove","DefInsert","DefMove","DefSel","DefEndSel","DefFlip","DefInvert","DefShuffle")]+[("UTIL.C",n)for n in ("FPtInCrd","CrdRcFromPt","SwapCards")]
prefix=r"""
#include <stddef.h>
#include <stdint.h>
#define cdecl
#define TRUE 1
#define Assert(x) do { if(!(x)) abort(); } while(0)
typedef int BOOL,RA,SU,CD,HDC;
typedef struct {int x,y;} PT,POINT;
typedef struct {int dx,dy;} DEL;
typedef struct {int xLeft,yTop,xRight,yBot;} RC,*LPRECT;
typedef struct {unsigned cd:15;unsigned fUp:1;PT pt;} CRD;
typedef struct {int icrdSel,ccrdSel;DEL delHit;} MOVE;
/* Fixed private storage with extra tail capacity for the original bltb. */
typedef struct {RC rc; MOVE *pmove;int icrdMac,icrdMax;CRD rgcrd[104];} COL;
typedef struct {int fDealt,fInput,irep,ccrdDeal,icolSel,icolMac;COL *rgpcol[13];} GM;
extern int rand(void);
extern void srand(unsigned);
extern void abort(void);
extern void *memmove(void*,const void*,size_t);
extern void *memset(void*,int,size_t);
#define bltb(src,dst,len) memmove(dst,src,len)
#define VK_SHIFT 0x10
#define VK_CONTROL 0x11
#define VK_MENU 0x12
static int GetKeyState(int k){return 0;}
static int WMax(int a,int b){return a>b?a:b;}
static int PtInRect(LPRECT r,POINT pt){return pt.x>=r->xLeft&&pt.x<r->xRight&&pt.y>=r->yTop&&pt.y<r->yBot;}
static BOOL FGetHdc(void){return 1;}
static void ReleaseHdc(void){}
static void EraseScreen(void){}
static void OOM(void){abort();}
static void NewKbdColAbs(GM *g,int n){}
static void StatString(int id){}
static int DefGmProc(GM *g,int msg,int a,int b){return 0;}
int smd=0,fKeepScore=0,ccrdDeal=1,fOutlineDrag=0,fDecrementirep=0;
int dxCrd=71,dyCrd=96;
MOVE move;
static COL columns[13],temp;
static GM game;
GM *pgmCur=&game;
static PT *active_point;
static COL *PcolCreate(void *cls,int x1,int y1,int x2,int y2,int n);
static void FreeP(void *p);
static int sol_send(COL*,int,int,int);
static int sol_send_gm(GM*,int,int,int);
#define SendColMsg(pcol,msg,a,b) sol_send(pcol,msg,(int)(intptr_t)(a),(int)(intptr_t)(b))
#define SendGmMsg(pgm,msg,a,b) sol_send_gm(pgm,msg,(int)(intptr_t)(a),(int)(intptr_t)(b))
BOOL FTabValidMove(COL*,COL*);
BOOL FFoundValidMove(COL*,COL*);
BOOL DeckInit(COL*);
int DeckHit(COL*,PT*,int);
BOOL KlondDeal(GM*,BOOL);
BOOL KlondMouseDown(GM*,PT*);
BOOL KlondIsWinner(GM*);
BOOL DefRemove(COL*,COL*);
BOOL DefInsert(COL*,COL*,int);
BOOL DefMove(COL*,COL*,int);
BOOL DefSel(COL*,int,int);
BOOL DefEndSel(COL*,BOOL);
BOOL DefFlip(COL*,BOOL);
BOOL DefInvert(COL*);
BOOL DefShuffle(COL*);
void SwapCards(CRD*,CRD*);
BOOL FPtInCrd(CRD*,PT);
void CrdRcFromPt(PT*,RC*);
"""
bridge=r"""
/* Translate the old integer pointer messages back only to known live
 * columns; never dereference arbitrary truncated addresses. */
static int token(COL *p){return (int)(intptr_t)p;}
static COL *lookup(int tok){
 int i;COL *found=NULL;
 for(i=0;i<13;i++) if(token(&columns[i])==tok){if(found)abort();found=&columns[i];}
 if(token(&temp)==tok){if(found)abort();found=&temp;}
 return found;
}
static COL *PcolCreate(void *cls,int x1,int y1,int x2,int y2,int n){
 if(n<0||n>52)return NULL;
 memset(&temp,0,sizeof(temp));temp.icrdMax=n;return &temp;
}
static void FreeP(void *p){Assert(p==&temp);temp.icrdMac=0;}
static int sel_valid(COL *p){return p->pmove&&p->pmove->icrdSel>=0&&p->pmove->ccrdSel>0&&p->pmove->icrdSel+p->pmove->ccrdSel<=p->icrdMac;}
static int sol_send(COL *p,int msg,int a,int b){
 COL *q;
 if(!p)return 0;
 switch(msg){
 case msgcClearCol:p->icrdMac=0;p->pmove=NULL;return 1;
 case msgcInit:return DeckInit(p);
 case msgcShuffle:return DefShuffle(p);
 case msgcComputeCrdPos:case msgcRender:case msgcZip:return 1;
 case msgcNumCards:return p->icrdMac;
 case msgcHit:if(active_point&&(int)(intptr_t)active_point==a)return DeckHit(p,active_point,b);return icrdNil;
 case msgcSel:if(a!=icrdEnd&&(a<0||a>=p->icrdMac|| (b!=ccrdToEnd&&(b<=0||a+b>p->icrdMac))))return icrdNil;return DefSel(p,a,b);
 case msgcEndSel:return DefEndSel(p,a);
 case msgcFlip:return sel_valid(p)?DefFlip(p,a):0;
 case msgcInvert:return sel_valid(p)?DefInvert(p):0;
 case msgcRemove:q=lookup(a);return q&&sel_valid(p)&&p->pmove->icrdSel+p->pmove->ccrdSel==p->icrdMac?DefRemove(p,q):0;
 case msgcInsert:q=lookup(a);return q&&b==icrdToEnd&&p->icrdMac+q->icrdMac<=p->icrdMax?DefInsert(p,q,b):0;
 case msgcMove:q=lookup(a);return q&&q!=p&&sel_valid(q)&&q->pmove->icrdSel+q->pmove->ccrdSel==q->icrdMac&&p->icrdMac+q->pmove->ccrdSel<=p->icrdMax&&b==icrdToEnd?DefMove(p,q,b):0;
 default:return 0;
 }
}
static int sol_send_gm(GM *p,int msg,int a,int b){
 switch(msg){
 case msggInit:p->irep=0;p->icolSel=icolNil;p->fInput=0;return 1;
 case msggKillUndo:case msggSaveUndo:case msggScore:case msggChangeScore:return 1;
 default:return 0;
 }
}
int sol_start(unsigned seed,int deal){
 int i;srand(seed);memset(columns,0,sizeof(columns));memset(&game,0,sizeof(game));memset(&move,0,sizeof(move));
 for(i=0;i<13;i++){
  columns[i].icrdMax=i>=icolFoundFirst&&i<icolFoundFirst+ccolFound?13:52;
  game.rgpcol[i]=&columns[i];
 }
 game.icolMac=13;game.icolSel=icolNil;game.ccrdDeal=ccrdDeal=deal==3?3:1;
 return KlondDeal(&game,1);
}
int sol_count(int col){return col>=0&&col<13?columns[col].icrdMac:-1;}
int sol_card(int col,int i){return col>=0&&col<13&&i>=0&&i<columns[col].icrdMac?(int)columns[col].rgcrd[i].cd|((int)columns[col].rgcrd[i].fUp<<8):-1;}
int sol_stock(void){
 PT pt={1,1};active_point=&pt;
 int n=KlondMouseDown(&game,&pt);
 active_point=NULL;return n;
}
int sol_flip(int col){
 if(col<icolTabFirst||col>=13||columns[col].icrdMac==0)return 0;
 COL *p=&columns[col];int last=p->icrdMac-1;
 if(p->rgcrd[last].fUp)return 0;
 DefSel(p,icrdEnd,0);DefFlip(p,1);DefEndSel(p,0);return 1;
}
int sol_move(int src,int i,int dst){
 if(src<=icolDeck||src>=13||dst<icolFoundFirst||dst>=13||src==dst)return 0;
 COL *a=&columns[src],*b=&columns[dst];
 if(i<0||i>=a->icrdMac)return 0;
 if(src<icolTabFirst&&i!=a->icrdMac-1)return 0;
 int j,n=a->icrdMac-i;
 for(j=i;j<a->icrdMac;j++)if(!a->rgcrd[j].fUp)return 0;
 if(b->icrdMac+n>b->icrdMax)return 0;
 DefSel(a,i,ccrdToEnd);
 int valid=dst<icolTabFirst?FFoundValidMove(b,a):FTabValidMove(b,a);
 if(!valid){DefEndSel(a,0);return 0;}
 return DefMove(b,a,icrdToEnd);
}
int sol_won(void){return KlondIsWinner(&game);}
int sol_repeats(void){return game.irep;}
/* Deterministic legal terminal-position fixture, only used by --proof. */
void sol_fixture_winnable(void){
 int i,s,r;
 for(i=0;i<13;i++){columns[i].icrdMac=0;columns[i].pmove=NULL;}
 for(s=0;s<4;s++){
  COL *f=&columns[icolFoundFirst+s];f->icrdMac=12;
  for(r=0;r<12;r++){f->rgcrd[r].cd=(r<<2)|s;f->rgcrd[r].fUp=1;}
  COL *t=&columns[icolTabFirst+s];t->icrdMac=1;t->rgcrd[0].cd=(12<<2)|s;t->rgcrd[0].fUp=1;
 }
}
"""
bridge+=r"""
void sol_fixture_tableau(void){
 sol_fixture_winnable();
 COL *f=&columns[icolFoundFirst+1],*t=&columns[icolTabFirst+4];
 t->icrdMac=1;t->rgcrd[0]=f->rgcrd[--f->icrdMac];
}
"""
body="\n\n".join(extract(*x)for x in spec)
c=target/"solitaire-local.c";c.write_bytes((prefix+"\n".join(defs)+"\n"+body+"\n"+bridge).encode("latin-1"))
obj=target/"solitaire-local.o"
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-Wno-pointer-to-int-cast","-c",str(c),"-o",str(obj)],check=True)
print("solitaire-local.o",hashlib.sha256(obj.read_bytes()).hexdigest())
