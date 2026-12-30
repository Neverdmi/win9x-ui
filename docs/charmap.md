# Native Character Map

Four unchanged local original routines execute directly: the grid coordinate hit test, selected edit text extraction, Copy, and rich-text clipboard generation. The Rust native X11 host reads the original dialog geometry/control names and string resources at runtime. Its original 32×7 grid covers the original character range. A small X core font selector cycles installed fixture fonts (fixed, 6x13, 9x15 when available); the X core font rendering differs from Win16 ANSI/TrueType rasterization. Select appends a glyph to the process-local character buffer; Copy executes the genuine selection and RTF encoding code in a scratch clipboard model, not the operating system clipboard. The format and plain bytes are logged for testing. Help and original magnification/window procedure are not ported yet.

```sh
root=/absolute/path/to/local/win31
private=/absolute/path/to/private-charmap
python3 tools/prepare-charmap.py "$root" "$private"
export CARGO_TARGET_DIR="$private/target"
export RUSTFLAGS="-C link-arg=$private/charmap-local.o"
cargo build --locked --release --features original-charmap --bin charmap-native
"$CARGO_TARGET_DIR/release/charmap-native" "$root/apps/charmap" --proof
"$CARGO_TARGET_DIR/release/charmap-native" "$root/apps/charmap" --smoke
"$CARGO_TARGET_DIR/release/charmap-native" "$root/apps/charmap" --x11
```

Proof covers 224 original grid cells, bounds, selected text, rich-text escaped syntax and high byte, whole text, empty text and rejected clipboard-open behavior. A separate X11 event test selected the ASCII A cell, clicked Select, clicked Copy, and closed the dialog; the original copied byte was 65. All original material and built ELF stay outside Git.
