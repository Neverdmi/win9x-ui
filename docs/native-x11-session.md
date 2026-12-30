# Native X11 session

The Rust `win31-framed-wm` is the desktop window manager. It uses original palette, caption glyphs and cursor resources but its behavior and rendering are implemented in Rust. It refuses to manage a display already owned by another WM. It supports click-to-focus, minimize/maximize, restore, drag/resize, cooperative close, configurable keybindings and Task List activation. Full ICCCM/EWMH, MDI and native Wayland remain limited.

Build all apps directly:

```sh
cargo build --locked --release
./target/release/winui start
```

Start from your own local login console, not SSH. `winui` starts Xorg with its native session client. The Rust supervisor owns its children, waits for WM readiness, and stops them when the groups exit. The one-time Python helper generates resource paths and launch manifests; no original code preparation or C object files are required. The historical `local-original/` resource path is compatible with existing sessions.

For a private test display:

```sh
xvfb-run -a -s '-screen 0 1600x1000x24 -nolisten tcp' python3 tools/test-winui.py "$PWD/target/release/winui" "$PWD/target/release"
```

To view in an existing desktop, use Xephyr instead of taking over the current X11 display:

```sh
Xephyr :99 -screen 1024x768 -nolisten tcp &
DISPLAY=:99 ./target/release/winui session
```

See [Window management](window-management.md) and [Rust-only implementation](rust-only.md).
