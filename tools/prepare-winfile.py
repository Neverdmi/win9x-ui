#!/usr/bin/env python3
"""Compile original File Manager routines from a private source tree.
No source body is stored in this repository; no file is downloaded.
"""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAMES = [
    "ATTR_DIR", "ATTR_PARENT", "IDD_NAME", "IDD_TYPE", "IDD_SIZE", "IDD_DATE",
    "IDD_TIME", "IDD_FLAGS", "IDD_HELP", "GWW_VIEW", "CD_VIEW",
    "VIEW_SIZE", "VIEW_DATE", "VIEW_TIME", "VIEW_FLAGS", "VIEW_PLUSES",
]

def extract(path, routine):
    data = path.read_bytes()
    text = data.decode("latin-1")
    # Match an old-style definition, not its prototype.
    matches = list(re.finditer(r"(?m)^(?:int|BOOL) (?:NEAR|FAR) PASCAL " + routine + r"\([^;\n]*\)\s*\{", text))
    if len(matches) != 1:
        raise ValueError(f"expected exactly one definition: {routine}")
    start = matches[0].start()
    first = text.index("{", start)
    depth = 1
    # Track comments and literals while matching braces.
    token = re.compile(r'/\*[\s\S]*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|[{}]')
    for m in token.finditer(text, first + 1):
        if m.group() == "{":
            depth += 1
        elif m.group() == "}":
            depth -= 1
            if depth == 0:
                result = data[start:m.end()]
                print(routine, "SHA256", hashlib.sha256(result).hexdigest())
                return result
    raise ValueError("unterminated function")

def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: prepare-winfile.py /path/to/winfile /path/to/private-build")
    source = Path(sys.argv[1]).resolve(strict=True)
    output = Path(sys.argv[2]).resolve()
    if output == ROOT or ROOT in output.parents or output == source or source in output.parents:
        raise SystemExit("build must be outside both source and repository")
    output.mkdir(parents=True, exist_ok=True)
    vals = {}
    for header in ["WINFILE.H", "WFDLGS.H"]:
        for name, val in re.findall(r"(?m)^#define\s+(\w+)\s+(0[xX][0-9a-fA-F]+|[0-9]+)\b", (source/header).read_text(encoding="latin-1")):
            vals[name] = int(val, 0)
    if any(name not in vals for name in NAMES):
        raise ValueError("required definitions not found")
    fs = re.search(r"(?m)^#define\s+FS_CHANGEDISPLAY\s+\(WM_USER\s*\+\s*(0[xX][0-9a-fA-F]+|\d+)\)", (source/"WINFILE.H").read_text(encoding="latin-1"))
    if not fs:
        raise ValueError("FS_CHANGEDISPLAY expression unavailable")
    fs_changedisplay = 0x400 + int(fs.group(1), 0)
    declarations = r"""
#include <stdint.h>
#include <stddef.h>
#define NEAR
#define FAR
#define PASCAL
#define TRUE 1
#define FALSE 0
typedef int BOOL;
typedef uint16_t WORD;
typedef uint16_t HWND;
typedef int32_t LONG;
#define WM_INITDIALOG 0x0110
#define WM_COMMAND 0x0111
#define WM_MDIGETACTIVE 0x0229
#define IDOK 1
#define IDCANCEL 2
extern HWND hwndMDIClient, hwndSearch;
extern WORD wHelpMessage;
extern LONG SendMessage(HWND, WORD, WORD, LONG);
extern WORD GetWindowWord(HWND, WORD);
extern WORD SetWindowWord(HWND, WORD, WORD);
extern BOOL CheckDlgButton(HWND,WORD,WORD);
extern WORD IsDlgButtonChecked(HWND,WORD);
extern BOOL EndDialog(HWND,BOOL);
extern HWND HasDirWindow(HWND);
extern void WFHelp(HWND);
typedef uint32_t DWORD;
typedef char *LPSTR, *PSTR;
typedef void *HANDLE;
typedef struct { uint32_t Length; uint16_t Time, Date, Attrib; char szName[256]; } Dta, *LPDTASTUFF;
_Static_assert(offsetof(Dta, Time) == 4, "time/date alias alignment");
_Static_assert(offsetof(Dta, szName) == 10 && sizeof(Dta) == 268, "FFI layout");
#define GETDTAPTR(p,i) (&(p)[i])
typedef struct TreeNode { struct TreeNode *pParent; uint8_t nLevels; char szName[256]; } TreeNode, *PNODE;
_Static_assert(offsetof(TreeNode,nLevels) == sizeof(void *), "tree depth FFI");
_Static_assert(offsetof(TreeNode,szName) == sizeof(void *)+1, "tree name FFI");
extern void *GlobalLock(HANDLE);
extern int GlobalUnlock(HANDLE);
extern int lstrcmp(LPSTR, LPSTR);
extern int lstrcmpi(LPSTR, LPSTR);
extern char *AnsiNext(char *);
extern int IsDBCSLeadByte(unsigned char);
static char szStarDotStar[] = "*.*";
"""
    declarations += "\n".join(f"#define {name} {vals[name]}" for name in NAMES) + "\n"
    declarations += f"#define FS_CHANGEDISPLAY {fs_changedisplay}\n"
    compiled = declarations.encode("ascii") + b"\n".join(
        extract(source/file, routine) for file, routine in [
            ("WFDIR.C", "CompareDTA"),
            ("WFDIRSRC.C", "MatchFile"),
            ("TREECTL.C", "ComparePath"),
            ("TREECTL.C", "CompareNodes"),
            ("WFDLGS.C", "OtherDlgProc"),
        ]
    ) + b"\n"
    c = output/"winfile-local.c"
    obj = output/"winfile-local.o"
    c.write_bytes(compiled)
    subprocess.run(["gcc", "-std=gnu11", "-O2", "-ffreestanding", "-fPIC", "-fno-strict-aliasing", "-fno-stack-protector", "-c", str(c), "-o", str(obj)], check=True)
    print(obj, "SHA256", hashlib.sha256(obj.read_bytes()).hexdigest())

if __name__ == "__main__":
    main()
