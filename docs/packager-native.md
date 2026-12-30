# Native Object Packager (scratch metadata)

The Rust editor loads the classic menu and Label / Command Line dialogs from the resource data. It implements bounded input, select-all behavior, applying/canceling metadata changes, and a little-endian inert serializer with a false link flag and NUL-terminated ASCII data. Label input is limited to 39 characters; the command dialog can edit 499 but accepts a 79-character copy, preserving the existing compatibility behavior.

The application edits scratch metadata only; it does not execute commands, activate objects, import external files, follow links or change settings. No legacy code is linked. OLE package import/export, clipboard and original full editor functionality remain unavailable.

```sh
cargo build --locked --release
./target/release/packager-native local-original/apps/packager --proof
xvfb-run -a ./target/release/packager-native local-original/apps/packager --smoke
python3 tools/prepare-packager-test.py local-original/apps/packager ./target/release/packager-native
```
