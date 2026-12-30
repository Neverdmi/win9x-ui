# Native Print Manager (scratch queue)

The Rust state machine implements queue/row selection, pause/resume, confirmed deletion of waiting jobs, stopping the active job, priority/alert changes, time/size toggles, refresh and exit. The X11 window loads the classic menu, title, button labels and queue status strings from `SPOOLER.RC`. The active document remains in the synthetic queue with EOF state after stop; asynchronous spool completion is not implemented.

No printer, CUPS, real document, spooler, network or system configuration is accessed. Network, printer setup and help operations remain disabled. No legacy executable code is linked.

```sh
cargo build --locked --release
./target/release/printman-native --proof
xvfb-run -a ./target/release/printman-native local-original/core/shell/printman/SPOOLER.H local-original/core/shell/printman/SPOOLIDS.H local-original/core/shell/printman/messages/usa/SPOOLER.RC --smoke
```
