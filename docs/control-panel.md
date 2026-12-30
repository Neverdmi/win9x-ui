# Native Control Panel launcher

A native Rust resource-backed catalog loads names/descriptions from `CONTROL.MSG`, icon bindings from `CONTROL.RC`, and the original ICO images and CPL menu. It enumerates the classic applets in display order, filters the Network applet when unavailable, and routes selection to the native program. The keyboard route can launch the existing native keyboard executable. Other legacy applet dialogs display a not-connected notice; the modern settings window remains available and uses real Linux services as documented in [modern-control-panel.md](modern-control-panel.md). No legacy C procedure or object is needed.

## Build and verify

```sh
cargo build --locked --release
./target/release/control-panel local-original --proof
xvfb-run -a ./target/release/control-panel local-original --smoke
./target/release/control-panel local-original --x11 ./target/release/control-keyboard
```

The proof checks network filtering and all catalog routes. Smoke draws the original icon resources and verifies native X11 geometry.
