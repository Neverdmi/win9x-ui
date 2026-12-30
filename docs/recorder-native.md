# Recorder: native Rust, local fixture lifecycle

Recorder no longer links any original C recording routines or Win16 ABI
objects. An owned Rust state machine manages bounded macro lists, record/keep/
discard, sequential IDs, local replay preview, stop and reset. The X11 menu
and caption continue loading from the original RECORDER.RC resource.

The implemented scope is deliberately unchanged: the Recorder is an in-window
fixture viewer that records a predetermined red/green/blue sequence, optionally
keeps the sequence as a macro, and displays its replay result. It does not
record actual mouse or keyboard events, observe other applications, install
system input hooks, register global shortcuts, or inject operating-system
input. Unsupported historical file/import/playback commands remain disabled.

## Build and test

```sh
cargo build --locked --release --no-default-features --features x11,original-recorder --bin recorder-native
target/release/recorder-native --proof
xvfb-run -a target/release/recorder-native local-original/apps/recorder/messages/usa/RECORDER.RC --smoke
```

Proof tests cover failed allocation, discard and failed record completion,
keep/commit, macro IDs, isolated replay, stop and cleanup. The X11 smoke test
exercises actual resource-menu rendering and fixture result output.

## Window resizing

The native Recorder client supports 440×240 through 1600×1200 pixels;
its list uses the full width and as many complete rows as fit. The color
replay stays at the bottom. Scroll the list with the wheel; all 16 fixture
macro slots are reachable, and the selected row stays in view after a resize.
