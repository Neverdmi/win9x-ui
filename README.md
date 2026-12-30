# win31-linux

Experimental native Linux port of the Windows 3.x graphical shell, with new Rust host components and locally compiled original application routines.

This is a source-port project, not a theme, a re-creation of screenshots, or Win16 binary emulation. The new host code links individual original routines from the Windows 3.x source tree. The selected source and resource inputs used by the full native build are under `local-original/`. They remain third-party material; their presence does not establish a redistribution license. Generated C objects and original-linked binaries are not included. Standard Rust-only builds do not need the original files.

## What runs now (X11)

The complete application inventory and individual milestone limitations are tracked in [apps inventory](docs/apps-inventory.md). The setup/installer directory is intentionally excluded.

| Component | Native proof and current scope |
|---|---|
| Program Manager | Original menu resources, original New dialog procedure, original group layout/hit testing, external ICO drawing and explicit native app launches |
| File Manager | Original file sorting and DOS wildcard filtering on real Linux directory data, native menu and navigation |
| Task Manager | Original task-selection and action handlers with native X11 window enumeration and focus |
| Control Panel | Original applet enumeration, icon resources and activation; original keyboard dialog with local preview/commit/cancel |
| Clock | Original drawing routines and geometry table, live analog clock with native X11 output |
| Notepad | Original load/save/search/new/date logic with native text editing; explicit create-new output |
| Print Manager | Original command handling on an isolated scratch queue, native X11 resource-driven view |
| USER/GDI | Original dialog navigation, pen selection, frame, caption, button and client-area calculation in a Rust host |
| Clipboard Viewer | Original format selection, dynamic menu and text wrapping on private scratch data |
| Calculator | Original key hit testing, command dispatcher and decimal/scientific arithmetic |
| X11 session host | Native window mapping, lifecycle, original USER frames, drag and cooperative close; ten simultaneous windows tested |

The verified session launches multiple applications through actual Program Manager group hit-testing. This is not yet a complete replacement desktop: full non-client controls, original font mapping, full application commands, file operations, real system settings, printing, clipboard, MDI, and native Wayland are still incomplete. The X11 applications can use Xwayland when available.

## Build the independent Rust host

```sh
cargo build --locked --release
cargo test --locked
```

This builds the generic resource probe and experimental X11 window host. Each original-handler target must be built **separately** with the matching private object and feature. Enabling all features in one build is deliberately unsupported: the original Win16 applications can export overlapping symbol names. See the per-component instructions below.

## Build and start the full X11 desktop (Debian x86-64)

Install the dependencies once:

```sh
sudo apt install build-essential python3 rustc cargo libx11-dev libxtst-dev xorg xinit xvfb xauth xserver-xephyr xfonts-base
```

From the checkout, compile and install the small Rust session launcher:

```sh
cargo build --locked --release --no-default-features --bin winui
sudo install -m 755 target/release/winui /usr/local/bin/winui
```

Build the original-handler applications once (skip this if the earlier
`python3 tools/local-desktop.py build local-original ../win31-build` completed):

```sh
python3 tools/local-desktop.py build local-original ../win31-build
```

The build prints overall component progress (1/26, 2/26, etc.). Cargo dependencies
are cached in one shared target directory; each original component is linked
separately. If you interrupted a previous build, do not delete its directory:

```sh
python3 tools/local-desktop.py build local-original ../win31-build --resume
```

This verifies and reuses completed binaries. Older builds can be adopted when
their copied executable matches its original build output; only resume a
trusted build from the same source checkout.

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
