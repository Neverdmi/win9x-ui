# Task Manager / Task List (local original-handler port)

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

This optional component compiles the original `ActivateSelectedWindow` and
`TaskmanDlgProc` function bodies without edits from a locally supplied
`TASKMAN.C`. A small generated C header maps Win16 types to the native
compiler; the window/listbox compatibility layer and X11 rendering and input
are newly written Rust. Original sources, RC resources and linked binaries
are not stored in this repository.

## Build and run on x86-64 Linux

Point SOURCE at the local Taskman directory containing TASKMAN.C, TASKMAN.H
and messages/usa/TASKMAN.RC. PRIVATE_BUILD must be outside this repository.

```sh
python3 tools/prepare-taskman.py "$SOURCE" "$PRIVATE_BUILD"
CARGO_TARGET_DIR="$PRIVATE_BUILD/target" \
  RUSTFLAGS="-C link-arg=$PRIVATE_BUILD/taskman-local.o" \
  cargo build --locked --release --features original-taskman --bin taskman-native
"$PRIVATE_BUILD/target/release/taskman-native" \
  "$SOURCE/TASKMAN.H" "$SOURCE/messages/usa/TASKMAN.RC"
```

The original resource file is read live: it determines the dialog title,
listbox, button labels and geometry. The original handler makes real
decisions about filtering windows, selected task, handling activation,
and the window operations to request. The X11 backend enumerates X11
client windows (not Linux processes), translates window handles, and
dispatches focus/raise and tile/cascade requests on explicit clicks.
The input loop supports list selection, double-click, scrolling, arrow
keys and Return/Escape.

End Task emits the original close request but does not send it by default.
Start the app with `--allow-close` if you want actual requests; the backend
only sends a standard cooperative WM_DELETE_WINDOW message to a supporting
client, never a signal/forced process termination.

The system-specific limitations are deliberate: no DOS/Winoldap task
manager, no minimized-icon ordering implementation, no Win16 window
disabled-state semantics beyond the host state available to the adapter,
and no pixel-identical text/font mapping. Tiling/cascade behavior is
subject to the window manager. Native Wayland is not yet implemented.

## Tests

Each proof is a fresh process because the original dialog procedure stores
its termination state in a local static; no original control-flow is changed.
The proof cases run against scratch window records without touching any
actual desktop windows:

```sh
for test in switch double cancel end disabled stale tile horizontal cascade icons deactivate; do
  "$PRIVATE_BUILD/target/release/taskman-native" "$SOURCE/TASKMAN.H" \
    "$SOURCE/messages/usa/TASKMAN.RC" --proof "$test" || exit 1
done
```

Use a private Xvfb server for the native integration smoke test, which
constructs scratch X11 windows, runs the original filtering and switch
logic and checks the X11 input focus result:

```sh
xvfb-run -a -s "-screen 0 800x600x24 -nolisten tcp" \
  "$PRIVATE_BUILD/target/release/taskman-native" "$SOURCE/TASKMAN.H" \
  "$SOURCE/messages/usa/TASKMAN.RC" --smoke
```

The original function byte and local object SHA-256 hashes are printed by
the preparation script for reproducible review.
