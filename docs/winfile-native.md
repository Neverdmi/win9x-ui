# File Manager: native Linux milestone

The native `winfile-native` target loads the original FRAMEMENU and OTHERDLG resources at runtime and calls five original routines compiled from separately supplied source: CompareDTA, MatchFile, ComparePath, CompareNodes, OtherDlgProc. These preserve original sorting, DOS wildcard filtering, tree ordering, and original Partial Details checkbox behavior. Newly authored Rust code supplies Linux filesystem operations and X11 window/input drawing; original source bodies and resources are not modified by this host adapter.

## Browse the real Linux filesystem

File Manager starts in the current user's actual **HOME** unless an explicit directory was requested. The old generated session's exact `<session>/files` scratch argument is redirected to HOME at startup (legacy marker files are required). New Program Manager launch maps no longer supply a scratch directory. To intentionally open a specific folder, use `--directory /path/to/folder`; ordinary positional directory arguments also work except for the old generated session marker shape.

The original gray menu, two-pane directory tree/list, sort modes and details dialog remain. Click the white path field or press Ctrl+L, enter an absolute Linux path, a path relative to the current directory, `~` or `~/...`, and press Enter. Up, Root and Home buttons are available; Backspace or Alt+Up opens the parent; Ctrl+Home opens root; Alt+Home opens HOME. Single-click selects a tree directory or list row, double-click opens a list directory. Arrow keys navigate the list. A bad path or permission failure displays an error and preserves the existing view. Directory symlinks can be followed for browsing.

File menu commands (and the original F7/F8 shortcuts) support Copy, Move, Rename, Create Directory, Delete, Properties and Open. F2 renames; Ctrl+Shift+N creates a folder; Delete requests deletion. Type a destination or filename into the classic gray input dialog. Copy/Move accept absolute and relative destinations; an existing directory is a destination folder. Rename accepts a single basename. File replacement and permanent deletion require explicit Yes; Enter on confirmation cancels. Directory deletion is restricted to empty directories. Copies preserve symlinks as symlinks; deleting a symlink removes only the link. Special devices and pipes are not copied, deleted or opened. Regular files open in a bounded read-only text preview; executable and binary files are never launched. No shell, sudo or external opener is used.

Operations use normal OS permissions. The native copy stage is temporary and private in the selected destination parent. Replacement of a regular file is separately confirmed and its identity is rechecked immediately before rename. On modern Linux, no-replace moves use renameat2; WSL1/older filesystems use hard-link/unlink for files or reserve a new empty destination directory before replacing only that reservation. The older-kernel directory fallback is not a security boundary against another process racing to rename the reservation in the same writable parent. Non-empty directory overwrite and recursive deletion are intentionally not implemented. Cross-filesystem moves are supported for regular files and symlinks, not directories.

## Build from local materials

```sh
python3 tools/prepare-winfile.py /path/to/winfile /path/to/private-build
export CARGO_TARGET_DIR=/path/to/private-build/target
export RUSTFLAGS="-C link-arg=/path/to/private-build/winfile-local.o"
cargo build --locked --release --no-default-features --features x11,original-winfile --bin winfile-native
"$CARGO_TARGET_DIR/release/winfile-native" /path/to/winfile
"$CARGO_TARGET_DIR/release/winfile-native" /path/to/winfile --directory /path/to/browse
```

Append `--filter '*.TXT'` to filter filenames, `--proof` for display-free original comparator proof and listing, or `--smoke` for X11 window creation. The old original X11 regression and new native navigation/operation fixture are both isolated from the normal display:

```sh
python3 tools/prepare-winfile-test.py /path/to/winfile "$CARGO_TARGET_DIR/release/winfile-native"
python3 tools/test-winfile-modern.py /path/to/winfile "$CARGO_TARGET_DIR/release/winfile-native"
```

Limitations: 8192 directory entries per scan, 1024 cached tree nodes, 32 tree nesting levels, bounded recursive directory copy (64 depth, 8192 nodes, 4 GiB), 64 KiB file preview, original 32-bit length comparator and DOS dates based on UTC. The stock X11 core font substitutes non-ASCII glyphs but selected filesystem paths retain native filename bytes. DOS drive formatting, networking, association dialogs, original toolbar/MDI frame, original icons, recursive expand-all and Help viewer remain unported.
