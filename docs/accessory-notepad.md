# Original Notepad (native Linux X11)

This is a bounded port of six actual original routines, extracted without modifying their bodies from a locally supplied Windows 3.1 source tree:

- NPFILE.C: LoadFile, SaveFile, New, AddExt.
- NPMISC.C: Search.
- NPDATE.C: InsertDateTime.

New Rust code provides the Win16 edit-control message adapter, local memory, selection, string search services (ASCII case folding), time/date service, and virtual file handles. The original load routine reads and normalizes the original file data (including NUL handling), and .LOG automatically invokes the real original InsertDateTime. The real Search routine dispatches forward and backward line-aware searches and updates the selection. The actual original SaveFile creates the output bytes through a virtual handle; a separate Rust host writes them only to the explicitly selected new destination. There is no original-file deletion or in-place overwrite.

The X11 frontend loads the original menu from NOTEPAD.RC, displays editable text, and supports ASCII key entry, backspace/delete, simple left/right navigation, selection and search, New, Time/Date, and Save/Save As to a specified new output file. The original menu entries for file chooser, printing, clipboard, full word-wrap, undo, scrolling and help are present but not implemented. It is not the complete original Win16 edit-control or Notepad message loop. The text renderer uses a standard X11 fixed font. Text outside ASCII is preserved in the byte buffer but rendered as replacement glyphs. Existing files cannot be overwritten from this test frontend.

## Private source build

```sh
np_src=/absolute/path/to/apps/notepad
private=/absolute/path/outside/repository/notepad-build
python3 tools/prepare-accessory-notepad.py "$np_src" "$private"
CARGO_TARGET_DIR="$private/target" RUSTFLAGS="-C link-arg=$private/notepad-local.o" \
  cargo build --locked --release --no-default-features --features original-notepad --bin accessory-notepad
"$private/target/release/accessory-notepad" --proof
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  "$private/target/release/accessory-notepad" "$np_src/messages/usa/NOTEPAD.RC" --smoke
"$private/target/release/accessory-notepad" "$np_src/messages/usa/NOTEPAD.RC" \
  --input /absolute/path/to/input.txt --out /absolute/path/to/new-output.txt
```

Only the final command starts the interactive editor. The original routines and corresponding compiled object stay outside this repository.

## Verified milestone

- `NOTEPAD_ORIGINAL_FILE_SEARCH_OK cases=9`: original LoadFile normalization, case-sensitive and insensitive forward search, reverse search, missing pattern, SaveFile, New, .LOG date stamp and extension logic.
- `NOTEPAD_ORIGINAL_X11_OK selection=(4, 7) bytes=20`: an actual Xvfb window, original Search selection and X11 readback.
- `NOTEPAD_NATIVE_EDIT_ORIGINAL_SAVE_X11_CLICK_PASS`: private Xvfb real key and click events insert a byte, open the original File menu, trigger SaveFile, and verify the new output exactly contains the modified text while the input is unchanged. A second Save does not overwrite output.
