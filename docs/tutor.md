# Native Windows Tutorial (Contents and Instructions)

The native Linux application has an independent Rust Contents and Instructions state machine. All 10 Contents routes, cue handling, Cancel, Instructions hint dispatch and cleanup use resource IDs at runtime. The original dialog captions and coordinates are loaded from the DLG, and Instructions uses the original local four-bit ESC bitmap.

The local reference viewer resolves the eight lesson-opening routes to the initial topic identifiers documented by the original NAVIGATE.C and SCREEN.C paths, and displays the topic text from database/WINTUTOR.REF at runtime. Formatting is simplified (original markup is not yet rendered); interactive demos, screen state machines, external application control and input playback are not executed. Return via Contents. This is a native resource-driven dialog and initial lesson navigation, not a full tutorial simulation. No external actions or host setting changes occur.

```sh
cargo build --locked --release --no-default-features --features original-tutor --bin tutor-native
./target/release/tutor-native local-original/apps/tutor --proof
xvfb-run -a ./target/release/tutor-native local-original/apps/tutor --smoke
./target/release/tutor-native local-original/apps/tutor --x11
```

Only resource data is loaded; no original executable code is linked.

The resource-based Contents and Instructions control rectangles transform together with their click targets on resize. Topics wrap to available width and scroll via wheel or arrow/Page Up/Page Down. The minimum retains the original combined dialog geometry (574×466 for the supplied resources).
