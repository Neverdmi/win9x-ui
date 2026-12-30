"""Prepare a private, optional native build from a local authorized source tree.

No downloaded source is bundled or copied into the public repository. The
selected C bodies are copied verbatim; only a generated host ABI preamble
is added. The resulting C and ELF object remain in PRIVATE_BUILD.
"""
import hashlib
import pathlib
import re
import subprocess
import sys

def extract(path, name):
    data = path.read_bytes()
    pattern = rb"(?m)^[^\r\n/*]+[\t ]+" + name.encode("ascii") + rb"\("
    m = re.search(pattern, data)
    if m is None:
        raise RuntimeError("function not found: " + name)
    start = m.start()
    begin = data.index(b"{", m.end())
    if name == "FindMnemChar":
        end = re.search(rb"(?m)^}\r?$", data[begin:])
        if not end:
            raise RuntimeError("no top-level end: " + name)
        body = data[start:begin+end.start()+1]
        print(name + " function_sha256=" + hashlib.sha256(body).hexdigest())
        return body
    # Scan braces while ignoring comments and quoted literals. The selected
    # source bodies are expected to have balanced braces in each branch.
    i, depth = begin, 0
    state = None
    while i < len(data):
        pair = data[i:i+2]
        c = data[i:i+1]
        if state == b"/*":
            if pair == b"*/":
                state = None
                i += 2
                continue
        elif state == b"//":
            if c == b"\n":
                state = None
        elif state in (b"'", b'"'):
            if c == b"\\":
                i += 2
                continue
            if c == state:
                state = None
        elif pair in (b"/*", b"//"):
            state = pair
            i += 2
            continue
        elif c in (b"'", b'"'):
            state = c
        elif c == b"{":
            depth += 1
        elif c == b"}":
            depth -= 1
            if depth == 0:
                body = data[start:i+1]
                print(name + " function_sha256=" + hashlib.sha256(body).hexdigest())
                return body
        i += 1
    raise RuntimeError("unbalanced function: " + name)

def define(path, name):
    text = path.read_text(encoding="latin-1")
    m = re.search(r"(?m)^#define[ \t]+" + re.escape(name) + r"[ \t]+(0x[0-9a-fA-F]+|'[^']')", text)
    if not m:
        raise RuntimeError("definition not found: " + name)
    return "#define " + name + " " + m.group(1) + "\n"

def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: prepare-win16.py CORE_SOURCE PRIVATE_BUILD")
    source = pathlib.Path(sys.argv[1]).resolve()
    repo = pathlib.Path(__file__).resolve().parents[1]
    out = pathlib.Path(sys.argv[2]).resolve()
    if out == repo or repo in out.parents or out == source or source in out.parents:
        raise SystemExit("private build must be outside repository and source tree")
    out.mkdir(parents=True, exist_ok=True)
    user_h = source / "user" / "USER.H"
    # Host ABI declarations only. DBCS branches remain in original body
    # but are not compiled in this ASCII configuration.
    head = """#include <stdint.h>
#define FAR
#define NEAR
#define PASCAL
#define API
#define REGISTER register
#define NULL 0
#define TRUE 1
#define FALSE 0
typedef uint16_t HWND;
typedef uint16_t HDC;
typedef uint16_t HPEN;
typedef uint16_t HANDLE;
typedef int32_t LONG;
typedef uint32_t DWORD;
typedef uint8_t BYTE;
typedef int BOOL;
typedef char *LPSTR;
extern LPSTR win16_host_ansi_lower(LPSTR);
extern HWND win16_host_next_child(HWND, HWND);
extern HWND win16_host_prev_child(HWND, HWND);
extern HWND win16_host_first_level_child(HWND, HWND);
extern int win16_host_test_wf(HWND, uint16_t);
#define AnsiLower win16_host_ansi_lower
#define NextChild win16_host_next_child
#define PrevChild win16_host_prev_child
#define GetFirstLevelChild win16_host_first_level_child
#define TestWF win16_host_test_wf
"""
    for name in ("WFVISIBLE", "WFDISABLED", "WFGROUP", "WFTABSTOP", "CH_PREFIX"):
        head += define(user_h, name)
    # Minimal, touched-field layout bridge; not the original GDI heap structures.
    head += """
typedef struct { HANDLE hLBrush; } DCTYPE;
typedef struct { DWORD lbColor; } BRUSH_OVERHEAD;
typedef struct { BRUSH_OVERHEAD ilBrushOverhead; } ILBRUSHBLK;
#define LS_SOLID 0
extern void *win16_host_lmh_to_p(HANDLE);
extern HPEN win16_host_create_pen(short,short,DWORD);
extern HANDLE win16_host_select_object(HDC,HANDLE);
extern BOOL win16_host_delete_object(HANDLE);
#define LMHtoP win16_host_lmh_to_p
#define CreatePen win16_host_create_pen
#define SelectObject win16_host_select_object
#define DeleteObject win16_host_delete_object
"""
    verify = (source / "gdi" / "GDIPEN.INC").read_text(encoding="latin-1")
    if not re.search(r"(?m)^LS_SOLID\s+equ\s+0\b", verify):
        raise RuntimeError("unsupported pen style constants")
    blocks = [extract(source/"user"/"DMMNEM.C", "FindMnemChar")]
    blocks += [extract(source/"user"/"DMGROUP.C", name) for name in
        ("UT_PrevGroupItem","UT_NextGroupItem","IGetNextDlgTabItem","IGetNextDlgGroupItem")]
    blocks += [extract(source/"gdi"/"GDISIM.C", "GetVectorPen")]
    generated = out / "win16-original.c"
    obj = out / "win16-original.o"
    generated.write_bytes(head.encode("ascii") + b"\n\n".join(blocks) + b"\n")
    subprocess.run(["gcc", "-std=gnu89", "-ffreestanding", "-fno-stack-protector", "-fPIC",
                    "-O2", "-fno-strict-aliasing", "-Wno-int-to-pointer-cast",
                    "-Wno-pointer-to-int-cast", "-c", str(generated), "-o",str(obj)],check=True)
    print("object_sha256=" + hashlib.sha256(obj.read_bytes()).hexdigest())
    print("WIN16_LOCAL_OBJECT_OK", obj)

if __name__=="__main__":
    main()
