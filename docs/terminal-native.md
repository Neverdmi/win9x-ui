# Terminal (native scratch VT100 subset)

Extracts unchanged original ANSI parser, text-cell writing, cursor movement,
erase, tab stops, attribute and save/restore functions from a user-supplied
MODEMINP.C, together with the original ANSI parameter dispatch table from
DCDATA.H. The Linux text buffer, bounded input framing, small supported
escape-dispatch subset, scrolling and X11 drawing are newly written Rust.
The X11 menu is read from the original DYNACOMM.RC.

The app displays a local synthetic transcript and accepts keyboard input
only within its own window. No subprocess, shell, serial port, modem,
network, filesystem transfer or real device access is present. Unsupported
terminal menu commands are disabled. This is not yet full VT100/VT52 or
the complete Microsoft Terminal communications/transfer feature set.

```sh
python3 tools/prepare-terminal.py "$SOURCE" "$PRIVATE_BUILD"
CARGO_TARGET_DIR="$PRIVATE_BUILD/target" \
 RUSTFLAGS="-C link-arg=$PRIVATE_BUILD/terminal-local.o" \
 cargo build --locked --release --features original-terminal --bin terminal-native
"$PRIVATE_BUILD/target/release/terminal-native" \
 "$SOURCE/messages/usa/DYNACOMM.RC"
```

SOURCE is the terminal source directory. PRIVATE_BUILD must be outside
the Git repository.

```sh
"$PRIVATE_BUILD/target/release/terminal-native" --proof
xvfb-run -a -s "-screen 0 800x600x24 -nolisten tcp" \
 "$PRIVATE_BUILD/target/release/terminal-native" \
 "$SOURCE/messages/usa/DYNACOMM.RC" --smoke
```

The proof checks the actual original tab, absolute and relative cursor
movement, character-cell attributes, save/restore position, carriage
return/backspace, line and screen erase, and bounded malformed input.
The X11 test displays the actual cell buffer with original menu definitions.
Original sources, extracted objects and linked binaries stay private.
