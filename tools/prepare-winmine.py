"""Compile the original Minesweeper game core in a private build directory."""
from pathlib import Path
import re,sys,subprocess,hashlib
if len(sys.argv)!=3:raise SystemExit("usage: prepare-winmine.py WINMINE_SOURCE PRIVATE_BUILD")
source,target=(Path(a).resolve() for a in sys.argv[1:])
repo=Path(__file__).resolve().parents[1]
if target==repo or repo in target.parents or target==source or source in target.parents:raise SystemExit("build outside repo and source")
target.mkdir(parents=True,exist_ok=True)
src=(source/"RTNS.C").read_bytes()
# Keep every byte of the original core after its platform-specific include preamble.
m=re.search(br'/\*\*\* Global/Local Variables \*\*\*/',src)
if not m:raise ValueError("missing original body")
body=src[m.start():]
util=(source/"UTIL.C").read_bytes()
rnd=re.search(br'(?m)^int Rnd\(int rndMax\)\s*\{[^}]*\}',util)
if not rnd:raise ValueError("missing original Rnd")
prefix=b"""
#include <stddef.h>
typedef int BOOL;
typedef int HDC;
#define TRUE 1
#define FALSE 0
#define min(a,b) ((a)<(b)?(a):(b))
#define max(a,b) ((a)>(b)?(a):(b))
#include "MAIN.H"
#include "RTNS.H"
#include "GRAFIX.H"
#include "SOUND.H"
#include "PREF.H"
extern int rand(void);
int Rnd(int);
"""
c=target/"winmine-local.c";c.write_bytes(prefix+body+b"\n"+rnd.group()+b"\n")
obj=target/"winmine-local.o"
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-I",str(source),"-c",str(c),"-o",str(obj)],check=True)
print("RTNS.C",hashlib.sha256(src).hexdigest())
print("original core body",hashlib.sha256(body).hexdigest())
print("original Rnd",hashlib.sha256(rnd.group()).hexdigest())
print("object",hashlib.sha256(obj.read_bytes()).hexdigest())
