# Program Manager: native group routines

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

This optional component combines seven unchanged original routines from an
authorized external `PMGROUP.C` tree with a new Rust host and X11 group view.
It does not bundle the source, original objects or icons. The included local
preparation tool extracts the routines into a private build directory and prints
a SHA-256 digest of each exact extracted function.

The native linked routine set is `ComputeIconPosition`, `OfficialRect`,
`IconOverlaps`, `ItemHitTest`, `MakeFirstItemLast`, `BringItemToTop`,
and `IconExcludedRgn`. The new Rust code owns stable native nodes and provides
the geometry, fixed-font text metrics, region and invalidation services those
routines need. It is not a Win16 segmented-pointer emulator. The group
viewport is normal/unscrolled; the original minimized/scrollbar branches are
not currently exercised. It uses a native X11 fixed font and a temporary host
icon grid, not a complete USER/GDI port.

## Local build

On Linux, with Python, GCC, Rust and an X11 display:

~~~sh
python3 tools/prepare-progman-group.py /path/to/authorized/progman /path/to/private-group
CARGO_TARGET_DIR=/path/to/private-group/target \
RUSTFLAGS="-C link-arg=/path/to/private-group/progman-group-local.o" \
cargo build --locked --release --features original-progman-group --bin progman-group
~~~

Then run the binary from `/path/to/private-group/target/release`:

~~~sh
./progman-group --proof
./progman-group --fixture /path/to/authorized/progman/PMITEM.ICO --smoke
./progman-group /path/to/authorized/group.grp /path/to/authorized/progman/PMITEM.ICO
~~~

`--fixture` uses five synthetic item names/locations for testing original
placement logic, with an externally provided original ICO drawn at runtime.
A real 16-bit PMCC GRP file can be loaded read-only. The parser checks all
accessed offsets, bounds, terminators and icon payload ranges. It retains
the original item slot IDs, positions, names, command text and icon-path text.
It does not decode optional tags, native DDB icon payloads, or every Windows
ANSI code page yet. The provided external ICO is used as the current common
fallback icon for each item. With an explicit --icon-root directory, an item can instead load its own .ico if its canonical filename remains within the chosen directory and has matching dimensions. The 1/4/8-bpp classic DIB AND/XOR bitmap is rendered
without embedding or republishing artwork.

Click a title/icon to select using the original C hit test and raise logic.
Tab calls original list rotation; Escape closes the native view. X11 title
highlighting follows the actual original item list order. Edits to existing group files,
group migration, drag/drop and true MDI are not implemented.

### Explicit launch mapping

Legacy executable strings in group files are treated only as text. To opt in
to native launching, append `--launch-map /path/to/local.tsv` (without`--smoke`). Each nonempty line consists of a group item slot ID, an absolute
Linux executable filename, and optional argv entries separated by literal tabs.
For example:

~~~text
0	/usr/bin/xterm	-geometry	80x24
~~~

Double-click that actual original item ID to launch exactly those arguments
through Rust's process API; no shell, expansion, implicit command conversion,
or automatic application start occurs. Unmapped slots cannot launch.

### Create a new group

Use the separately authored PMCC writer to create a local group with explicit
slot IDs, labels, and optional ICO metadata. It writes a bounded, even-sized
16-bit segment with a zero-sum 16-bit word checksum. It does not copy any
original group content, embed icon bitmaps, or set legacy executable commands.

~~~sh
python3 tools/prepare-progman-group-file.py /path/to/private-group/main.grp Main --item 0 "File Manager" WINFILE.ICO --item 3 "Task Manager" TASKMAN.ICO
./progman-group /path/to/private-group/main.grp /path/to/default.ico --icon-root /path/to/authorized/icons --launch-map /path/to/local.tsv
~~~

Sparse IDs remain sparse. The writer refuses to overwrite an existing file
unless --replace is supplied explicitly.

### One-window Program Manager view

The group view can display the actual original PROGMANMENU resource at the
top of the same X11 window. The active real group is below it; icon positions,
hit testing, list order and selection remain determined by the original C
routines. The menu and group content can both route through explicit native
argv maps. No unimplemented menu action is represented as working.

~~~sh
./progman-group main.grp default.ico \
  --icon-root /path/to/authorized/icons --launch-map apps.tsv \
  --menu /path/to/authorized/progman/messages/usa/PROGMAN.RC \
  --header /path/to/authorized/progman/PROGMAN.H \
  --menu-launch-map menu.tsv
~~~

Menu mappings use the numeric ID resolved from the supplied source header
instead of group item IDs. File/New can be mapped to the optional local
chooser-native program with its original PROGMAN.H, PMDLG.H and PROGMAN.DLG
arguments; that program calls the genuine locally compiled ChooserDlgProc.
The main menu is drawn from external resources; the click dispatch and
geometry host are native Rust. Unmapped menu commands only report their IDs.
This is a one-active-group integrated shell proof, not full MDI or a complete
Program Manager.

With the default 32-pixel icons, use --inspect GROUP.GRP to print original
layout coordinates. The integrated menu adds 46 pixels to the group-local
vertical coordinates. Group-only mode is unchanged.

### Proof coverage

The standalone proof checks empty groups, initial grid placement, row wrap,
every populated icon's hit test, overlapping icons and their order, native
raising including damaged titles/regions, and list rotation including the
original singleton's NULL return. Xvfb smoke tests create a real X11 window,
load actual external icon pixels, perform a hit/raise and repaint. These are
local proofs of linked original functionality, not claims that the whole
Windows 3.1 Program Manager has been ported yet.
