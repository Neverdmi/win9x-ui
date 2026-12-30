# Keyboard Control Panel applet

The native Rust keyboard editor loads the classic dialog's caption, controls, labels, coordinates and IDs from the resource data. The Rust model tracks process-local keyboard repeat settings, bounded scroll position, inverted delay, preview state, OK commit, Cancel rollback, and Help requests. Actual desktop repeat timing and desktop persistence remain unimplemented; the test edit box accepts ASCII keys. No legacy code is linked.

```sh
cargo build --locked --release
./target/release/control-keyboard local-original/core/shell/control/CONTROL.H local-original/core/shell/control/messages/usa/CONTROL.RC --proof
xvfb-run -a ./target/release/control-keyboard local-original/core/shell/control/CONTROL.H local-original/core/shell/control/messages/usa/CONTROL.RC --smoke
```

Use `--x11` instead of `--smoke` for the interactive window. Host settings, registry, configuration files, and real repeat rate are not modified by this applet.
