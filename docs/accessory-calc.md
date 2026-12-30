# Original Calculator (native Linux X11)

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

This port locally compiles five original routines unchanged: ProcessCommands (SCICOMM.C), DoOperation (SCIOPER.C), SciCalcFunctions and DisplayError (SCIFUNC.C), and GetKey (SCIKEYS.C). The actual original key-index and color tables from SCIMAIN.C are included only in the private C object. The new Rust host supplies the display, dialog/UI services, bounded state and original resource reader.

The X11 frontend reads the original menu, key labels, error strings, dialog size and control positions from CALC.RC/CALC.DLG. Key rectangles are determined by the original GetKey hit test, and clicks call the same original command dispatcher as keyboard input. Standard and scientific modes have all 27 and 58 original keys drawn respectively; numeric decimal operations, memory commands, unary standard operations, and bounded scientific decimal operations (precedence, power, logs/trigonometry, factorial and related functions) are supported. View→Scientific and View→Standard use the original menu command IDs and a Rust mode-switch shim. The native drawing is a Rust/X11 rendering of original geometry with stock fonts, not the original GDI DrawTheStupidThing or DisplayNum routines. Bitwise/radix, parentheses, exponent-entry, statistics, clipboard, help and original Win16 formatting are not ported; their original keys or menu entries are visible but not executed. This restriction avoids 32-bit Win16 long assumptions and unsafe original stack/array cases on a native Linux x86-64 ABI.

## Private source build

Keep the original source and private C object separate from this repository. On Linux:

```sh
calc_src=/absolute/path/to/apps/calc
private=/absolute/path/outside/repository/calc-build
python3 tools/prepare-accessory-calc.py "$calc_src" "$private"
CARGO_TARGET_DIR="$private/target" RUSTFLAGS="-C link-arg=$private/calc-local.o" \
  cargo build --locked --release --no-default-features --features original-calc --bin accessory-calc
"$private/target/release/accessory-calc" "$calc_src/messages/usa/CALC.RC" "$calc_src/messages/usa/CALC.DLG" --proof
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  "$private/target/release/accessory-calc" "$calc_src/messages/usa/CALC.RC" "$calc_src/messages/usa/CALC.DLG" --smoke
"$private/target/release/accessory-calc" "$calc_src/messages/usa/CALC.RC" "$calc_src/messages/usa/CALC.DLG"
```

Append `--scientific` to the interactive command to start directly in scientific mode. The build is intentionally separate from other optional original ABI adapters.

## Verified milestone

- `CALC_ORIGINAL_COMMAND_ARITHMETIC_OK cases=12 standard_keys=27 scientific_keys=58`: actual original digit entry, standard addition and repeated equals, multiplication with decimal inputs, square root, reciprocal, divide-zero error and clear, memory recall, scientific precedence, factorial, sine and power. The entire standard key set's original GetKey centers were verified.
- `CALC_ORIGINAL_X11_OK keys=27 image_changed=true`: real X11 frame readback changes as the original command dispatcher updates the displayed value.
- `CALC_NATIVE_ORIGINAL_KEYS_CLICK_PASS`: XTest pointer events press original 7, multiply, 8, equals keys and get 56; actual original View→Scientific menu selects the larger keypad, then original 5 and factorial keys return 120.

No original work is included in the public repository; only new host code, preparation script and documentation.
