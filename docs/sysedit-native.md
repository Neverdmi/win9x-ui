# SysEdit: native scratch Find/Search milestone

The original frame menu and Find dialog resources are retained. Native Rust handles selection, case-sensitive or insensitive search in both directions, next/previous enable state, not-found feedback, and cancel without changing the committed query. The ASCII document is in memory only and no host configuration files are read or altered. Save reports that no settings are written.

```sh
cargo build --locked --release --no-default-features --features original-sysedit --bin sysedit-native
target/release/sysedit-native local-original/apps/sysedit --proof
xvfb-run -a target/release/sysedit-native local-original/apps/sysedit --smoke
python3 tools/prepare-sysedit-test.py local-original/apps/sysedit target/release/sysedit-native
```

Full original multi-document, printing, and configuration-file management are not implemented.

The scratch editor adapts its row/column viewport and mouse caret to client resize; cursor keys and Page Up/Down use the new dimensions. Find remains a fixed-size dialog.
