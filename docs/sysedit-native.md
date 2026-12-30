# SysEdit: native scratch Find/Search milestone

The optional `sysedit-native` target uses the original frame menu and Find dialog resource, plus exact original `FindDlgProc` and `Search` in FIND.C and eleven shared search helpers in apps/common/LSTRFNS.C. The segmented-address macro is adapted to flat host addresses; the original x86 assembly ReverseScan is implemented as a bounded Rust backward byte scan. Other C routine bodies remain unchanged. The Rust host contains an ASCII scratch document, selection and edit-control messages, as well as X11 drawing and input. No host configuration files are read or altered; the document is in memory only. Save reports that no settings are written.

```sh
python3 tools/prepare-sysedit.py /private/path/to/apps/sysedit /private/build
export CARGO_TARGET_DIR=/private/build/target
export RUSTFLAGS="-C link-arg=/private/build/sysedit-local.o"
cargo build --locked --release --features original-sysedit --bin sysedit-native
"$CARGO_TARGET_DIR/release/sysedit-native" /private/path/to/apps/sysedit
```

Append `--proof` to verify original search behavior without a display, or `--smoke` for X11 smoke. The full original MDI, file saving, printing and configuration-management functionality is not implemented in this milestone. Original source and linked binaries must remain in a private workspace.

The automated GUI integration test starts an isolated Xvfb server and clicks the original Search menu, Find dialog, Next/Previous, case-sensitive checkbox, and Cancel. It checks the original selected byte ranges and the not-found callback:

```sh
python3 tools/prepare-sysedit-test.py /private/path/to/apps/sysedit "$CARGO_TARGET_DIR/release/sysedit-native"
```