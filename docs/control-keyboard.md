# Keyboard Control Panel applet

This experimental native Linux applet joins two **unaltered, locally compiled** routines from the developer's own Win16 source tree to a fresh Rust host. The original keyboard dialog message procedure is executed directly as part of the native process; no Wine or Windows executable is needed. The original resource supplies caption, all 14 controls, labels, coordinates and control identifiers at runtime.

The Rust host models keyboard repeat settings *inside this process*. Native host keyboard settings, Windows/desktop registry/configuration, and files are never modified. The original scroll logic applies preview state, OK commits to the process-local model, Cancel restores its initial values. The test edit box accepts ASCII keys, and Help is routed to the original handler but only records requests. Actual keyboard repeat timing and desktop persistence are not wired up. Current native X11 geometry uses a temporary 2-pixel/dialog-unit mapping and a fixed X server font, not the original font rendering. The window can be used standalone on X11/Xwayland; it is not native Wayland.

## Reproduce locally

Requires local source tree, Linux x86-64, Python 3, GCC, Rust, X11, and the independently authored compatibility code in this repository. Do not publish original source, resources or binaries without authorization.

```sh
source_root=/absolute/path/to/local/win31
private=/absolute/path/to/private-control-build
python3 tools/prepare-control-keyboard.py "$source_root" "$private"
export CARGO_TARGET_DIR="$private/target"
export RUSTFLAGS="-C link-arg=$private/keyboard-local.o"
cargo build --locked --release --features original-control --bin control-keyboard
control_source="$source_root/core/shell/control"
"$CARGO_TARGET_DIR/release/control-keyboard" "$control_source/CONTROL.H" "$control_source/messages/usa/CONTROL.RC" --proof
"$CARGO_TARGET_DIR/release/control-keyboard" "$control_source/CONTROL.H" "$control_source/messages/usa/CONTROL.RC" --x11
```

For an Xvfb server round-trip and drawing test, use `--smoke` instead of `--x11`. The proof validates the genuine procedure's initialization, keyboard repeat delay inversion, bounded scrolling, preview/commit separation, cancel rollback, help and unavailable-device path. An actual X11 click sequence is additionally recommended. Original generated C/object/linked ELF remain in the separate private build directory.
