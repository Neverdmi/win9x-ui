#!/usr/bin/env python3
"""Compile selected exact original Windows Write search routines locally."""
import hashlib
from pathlib import Path
import re
import subprocess
import sys
if len(sys.argv)!=3: raise SystemExit("usage: prepare-write.py SOURCE PRIVATE_BUILD")
src=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve()
repo=Path(__file__).resolve().parents[1]
if out==repo or repo in out.parents or out==src or src in out.parents:
    raise SystemExit("output must be private and outside source and repository")
out.mkdir(parents=True,exist_ok=True)
search=(src/"SEARCH.C").read_bytes().decode("latin1")
util=(src/"UTIL.C").read_bytes().decode("latin1")
ch=(src/"CH.H").read_bytes().decode("latin1")
def exact(text,start,end):
    a=text.index(start);b=text.index(end,a)
    return text[a:b].rstrip()
funcs=[
 exact(search,"typeCP NEAR CpSearchSz(cpFirst, cpMacSearch, sz)","/* set up in hszFlatSearch"),
 exact(search,"NEAR SetSpecialMatch()","/* Sets the global fParaReplace"),
 exact(search,"NEAR FSetParaReplace(cch)","NEAR WCaseCp(cp,dcp)"),
 exact(search,"BOOL (NEAR FChMatch(ch, pichPat, fFwd))","/* I N S E R T  P A P S  F O R  R E P L A C E */"),
 exact(util,"int\r\nChLower(ch)" if "int\r\nChLower(ch)" in util else "int\nChLower(ch)","/* end of  C h L o w e r  */"),
]
needed="chTab chEol chNewLine chSect chReturn chNRHFile chSpace chHyphen chNBH chNBSFile chPrefixMatch chMatchAny chMatchWhite chMatchTab chMatchEol chMatchNewLine chMatchSect chMatchNBSFile chMatchNRHFile".split()
defines=[]
for name in needed:
    m=re.search(r"(?m)^#define[ \t]+"+name+r"[ \t]+([^\r\n]+)",ch)
    if not m:raise SystemExit("missing source constant "+name)
    defines.append("#define "+name+" "+m.group(1).split("/*")[0].strip())
header=r'''
typedef __INT32_TYPE__ int32_t;
#define assert(x) ((x)?(void)0:__builtin_trap())
typedef unsigned char CHAR;
typedef int BOOL;
typedef int32_t typeCP;
#define NEAR
#define NOLA
#define CRLF
#define true 1
#define false 0
#define TRUE 1
#define FALSE 0
#define cpNil ((typeCP)-1)
#define fcmChars 1
#define fcmNoExpand 4
#define Assert(x) assert(x)
#define isupper(ch) (((ch)>='A'&&(ch)<='Z')||((ch)>=0xc0&&(ch)<=0xd6)||((ch)>=0xd8&&(ch)<=0xde))
#define CpSearchSz write_original_CpSearchSz
#define FChMatch write_original_FChMatch
#define ChLower write_original_ChLower
#define SetSpecialMatch write_original_SetSpecialMatch
int docCur=1;
BOOL fMatchedWhite, fSpecialMatch, fSearchCase, fParaReplace;
CHAR (**hszRealReplace)[];
static void bltbyte(const CHAR *s,CHAR *d,int n){if(n<0||n>260)return; if(d<s){int i;for(i=0;i<n;i++)d[i]=s[i];}else{while(n>0){--n;d[n]=s[n];}}}
#define CwFromCch(n) (((n)+1)/2)
static void *HAllocate(int words){(void)words;return (void*)0;}
#define FNoHeap(h) ((h)==0)
#define FreeH(h) ((void)(h))
CHAR *szSearch;
CHAR (**hszSearch)[];
typeCP vcpFetch,cpMatchLim;
int vccpFetch;
CHAR *vpchFetch;
static const CHAR *host_doc;
static int32_t host_len;
static void FetchCp(int doc,typeCP cp,int off,int mode){
    (void)doc;(void)off;(void)mode;
    assert(cp>=0&&cp<=host_len);
    vcpFetch=cp;vccpFetch=host_len-cp;vpchFetch=(CHAR*)host_doc+cp;
}
typeCP CpSearchSz(typeCP,typeCP,CHAR*);
BOOL FChMatch(int,int*,BOOL);
int ChLower(int);
int SetSpecialMatch(void);
int FSetParaReplace(int);
'''
# K&R unsigned-char parameter is promoted at the ABI boundary; do not add
# an incompatible modern prototype for the exact original ChLower body.
header=header.replace("int ChLower(int);","int ChLower();")
wrapper=r'''
int write_replace(const CHAR *query,int32_t qlen,CHAR *out,int32_t capacity){
    CHAR pat[260]={0};CHAR (*handle)[]=(CHAR (*)[])pat;int i,n;
    if(!query||!out||qlen<0||qlen>128||capacity<260)return -1;
    for(i=0;i<qlen;i++){if(query[i]<32||query[i]>126)return -1;pat[i]=query[i];}
    hszRealReplace=&handle;if(!FSetParaReplace(qlen+1)){hszRealReplace=0;return -1;}hszRealReplace=0;
    for(n=0;n<260&&pat[n];n++){out[n]=pat[n];} return n<260?n:-1;
}
int write_search(const CHAR* doc,int32_t len,int32_t start,const CHAR* query,int32_t qlen,int match_case,
                 int32_t* first,int32_t* limit){
    CHAR pat[132]; CHAR (*handle)[]=(CHAR (*)[])pat;
    int i;typeCP found;
    if(!doc||!query||!first||!limit||len<0||len>65536||start<0||start>len||qlen<1||qlen>128) return -1;
    for(i=0;i<qlen;i++){if(!query[i])return -1;pat[i]=match_case?query[i]:(CHAR)ChLower(query[i]);}
    if(pat[qlen-1]=='^' && (qlen<2 || pat[qlen-2]!='^'))return -1;
    pat[qlen]=pat[qlen+1]=pat[qlen+2]=0;
    host_doc=doc;host_len=len;fSearchCase=match_case!=0;hszSearch=&handle;
    SetSpecialMatch();
    found=CpSearchSz(start,len,pat);hszSearch=0;szSearch=0;host_doc=0;vpchFetch=0;
    if(found==cpNil)return 0;
    if(found<start||cpMatchLim<found||cpMatchLim>len)return -1;
    *first=found;*limit=cpMatchLim;return 1;
}
'''
for f in funcs:print("exact original",hashlib.sha256(f.encode("latin1")).hexdigest())
path=out/"write-local.c";path.write_bytes((header+"\n".join(defines)+"\n"+"\n\n".join(funcs)+"\n"+wrapper).encode("latin1"))
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-fno-stack-protector","-c",str(path),"-o",str(out/"write-local.o")],check=True)
print("private object",hashlib.sha256((out/"write-local.o").read_bytes()).hexdigest())
