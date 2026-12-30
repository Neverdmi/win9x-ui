"""Extract and build a local, nonredistributed original Windows Clock renderer."""
import sys, re, hashlib, subprocess
from pathlib import Path
if len(sys.argv) != 3:
    raise SystemExit("usage: prepare-accessory-clock.py CLOCK_SOURCE PRIVATE_BUILD")
source, target = (Path(arg).resolve() for arg in sys.argv[1:])
repo = Path(__file__).resolve().parents[1]
if target == repo or repo in target.parents or target == source or source in target.parents:
    raise SystemExit("build outside the repository and original source tree")
target.mkdir(parents=True, exist_ok=True)
original = (source/"CLOCK.C").read_bytes()
text = original.decode("latin-1")
def function(name):
    start = re.search(r"(?m)^void NEAR PASCAL "+name+r"\([^;]*?\)\s*\{", text)
    if not start: raise ValueError(f"missing {name} definition")
    at = text.index("{", start.start())
    depth = 0
    for i in range(at, len(text)):
        if text[i] == "{": depth += 1
        if text[i] == "}":
            depth -= 1
            if depth == 0:
                result = text[start.start():i+1]
                print(name, hashlib.sha256(result.encode("latin-1")).hexdigest())
                return result
    raise ValueError("unterminated function")
header = r"""
#include <stdint.h>
#define NEAR
#define PASCAL
typedef int32_t HDC, HPEN, HBRUSH, BOOL;
typedef uint32_t DWORD;
typedef struct { int32_t x,y; } POINT, *LPPOINT;
typedef struct { int32_t left,top,right,bottom; } RECT;
typedef struct { int32_t bIconic; } CLOCKDISPSTRUCT;
extern CLOCKDISPSTRUCT ClockDisp;
extern int32_t HorzRes,aspectN,aspectD,clockRadius;
extern RECT clockRect;
extern POINT clockCenter;
extern POINT *lpcirTab;
extern HBRUSH hbrForeground,hbrColorWindow,hbrBlobColor;
extern HPEN hpenBlobHlt;
extern int32_t MulDiv(int32_t,int32_t,int32_t);
extern int32_t InflateRect(RECT*,int32_t,int32_t);
extern int32_t OffsetRect(RECT*,int32_t,int32_t);
extern int32_t FillRect(HDC, const RECT*, HBRUSH);
extern int32_t GetStockObject(int32_t);
extern int32_t SelectObject(HDC,int32_t);
extern int32_t Rectangle(HDC,int32_t,int32_t,int32_t,int32_t);
extern int32_t MoveTo(HDC,int32_t,int32_t);
extern int32_t LineTo(HDC,int32_t,int32_t);
extern int32_t SetROP2(HDC,int32_t);
extern int32_t PatBlt(HDC,int32_t,int32_t,int32_t,int32_t,DWORD);
#define WHITE_BRUSH 0
#define BLACK_PEN 7
#define BLACKNESS 0x00000042u
#define WHITENESS 0x00ff0062u
"""
definitions = (source/"CLOCK.H").read_text(encoding="latin-1")
m = re.search(r"(?m)^#define\s+MAXBLOBWIDTH\s+(\d+)", definitions)
if not m: raise ValueError("missing MAXBLOBWIDTH")
header += "#define MAXBLOBWIDTH "+m.group(1)+"\n"
body = "\n\n".join(function(n) for n in ("DrawFace","DrawHand","DrawFatHand"))
c = target/"clock-local.c"
c.write_bytes((header+body+"\n").encode("latin-1"))
obj = target/"clock-local.o"
subprocess.run(["gcc","-std=gnu89","-O2","-fPIC","-ffreestanding","-fno-stack-protector","-c",str(c),"-o",str(obj)],check=True)
print("CLOCK.C",hashlib.sha256(original).hexdigest())
print("clock-local.o",hashlib.sha256(obj.read_bytes()).hexdigest())
