# Native Character Map

Independent Rust implements the 32x7 (224-character) grid, coordinate clamping, selected/whole edit-buffer copying and RTF escaping. The native X11 host retains original resource geometry, control labels and strings. The small X core font selector cycles available fonts; rasterization differs from Win16. Copy uses a process-local clipboard model, not OS clipboard. Help and original magnification/window procedure remain unported.

```sh
cargo build --locked --release --no-default-features --features original-charmap --bin charmap-native
./target/release/charmap-native local-original/apps/charmap --proof
xvfb-run -a ./target/release/charmap-native local-original/apps/charmap --smoke
./target/release/charmap-native local-original/apps/charmap --x11
```

Proof covers all 224 grid cells, bounds, selected text, RTF escaped syntax and high byte, whole copy, empty and rejected clipboard-open behavior. No original executable code is linked.

Resizing recomputes control anchors, grid cell geometry and mouse hit testing; fonts remain classic pixel sizes. The edit buffer and grid consume added space, with a 620×220 minimum for the supplied dialog.
