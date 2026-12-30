# Clipboard Viewer: original menu and text-layout port (scratch data)

Builds the original local `GetBestFormat`, `ClearClipboard`,
`GetClipboardName`, `UpdateCBMenu`, `CchLine` routines and their original
format preference table without modifying their bodies. The Rust adapter
implements only the local data, menu and text measurement boundary used by
these routines.

The native X11 window reads its original menu, names, title and confirmation
strings from the caller-supplied CLIPBRD.RC. The original code enumerates
the scratch clipboard formats, selects the preferred representation,
disables unrenderable formats, refreshes menu state and lays out text
(including tabs/CR/LF). The Delete command invokes the original confirmation
and clearing routine. The UI renders its result using a fixed-width font.
Actual format selection is possible via the dynamically constructed Display
menu; unsupported file save/open and help commands are disabled.

**Privacy boundary:** all clipboard contents are synthetic, process-local
memory. This program never reads, writes, claims, requests or monitors the
system clipboard or X11 selections. It does not implement owner-rendered
data, binary graphic rendering, CLP file import/export, or native Wayland
yet. The scratch data does not persist to disk.

## Build locally

Given SOURCE (local CLIPBRD directory) and PRIVATE_BUILD (outside the Git
repository), on x86-64 Linux with Python 3, GCC, Rust:

```sh
python3 tools/prepare-clipboard.py "$SOURCE" "$PRIVATE_BUILD"
CARGO_TARGET_DIR="$PRIVATE_BUILD/target" \
  RUSTFLAGS="-C link-arg=$PRIVATE_BUILD/clipboard-local.o" \
  cargo build --locked --release --features original-clipboard --bin clipboard-native
"$PRIVATE_BUILD/target/release/clipboard-native" \
  "$SOURCE/CLIPBRD.H" "$SOURCE/messages/usa/CLIPBRD.RC"
```

## Tests

```sh
"$PRIVATE_BUILD/target/release/clipboard-native" \
  "$SOURCE/CLIPBRD.H" "$SOURCE/messages/usa/CLIPBRD.RC" --proof
xvfb-run -a -s "-screen 0 800x600x24 -nolisten tcp" \
  "$PRIVATE_BUILD/target/release/clipboard-native" \
  "$SOURCE/CLIPBRD.H" "$SOURCE/messages/usa/CLIPBRD.RC" --smoke
```

The first verifies real original format selection, dynamic menu entries,
tab expansion, refused clear, failed clear, successful clear, and disabled
menu states on empty data. The second uses a private X11 server to draw
actual resource controls and changes the original-selected text format and
clears the scratch clipboard. Original source and linked object/binary are
kept outside this repository.
