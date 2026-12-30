# Native Clipboard Viewer (scratch data)

Rust implements format selection, dynamic format menus, fixed-width text layout and tab expansion, confirmation, clipboard clearing and error handling. The classic menu and format names, title and prompts are read from `CLIPBRD.RC`. No legacy executable code is linked.

The data is an isolated, process-local synthetic scratch clipboard. No system clipboard data is read, written, claimed or monitored. No owner-rendered data, binary graphic rendering, clipboard-file import/export or native Wayland is implemented. Unsupported formats and menu commands are disabled.

```sh
cargo build --locked --release
./target/release/clipboard-native local-original/apps/clipbrd/CLIPBRD.H local-original/apps/clipbrd/messages/usa/CLIPBRD.RC --proof
xvfb-run -a ./target/release/clipboard-native local-original/apps/clipbrd/CLIPBRD.H local-original/apps/clipbrd/messages/usa/CLIPBRD.RC --smoke
```

The proof exercises format selection, menu removal, tab expansion, clear cancellation, failure and success, and empty menu states. Smoke draws the resource controls and follows actual state changes.
