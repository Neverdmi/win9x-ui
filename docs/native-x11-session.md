# Native X11 development session

The optional host manager supplies Linux X11 window mapping, geometry requests,
focus, window enumeration, and lifecycle events. It is a new host component,
not a port of the original non-client drawing or all Win16 USER behavior. It
does not take over an existing X11 window manager: claiming SubstructureRedirect
fails if the display already has one. It intentionally does not implement
decorations, a full ICCCM/EWMH policy, or Wayland composition yet.

Build and run an isolated test:

```sh
cargo build --locked --bin win31-host-wm
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  python3 tools/test-host-wm.py "$PWD/target/debug/win31-host-wm"
```

The test uses two real X11 client windows, observes the published window list,
verifies focus and resize, and withdraws/destroys its own test windows. It also
verifies a competing window manager cannot take ownership of that display.

For developing more than one component on a private X server (Xvfb or Xephyr),
prepare a local JSON manifest with absolute executable and argument paths.
The runner does not interpret shell commands or read executable commands from
legacy resources; it directly starts the explicitly configured programs.

```json
{
  "wm": ["/absolute/path/to/win31-host-wm"],
  "apps": [
    ["/absolute/path/to/component-binary", "/path/to/local/resource"],
    ["/absolute/path/to/another-component-binary", "/path/to/other/resource"]
  ]
}
```

```sh
xvfb-run -a -s '-screen 0 1024x768x24 -nolisten tcp' \
  sh -c 'python3 tools/run-session.py --display "$DISPLAY" --manifest /path/to/private/session.json'
```

The runner verifies ownership and readiness before launching any clients and
only cleans up the subprocesses it starts. Use a separately configured Xephyr
display if you want to see the development windows. Do not replace an existing
desktop session with this experimental host. Each original-code component
has its own build instructions and separately compiled private C objects.

## Original USER framed session

The optional `win31-framed-wm` host links the original `DrawCaption`, `DrawFrame`,
`DrawPushButton`, and `CalcClientRect` routines through the Rust frame adapter.
Original driver palette and OEM title glyphs are read externally at runtime.
It uses actual original client-rect calculations and OEM glyph hit rectangles
for an X11 reparenting window manager. The client keeps its own drawing area
and menus; the Rust/X11 host maps, focuses, resizes and reparents it, draws the
non-client raster, and performs caption dragging and cooperative close by
double-clicking the system menu button. Minimize/maximize controls are not yet
wired in this host and are intentionally not displayed. Original font mapping,
a full system menu, ICCCM/EWMH compliance, and native Wayland are incomplete.

Build from the same private frame object described in [win16-frame.md](win16-frame.md):

```sh
CARGO_TARGET_DIR=/path/to/private-build/target \
RUSTFLAGS="-C link-arg=/path/to/private-build/win16-frame-original.o" \
cargo build --locked --release --features original-win16-frame --bin win31-framed-wm
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  python3 tools/test-framed-wm.py /path/to/private-build/target/release/win31-framed-wm \
  /path/to/authorized/win31/drivers/display/4plane/rc_med/CONFIG.ASM \
  /path/to/authorized/win31/drivers/display/4plane/rc_med/RC_MED.RC
```

The framed host requires an **empty private display**, and it never kills client
processes to close a window. The integration smoke checks real reparenting,
different active/inactive original caption pixels, resize, title drag, and
cooperative WM_DELETE_WINDOW without forced client termination.

## Unified private build and launcher

For a new native x86-64 Linux checkout with Rust, Python, GCC, and X11 libraries,
the helper builds each original target in its own private build directory so
the original Win16 symbols cannot collide:

```sh
python3 tools/local-desktop.py build /path/to/authorized/win31 /path/to/new-private-build --plan
python3 tools/local-desktop.py build /path/to/authorized/win31 /path/to/new-private-build
python3 tools/local-desktop.py session /path/to/authorized/win31 /path/to/new-private-session /path/to/new-private-build/bin
xvfb-run -a -s '-screen 0 1600x1000x24 -nolisten tcp' \
  sh -c 'python3 tools/run-session.py --display "$DISPLAY" --manifest /path/to/new-private-session/session.json'
```

The helper accepts `--only` for individual build targets and does not overwrite
existing directories or include original artifacts in Git. Build mode runs
the same individually documented preparation and Cargo invocations; the command
plan and session generation were checked against the local source and verified
private executables. The individual native targets were tested separately.

The generated PMCC groups Main, Accessories, Games and Desktop contain 22 explicit native application or preview launch mappings. The earlier integrated Xvfb milestone launched nine programs and verified ten simultaneous windows with original USER frames; see the apps inventory for the expanded coverage. Clipboard/printing data and settings are private scratch models; File Manager is read-only. Setup is intentionally excluded.

Expanded session test: ALL_APPS_ORIGINAL_GROUP_LAUNCH_PASS count=22 groups=4. Each item opened a native X11 client via the original C-backed selection and native explicit launch mapping. The setup directory was not built.
