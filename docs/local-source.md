# Local source workflow

Use only original materials that you may use for your intended purpose. Keep them completely outside this Git repository. The public project takes an external RC path and resource name; it does not search for, copy, fetch or bundle proprietary files.

For a source port, start by identifying the shell entry point, resource definitions, message handlers, dependencies on other shell libraries, and segmented memory or DOS services. Maintain a separate private adapter workspace. Do not commit original resources or modified proprietary files to a public repository without applicable permission.

The current reader only supports classic MENU resources using BEGIN/END or braces. Menus are independent of the original C application command handlers. In particular, reporting a command identifier in the probe does not claim that the corresponding original feature is implemented.

# Local original-handler build

The optional original-chooser feature links an independently compiled object supplied by the developer. It is not enabled in default builds. The source data and resulting linked programs stay outside this repository.

On an x86-64 Linux host, with Python 3, gcc, Rust and an X11 server:

```sh
python3 tools/prepare-chooser.py /path/to/authorized/progman /path/to/private-build
export CARGO_TARGET_DIR=/path/to/private-build/target
export RUSTFLAGS="-C link-arg=/path/to/private-build/chooser-local.o"
cargo build --locked --release --features original-chooser --bin chooser-native --bin chooser-proof
"$CARGO_TARGET_DIR/release/chooser-proof" /path/to/authorized/progman/PROGMAN.H /path/to/authorized/progman/PMDLG.H
"$CARGO_TARGET_DIR/release/chooser-native" /path/to/authorized/progman/PROGMAN.H /path/to/authorized/progman/PMDLG.H /path/to/authorized/progman/messages/usa/PROGMAN.DLG
```

The adapter compiles the original chooser routine unchanged (with separately generated host declarations) and uses Rust implementations of only the host calls it requires. It is an experimental local compatibility boundary, not a general Win16 runtime. The native dialog uses the original resource labels and coordinates with a temporary 2-pixel-per-dialog-unit mapping and an X11 fixed font, not the original USER/GDI appearance. The three proof cases use synthetic application state: normal selection, unavailable group, and a restricted editing mode. The UI forwards new-object selection and OK/Cancel to the original handler; Help is counted but no help viewer exists. Object creation and the main shell command dispatcher are not implemented.

Add `--smoke` to the native dialog command for a window/drawing/handler check against the running X11 server.

To open the original menu resources and route the New command to the linked original dialog, append `--menu /path/to/authorized/progman/messages/usa/PROGMAN.RC` instead of `--smoke`. Other menu commands report their identifiers without performing operations.