# Application inventory: local Windows 3.1 apps tree

The goal is a native Linux source port of every **user application** in the local
source tree. Windows/DOS setup, installer, system installation tools and build
scripts are intentionally excluded. The common directory provides shared code
rather than a user-facing executable; the readme directory is documentation,
and control's separate main source is under core/shell. The games directory
contains two real programs. Wallpaper files are data, not an original
standalone application; a native read-only picker is included separately.

All listed native components require the authorized local source/resource tree
where indicated. They are checked milestones, not claims of complete Win16 or
feature parity. Original sources/bitmaps/linked objects are external.

| Original program | Native component | Current functionality / boundary |
|---|---|---|
| Calculator | accessory-calc | original decimal/scientific dispatcher, arithmetic and key hit testing; not all modes |
| Calendar | accessory-calendar | original date/leap/week logic, month grid, marked days and day notes |
| Cardfile | accessory-cardfile | original card index/search; text-only CRD, no OLE |
| Character Map | charmap-native | 224 original grid cells, Select/Copy and RTF in scratch memory |
| Clipboard Viewer | clipboard-native | original format menu, selection and text layout; scratch clipboard |
| Clock | accessory-clock | original analog drawing and local time |
| Notepad | accessory-notepad | original loading, search, editing and create-new plain text output |
| Packager | packager-native | original inert metadata/edit serialization; no object launch or OLE |
| Paintbrush | pbrush-native | original 24 shape/stroke/tool routines, drawing, fill, undo and new BMP export |
| Recorder | recorder-native | original lifecycle, record/play fixed in-process fixture colors; no OS hooks/replay |
| SysEdit | sysedit-native | original edit/find logic on scratch text; no real system configuration |
| Terminal | terminal-native | original ANSI terminal parsing, interactive local Bash through a Linux PTY; no modem/serial/network transport |
| Windows Tutorial | tutor-native | original Contents/Instructions handlers and local reference topics; no external demo automation |
| Write | write-native | original search and replacement, bounded WRI character-stream reader and plain-text export |
| Minesweeper | winmine-native | original gameplay core, board levels and actual bitmap sprites; audio omitted |
| Solitaire | solitaire-native | original Klondike deal, stock/recycle, validity and movement; original card images |
| Wallpaper data | wallpaper-native | native preview of original files in center/tile; no desktop preference changes |

Separate shell programs already ported: Program Manager, File Manager, Task
Manager, Control Panel/Keyboard and Print Manager. The new X11 host draws the
original USER frame/caption and calculates the original client area.

See each component's documentation for build flags, verified tests, and
remaining unsupported commands. The common local desktop helper generates
four separate real PMCC groups with explicit, native launch mappings; it does
not execute legacy command strings. The setup directory is not built.

Verified integrated launch: 22 items across the four original group windows were selected by actual X11 double-clicks and each opened a native client window in a private original-framed X11 session. Individual component proofs and click tests establish their implemented behaviors.
