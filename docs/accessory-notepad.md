# Notepad (native Linux X11)

The original NOTEPAD.RC menu is retained; loading, saving, New, .LOG timestamps and forward/backward case-sensitive or insensitive byte search are independently implemented in Rust. NUL bytes are normalized to spaces. Save creates an explicitly selected new output file without overwriting existing files. The current editor supports ASCII keyboard editing, mouse caret/drag selection, scrolling, navigation and Ctrl+A/F/S. The fixed font approximates the original display; non-ASCII bytes in loaded input are preserved but displayed as replacement glyphs.

```sh
cargo build --locked --release --no-default-features --features original-notepad --bin accessory-notepad
target/release/accessory-notepad --proof
xvfb-run -a python3 tools/test-notepad-input.py target/release/accessory-notepad
target/release/accessory-notepad local-original/apps/notepad/messages/usa/NOTEPAD.RC --input /path/to/input.txt --out /path/to/new-output.txt
```

A complete Notepad file chooser, printing, clipboard, full word wrap and undo remain outside this milestone.

The visible rows and columns recompute on client resize, with horizontal scrolling to keep the caret visible for long lines.
