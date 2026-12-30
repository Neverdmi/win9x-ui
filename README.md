# win31-linux

Experimental native Rust Linux desktop using the Windows 3.x graphical shell resources and native Linux facilities.

The current implementation is Rust, not Win16 binary emulation and not a link against original Microsoft implementation code. The resource inputs under `local-original/` retain bitmap artwork, icons, cursor shapes, dialogs, menu/string tables, and necessary numeric ID/geometry/palette data. Original C and executable assembler bodies are removed from this checkout. The retained resources remain third-party material; their presence does not establish a redistribution license. The build never downloads, compiles, or links legacy source code.

## What runs now (X11)

The complete application inventory and individual milestone limitations are tracked in [apps inventory](docs/apps-inventory.md). The setup/installer directory is intentionally excluded.

| Component | Native proof and current scope |
|---|---|
| Program Manager | Original menu resources and native Rust New dialog, group layout/hit testing, ICO drawing and explicit native app launches |
| File Manager | Native sorting/filtering, real Linux HOME and path entry, directory navigation, copy/move/rename/create/delete with confirmation, bounded file preview |
| Task Manager | Native task-selection/action handlers, click-to-focus, persistent Task List, minimized-window restore |
| Control Panel | Native applet enumeration, original icon resources and keyboard dialog with preview/commit/cancel |
| Clock | Native drawing routines using original geometry data, live analog clock with native X11 output |
| Notepad | Native load/save/search/new/date logic with native text editing; explicit create-new output |
| Print Manager | Native command handling on an isolated scratch queue, native X11 resource-driven view |
| USER/GDI | Rust dialog navigation, pen selection, frame, caption, button and client-area calculation |
| Clipboard Viewer | Native format selection, dynamic menu and text wrapping on private scratch data |
| Calculator | Native key hit testing, command dispatcher and decimal/scientific arithmetic |
| X11 session host | Native window mapping, lifecycle, original USER frames, drag and cooperative close; ten simultaneous windows tested |

The verified session launches multiple applications through native Program Manager group hit-testing. This is not yet a complete replacement desktop: some advanced non-client controls, original font mapping, full application commands, file operations, printing, clipboard, MDI, and native Wayland remain incomplete. The X11 applications can use Xwayland when available.

## Build and start the full X11 desktop (Debian x86-64)

Install the dependencies once:

```sh
sudo apt install build-essential python3 rustc cargo libx11-dev libxtst-dev xorg xinit xvfb xauth xserver-xephyr xfonts-base
```

From the checkout, one standard Cargo command builds every application and the launcher:

```sh
cargo build --locked --release
sudo install -m 755 target/release/winui /usr/local/bin/winui
```

Cargo compiles the Rust library and each application directly, without a legacy C/ASM preparation step or native object files. Interrupted builds can be continued with the same Cargo command.

To build only the small X11 host,
use `cargo build --locked --release --no-default-features --features x11`.
The optional `tools/local-desktop.py build` compatibility wrapper also calls Cargo directly. See [Rust-only migration](docs/rust-only.md).

At a **local text console**, start a real Xorg desktop:

```sh
winui start
```

The launcher generates the session manifest from the compiled applications
on first use, then invokes normal startx with the desktop as its client.
It does not rebuild the applications on every startup, replace your existing
window manager or make persistent changes to your login configuration.
Use the VM console, not a remote SSH shell, for local Xorg startup.

To use startx directly without changing an existing ~/.xinitrc:

```sh
startx /usr/local/bin/winui session -- -nolisten tcp
```

For plain startx, set your own ~/.xinitrc to:

```sh
#!/bin/sh
exec /usr/local/bin/winui session
```

Do not overwrite an existing ~/.xinitrc without saving it first. To test from
an existing graphical desktop, use a separate Xephyr display instead:

```sh
Xephyr :99 -screen 1024x768 -nolisten tcp &
DISPLAY=:99 winui session
```

If you moved the checkout or use different output directories, set WINUI_ROOT,
WINUI_BUILD_DIR and WINUI_SESSION_DIR to those absolute paths. Defaults are the
checkout and its sibling win31-build / win31-session directories.
See [Native X11 session runner](docs/native-x11-session.md) for details.

## Modern desktop controls

- Click to focus and raise a window; moving the mouse never switches focus. Drag a border/corner to resize; double-click the title to maximize/restore.
- **Alt+Tab** switches windows (also restores minimized windows). Minimized windows also appear as classic clickable tiles at the bottom of the desktop.
- **Alt+F4** requests cooperative close.
- **Super+Up / Super+Down** maximize/restore or minimize.
- **Super+Return** opens Terminal with a real local interactive Bash. Resizing changes the terminal grid and PTY geometry. The white terminal supports ANSI, 256 colors, RGB truecolor, UTF-8 Cyrillic, Vim's alternate screen, and bounded scrollback. Select text by dragging; **Ctrl+Shift+C/V** copy/paste, **Shift+PgUp/PgDn** or the wheel scroll history. Ctrl+C still interrupts the shell. See [Terminal](docs/terminal.md).
- **Super+S** opens Settings.
- **Super+E** opens File Manager; Ctrl+L enters an arbitrary accessible Linux directory.
- **Ctrl+Shift+Esc** opens Task Manager.
- In Program Manager, arrows select icons and Enter launches the selected app. Notepad supports mouse caret placement, drag selection and scrolling. Games scale their classic sprites/controls with the window, preserving the current game. Other applications reflow their content. Fixed resource dialogs retain their original dimensions. See [native input](docs/input-modernization.md).

Open the Settings button in Control Panel to manage saved Wi-Fi connections and
radio state, XRandR display modes, volume, keyboard shortcuts and system memory.
The settings page uses available Linux backends and reports unavailable services
rather than pretending they work. See [Modern Control Panel](docs/modern-control-panel.md)
and [window management](docs/window-management.md).

The long-lived desktop supervisor is now Rust. To measure per-process memory
without confusing it with Debian's total consumption (PSS where accessible):

```sh
python3 tools/memory-report.py --system --children
```

The report separates WinUI and Xorg from other Linux processes, kernel memory,
file cache and swap. Compare the same screen resolution and open applications
when measuring changes. RSS counts shared pages repeatedly; PSS may be
unavailable for processes owned by another user. See [session memory](docs/session-memory.md) for matched before/after figures.

## Run original menu resource probe

```sh
cargo run --locked --no-default-features -- inspect --rc /path/to/resource.rc --menu MENU_IDENTIFIER
cargo run --locked -- x11 --rc /path/to/resource.rc --menu MENU_IDENTIFIER
```

The generic probe reads the external original resource without a Windows executable. Unported commands are reported rather than performed.

## Local component guides

- [Local original-handler workflow](docs/local-source.md)
- [Program Manager group](docs/progman-group.md)
- [File Manager](docs/winfile-native.md)
- [Task Manager](docs/taskman-native.md)
- [Control Panel](docs/control-panel.md)
- [Keyboard Control Panel](docs/control-keyboard.md)
- [Clock](docs/accessory-clock.md)
- [Notepad](docs/accessory-notepad.md)
- [Print Manager](docs/printman-native.md)
- [Clipboard Viewer](docs/clipboard-native.md)
- [Calculator](docs/accessory-calc.md)
- [USER/GDI](docs/win16-user-gdi.md)
- [Original USER frames](docs/win16-frame.md)
- [Native X11 session runner](docs/native-x11-session.md)
- [Architecture](docs/architecture.md)

`tools/run-session.py` starts only a developer-supplied explicit list of native executables on a private X11 display. Use an isolated Xvfb/Xephyr server for development, not your normal desktop.
