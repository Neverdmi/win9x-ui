# Application inventory: local Windows 3.1 apps tree


The goal is a native Linux source port of every **user application** in the local
source tree. Windows/DOS setup, installer, system installation tools and build
scripts are intentionally excluded. The common directory provides shared code
rather than a user-facing executable; the readme directory is documentation,
and control's separate main source is under core/shell. The games directory
contains two real programs. Wallpaper files are data, not an original
standalone application; a native read-only picker is included separately.

All listed native components now use Rust implementations, with the visual and data resource tree included for local runtime use. They are checked milestones, not claims of complete Win16 or feature parity. No original implementation source or object is needed.

| Original program | Native component | Current functionality / boundary |
|---|---|---|
| Calculator | accessory-calc | native decimal/scientific dispatcher, arithmetic and key hit testing; not all modes |
| Calendar | accessory-calendar | native date/leap/week logic, month grid, marked days and day notes |
| Cardfile | accessory-cardfile | native card index/search; text-only CRD, no OLE |
| Character Map | charmap-native | 224 original grid cells, Select/Copy and RTF in scratch memory |
| Clipboard Viewer | clipboard-native | classic format menu, selection and text layout; scratch clipboard |
| Clock | accessory-clock | native analog drawing and local time |
| Notepad | accessory-notepad | native loading, search, editing and create-new plain text output |
| Packager | packager-native | native inert metadata/edit serialization; no object launch or OLE |
| Paintbrush | pbrush-native | native shape/stroke/tool routines, drawing, fill, undo and new BMP export |
| Recorder | recorder-native | native lifecycle, record/play fixed in-process fixture colors; no OS hooks/replay |
| SysEdit | sysedit-native | native edit/find logic on scratch text; no real system configuration |
| Terminal | terminal-native | native ANSI terminal parsing, interactive local Bash through a Linux PTY; no modem/serial/network transport |
| Windows Tutorial | tutor-native | native Contents/Instructions handlers and local reference topics; no external demo automation |
| Write | write-native | native search and replacement, bounded WRI character-stream reader and plain-text export |
| Minesweeper | winmine-native | native gameplay core, board levels and actual bitmap sprites; audio omitted |
| Solitaire | solitaire-native | native Klondike deal, stock/recycle, validity and movement; original card images |
| Wallpaper data | wallpaper-native | native preview of original files in center/tile; no desktop preference changes |

Separate shell programs already ported: Program Manager, File Manager, Task
Manager, Control Panel/Keyboard and Print Manager. The new X11 host draws the
classic USER frame/caption and calculates the client area in Rust.

See each component's documentation for verified tests and
remaining unsupported commands. The common local desktop helper generates
four separate real PMCC groups with explicit, native launch mappings; it does
not execute legacy command strings. The setup directory is not built.

Verified integrated launch: 22 items across the four original group windows were selected by actual X11 double-clicks and each opened a native client window in a private original-framed X11 session. Individual component proofs and click tests establish their implemented behaviors.
