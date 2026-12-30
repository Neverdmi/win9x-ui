from pathlib import Path
import re, hashlib, subprocess, sys
if len(sys.argv) != 3:
    raise SystemExit("usage: prepare-chooser.py SOURCE PRIVATE_BUILD")
source=Path(sys.argv[1]).resolve()
out=Path(sys.argv[2]).resolve()
repo=Path(__file__).resolve().parents[1]
if out == repo or repo in out.parents:
    raise SystemExit("build outside the repository")
out.mkdir(parents=True, exist_ok=True)
src=(source/'PMDLGS.C').read_bytes()
text=src.decode('latin-1')
start=text.index('LONG FAR PASCAL ChooserDlgProc(')
first=text.index('{',start)
depth=0
end=None
for i in range(first,len(text)):
    if text[i]=='{': depth+=1
    elif text[i]=='}':
        depth-=1
        if depth==0:
            end=i+1;break
assert end
body=text[start:end]
assert body.count('ChooserDlgProc')==1
defs={}
for name in ['PROGMAN.H','PMDLG.H']:
    for n,v in re.findall(r'(?m)^\s*#define\s+(\w+)\s+(\d+)\b', (source/name).read_text(encoding='latin-1')):
        defs[n]=int(v)
needed=['TYPE_GROUP','TYPE_ITEM','IDD_GROUP','IDD_ITEM','IDD_HELP']
assert all(n in defs for n in needed)
header='''
typedef __UINT16_TYPE__ HWND;
typedef __UINT16_TYPE__ WORD;
typedef __INT32_TYPE__ LONG;
#define FAR
#define PASCAL
#define TRUE 1
#define FALSE 0
#define WM_INITDIALOG 0x0110
#define WM_COMMAND 0x0111
#define IDOK 1
#define IDCANCEL 2
extern WORD wNewSelection, wHelpMessage, wEditLevel;
extern void *pCurrentGroup;
extern WORD SelectionType(void);
extern int GroupCheck(void *);
extern int EnableWindow(HWND,int);
extern HWND GetDlgItem(HWND,WORD);
extern int CheckRadioButton(HWND,WORD,WORD,WORD);
extern int IsWindowEnabled(HWND);
extern int EndDialog(HWND,int);
extern void PMHelp(HWND);
'''+'\n'.join(f'#define {n} {defs[n]}' for n in needed)+'\n'
# The Win16 callback must keep lParam in its ABI even though it is unused.
local_body = body.replace('{', '{\n    (void)lParam;', 1)
out.joinpath('chooser-local.c').write_text(header+local_body+'\n',encoding='latin-1')
subprocess.run(['gcc','-std=gnu89','-Wall','-Wextra','-ffreestanding','-fno-stack-protector','-fPIC','-O2','-c',str(out/'chooser-local.c'),'-o',str(out/'chooser-local.o')],check=True)
print('source sha256',hashlib.sha256(src).hexdigest())
print('exact function sha256',hashlib.sha256(body.encode('latin-1')).hexdigest())
print('compiled object sha256',hashlib.sha256((out/'chooser-local.o').read_bytes()).hexdigest())
