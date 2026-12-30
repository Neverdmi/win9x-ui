# Recorder: isolated original lifecycle port

Compiles unchanged original `RecordStart`, `RecordStop`, `PlayStart`,
`PlayStop`, `AddMacro` and `FreeMacroList` from the private local Win31
source. A minimal generated C ABI bridges the required fields to the newly
written Rust host. The X11 menu and title load from the original RECORDER.RC.

**Scope and safety:** This is a lifecycle port using only a fixed
three-color in-process event fixture. Record creates the same predetermined
red/green/blue sequence; Keep and Discard invoke the original RecordStop;
Run invokes original PlayStart and displays the local color result. The
Rust callbacks don't include any operating-system input observation,
journal hooks, global hotkeys, mouse or keyboard capture, cross-application
focus, or OS input event replay. No recordll.dll or original recording-hook
implementation is linked. The program requests X11 button/exposure events
only for its own window. Its event loop never requests keyboard events.
No actual input from the desktop is recorded. The historical file format,
external-application playback and global shortcuts are not implemented;
unsupported menu commands are disabled.

## Build locally

SOURCE points to the locally supplied Recorder source directory. PRIVATE_BUILD
must be outside the Git repository. On x86-64 Linux with Python 3, GCC and Rust:

```sh
python3 tools/prepare-recorder.py "$SOURCE" "$PRIVATE_BUILD"
CARGO_TARGET_DIR="$PRIVATE_BUILD/target" \
 RUSTFLAGS="-C link-arg=$PRIVATE_BUILD/recorder-local.o" \
 cargo build --locked --release --features original-recorder --bin recorder-native
"$PRIVATE_BUILD/target/release/recorder-native" \
 "$SOURCE/messages/usa/RECORDER.RC"
```

## Verification

```sh
"$PRIVATE_BUILD/target/release/recorder-native" --proof
xvfb-run -a -s "-screen 0 800x600x24 -nolisten tcp" \
 "$PRIVATE_BUILD/target/release/recorder-native" \
 "$SOURCE/messages/usa/RECORDER.RC" --smoke
```

The proof covers original allocation and record errors, keep/discard,
linked macro-list IDs, local fixture replay/start/stop and cleanup.
The native X11 test draws the original resource menu and in-process
macro result. No system input or external application is accessed.
Original source, extracted objects and linked binaries stay private.
