# Windows Write native text/search component

The optional Write target links five unmodified original local functions:
`CpSearchSz`, `SetSpecialMatch`, `FChMatch`, `FSetParaReplace`
and `ChLower`. New Rust code supplies a bounded document buffer, original
resource menu/dialog decoding, a native X11 text viewport, local editing and
explicit replacement application. The original search walks the buffer,
matches case/wildcards/escaped control codes and returns the original range.
The original replacement routine translates replacement tokens such as tabs
and paragraph delimiters. Rust applies the resulting replacement bytes to
the scratch document. This is not yet the full original piece-table,
pagination, character and paragraph formatting, OLE, printing or WRI save
engine.

The WRI input reader checks the 16-bit legacy FIB header and the original
character-stream boundary, accepts the verified 0xbe31 format, never activates
embedded objects, and displays/editable plain character bytes only. It can
also open a bounded plain text file. Output is deliberately **new plain text
only**; existing input or output files cannot be overwritten. Whole-word
filter uses a host ASCII word-boundary check. Fonts and text layout are native
X11 approximations; original `mw_menu`, `dlgFind` and `dlgChange` are
loaded from local source at runtime. Unimplemented actions are reported.

## Build on Linux

```sh
source=/path/to/authorized/win31/apps/write
private=/path/to/new-private-write-build
python3 tools/prepare-write.py "$source" "$private"
CARGO_TARGET_DIR="$private/target" RUSTFLAGS="-C link-arg=$private/write-local.o" \
  cargo build --locked --release --features original-write --bin write-native
"$private/target/release/write-native" --proof
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  "$private/target/release/write-native" "$source" --smoke
"$private/target/release/write-native" "$source" --input /path/to/document.wri --out /path/to/new-export.txt
```

Verified native original search cases include literal text, case sensitivity,
wildcards, escaped question mark, tab, paragraph, and repeated whitespace.
Original replacement token conversion and replace-all passed in the proof.
Real X11 clicks opened Find, typed a pattern and verified the selection range.
A separate Xvfb test typed a search and replacement in the actual original
Replace dialog, triggered Replace All and saved exact expected output to a
new temporary file; input remained unchanged. No original code, resources,
objects or linked binaries are committed.
