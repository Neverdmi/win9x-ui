# File Manager: native Linux milestone

A local optional target, `winfile-native`, uses the original `FRAMEMENU` resource at runtime and five original routines compiled from separately supplied source:
- `CompareDTA` in WFDIR.C: directory/parent precedence and name, extension/type, size, or date ordering.
- `MatchFile` in WFDIRSRC.C: original DOS wildcard matching.
- `ComparePath` and `CompareNodes` in TREECTL.C: hierarchy-aware ordering of paths, ancestors and descendants.
- `OtherDlgProc` in WFDLGS.C: initializes the Partial Details checkboxes, applies the original display mask through the change-display message, handles Cancel and routes Help.

No original routine bodies, menu resources, or linked artifacts are included here. Newly authored Rust code maps Linux directory metadata to the bounded records expected by the original comparator. Its Linux filesystem host and X11 drawing/event code are native interfaces rather than Win16 binary emulation. The view is a read-only directory list: it can sort, open subdirectories, navigate to the parent, change name/details display, refresh, and scroll. The CLI includes a DOS filename filter; directories remain visible for navigation. Unsupported menu actions are reported instead of performed, including copy/move/delete/format/run. It includes a native directory tree pane whose ordering calls the original CompareNodes and ComparePath functions. A click opens a directory; plus/minus and original Tree menu commands expand one level or collapse a branch. The View menu switches the combined, tree-only and directory-only modes. The tree is rooted in the initial directory and can re-root when navigating outside it. The View → Partial Details dialog is loaded from the original OTHERDLG resource and linked to the unchanged original handler. The Linux view shows exactly the size, date, time and attributes columns selected by that handler. Cancel preserves the prior mask. Help reaches the original callback and logs the event; no help viewer is implemented. File attributes displayed are read-only/hidden/directory metadata projected from Linux; DOS archive/system flags are not synthesized. The original toolbar/MDI frame, icons, recursive expand-all, and other dialog procedures remain unported.

## Build from local materials

On Linux x86-64, use GCC, Python 3 and Rust, with the original source directory and all generated objects kept outside the repository:

```sh
python3 tools/prepare-winfile.py /path/to/winfile /path/to/private-build
export CARGO_TARGET_DIR=/path/to/private-build/target
export RUSTFLAGS="-C link-arg=/path/to/private-build/winfile-local.o"
cargo build --locked --release --features original-winfile --bin winfile-native
"$CARGO_TARGET_DIR/release/winfile-native" /path/to/winfile /path/to/browse
```

For a read-only filtered listing, append `--filter '*.TXT'`. For a display-free smoke test, append `--proof`; the executable runs the original functions against bounded fixtures and prints the actual Linux listing. For an X11 server round-trip test, append `--smoke`. All generated private C code and ELF binaries remain in the chosen private build directory.

Limitations: 8192 listed objects per directory, 1024 cached tree nodes, 32 nesting levels and 8192 entries scanned per expansion, size comparator clamps to the original 32-bit length field, DOS dates based on UTC and clamped to 1980–2107, ASCII case folding with UTF-8 filename bytes preserved for native paths, display font limited to ASCII. This initial adapter does not emulate DBCS, long-name locale collation, DOS drives, or filesystem modification. Symlinks are not treated as directories by this browser. Dialog/menu UI layout is native X11 and does not yet reproduce original pixel-exact USER/GDI visuals.

An automated X11 integration test creates its own isolated Xvfb display and a temporary directory fixture, then clicks the genuine View menu, sorts the listing, expands a nested tree branch, opens its directory, collapses and expands through the Tree menu, switches views, opens a subdirectory by double-click, opens the original Partial Details dialog, applies size-only columns, verifies the original Help callback, and confirms Cancel preserves those columns.:

```sh
python3 tools/prepare-winfile-test.py /path/to/winfile "$CARGO_TARGET_DIR/release/winfile-native"
```

This requires Xvfb, libX11, and libXtst; it does not send events to the user's normal desktop.