#!/usr/bin/env python3
"""Fail if original implementation inputs or the legacy object builder return."""
from pathlib import Path
import re
import subprocess

repo = Path(__file__).resolve().parents[1]
root = repo / 'local-original'
assets = {'.bmp', '.dib', '.ico', '.cur', '.rc', '.dlg', '.rcv', '.ref', '.msg', '.wri'}
headers = 0
files = 0
for file in root.rglob('*'):
    if not file.is_file():
        continue
    rel = file.relative_to(root).as_posix()
    suffix = file.suffix.lower()
    files += 1
    if suffix in assets:
        continue
    if suffix == '.h':
        headers += 1
        content = file.read_text(encoding='ascii').splitlines()
        assert content and content[0] == '/* Resource IDs only. Original numeric data; no implementation code. */', rel
        assert all(re.fullmatch(r'#define [A-Za-z0-9_]+ [0-9]+', row) for row in content[1:]), rel
    elif rel == 'apps/clock/CLOCKDAT.ASM':
        rows = file.read_text(encoding='ascii').splitlines()
        assert rows[0].startswith('; Clock coordinates only') and len(rows) == 61, rel
        assert all(re.fullmatch(r'dw -?[0-9]+, -?[0-9]+', row) for row in rows[1:]), rel
    elif rel == 'drivers/display/4plane/rc_med/CONFIG.ASM':
        rows = file.read_text(encoding='ascii').splitlines()
        assert rows[0].startswith('; Display resource data only') and len(rows) == 23, rel
        assert rows[1].startswith('dw 1 ;cxBorder') and rows[2].startswith('dw 1 ;cyBorder'), rel
        assert rows[3] == ';Default system color values', rel
        assert all(re.fullmatch(r'RGB [0-9]+,[0-9]+,[0-9]+', row) for row in rows[4:]), rel
    elif rel in ('apps/games/winmine/messages/usa/MENU.INC', 'apps/games/winmine/messages/usa/STRINGS.INC'):
        assert len(file.read_bytes()) < 65536, rel  # declared menu/string resource input
    elif rel == 'apps/pbrush/PALETTE.RGB':
        lines = file.read_text(encoding='ascii').splitlines()
        assert len(lines) == 28 and all(len((rgb := row.split())) == 3 and all(v.isdecimal() and 0 <= int(v) <= 255 for v in rgb) for row in lines), rel
    else:
        raise AssertionError(f'unexpected original implementation input: {rel}')
assert files and headers, 'resource directory incomplete'
assert not (repo/'build.rs').exists(), 'legacy build script present'
assert not (repo/'tools/prepare-cargo.py').exists(), 'legacy C-object preparation present'
tracked = subprocess.check_output(['git','-C',str(repo),'ls-files'],text=True).splitlines()
assert not any(Path(f).suffix.lower() in ('.c','.cpp','.obj','.o','.dll','.exe') for f in tracked), 'tracked native code or object file'
# The only imported C ABI calls are standard Linux process, filesystem, and
# terminal services. Any original native import would make this test fail.
imports = {str(p.relative_to(repo).as_posix()) for p in (repo/'src').rglob('*.rs') if re.search(r'extern\s+"C"\s*\{', p.read_text(encoding='utf8'))}
assert imports <= {'src/terminal_pty.rs','src/winfile_fs.rs','src/bin/winui_session/mod.rs'}, imports
print(f'RESOURCE_ONLY_PASS files={files} numeric_id_tables={headers} no_legacy_build=true')
