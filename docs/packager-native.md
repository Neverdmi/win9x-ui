# Object Packager: native scratch metadata milestone

The optional `packager-native` target uses the original menu and Label / Command Line dialog resources loaded from a local source tree at runtime. Original routines compiled unchanged: `fnChangeText`, `fnChangeCmdText` (DIALOGS.C), and `CmlWriteToNative` (CMDLINK.C). Native Rust USER-like callbacks implement text editing, focus, length limits and modal result values, including the original command dialog's 499-character edit limit but 79-character accepted copy. The original serializer emits its 16-bit link flag (always false in this scratch host) plus the NUL-terminated inert command bytes.

The interface edits scratch metadata only. It does not execute commands, activate objects, import arbitrary files, inspect external links, or change system settings. The appearance/content preview and X11 drawing are new native host components, not pixel-exact original OLE/USER/GDI. No original source, binaries, resources or linked objects are distributed in this repository.

```sh
python3 tools/prepare-packager.py /private/path/to/packager /private/build
export CARGO_TARGET_DIR=/private/build/target
export RUSTFLAGS="-C link-arg=/private/build/packager-local.o"
cargo build --locked --release --features original-packager --bin packager-native
"$CARGO_TARGET_DIR/release/packager-native" /private/path/to/packager
```

Append `--proof` for a display-free test of original routines, or `--smoke` for an X11 server smoke test. Automated X11 click/type/apply/cancel test on a private Xvfb display:

```sh
python3 tools/prepare-packager-test.py /private/path/to/packager "$CARGO_TARGET_DIR/release/packager-native"
```

The remaining original OLE object, package import/export, clipboard and full visual/editor functionality are not yet ported.
