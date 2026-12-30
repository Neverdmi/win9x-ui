# Native Control Panel launcher

This port compiles the developer-supplied original `CplApplet` procedure and original static applet table unchanged. A native-width bridge passes only validated lifecycle/enumeration/activation messages (CPL_INIT, CPL_GETCOUNT, CPL_INQUIRE, CPL_NEWINQUIRE, CPL_DBLCLK, CPL_STOP, CPL_EXIT). Win16 LPARAM's use as a pointer is adapted to native pointer width; this is a source port, not binary Win16 ABI compatibility. Network capability and module initialization are fixture host services; no original device driver or host-specific printer/network setup routes are enabled.

The X11 application reads the original external `CONTROL.MSG` names and descriptions, `CONTROL.RC` icon resource bindings, original 1/4/8-bit ICO DIB images including AND transparency, `CPL.RC` menu, and original default window dimensions at runtime. It draws a native icon grid/status line and forwards double-click via the original dispatcher. New Linux drawing and process-launch components are Rust. The keyboard route can spawn the separate native keyboard applet executable. Other applets enumerate and route but deliberately display a not-connected notice. Help viewer is not implemented, and neither desktop settings nor real printer/network configuration are touched. This is a partial native shell port, not yet the entire original main window procedure.

## Build from authorized local material

```sh
source_root=/absolute/path/to/local/win31
private=/absolute/path/to/private-control-panel
python3 tools/prepare-control-panel.py "$source_root" "$private"
export CARGO_TARGET_DIR="$private/target"
export RUSTFLAGS="-C link-arg=$private/panel-local.o"
cargo build --locked --release --features original-control --bin control-panel
"$CARGO_TARGET_DIR/release/control-panel" "$source_root" --proof
"$CARGO_TARGET_DIR/release/control-panel" "$source_root" --smoke
"$CARGO_TARGET_DIR/release/control-panel" "$source_root" --x11 /absolute/path/to/private-control-keyboard/target/release/control-keyboard
```

The independent keyboard build is described in [control-keyboard.md](control-keyboard.md). Build each binary independently with its corresponding object and private Cargo target directory; the original APIs intentionally share C symbol names, so do not link both objects into one executable. The proof checks enabled and disabled network enumeration, both information message variants, all valid original activation dispatches, and clean init/exit. Smoke draws real icons and verifies X11 window geometry. Omit the keyboard binary path to test the launcher without starting a child. The source files, icons, original compiled objects and any executable containing them stay outside Git.
