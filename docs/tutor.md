# Native Windows Tutorial (Contents and Instructions)

The native Linux application executes the original release tutorial Contents and Instructions dialog routines unchanged from the user-provided source tree. The Rust host supplies a bounded message/graphics fixture. All 10 original Contents routes, cue handling, Cancel, Instructions hint dispatch and cleanup are checked directly against the original C procedures. The actual dialog captions and coordinates are loaded at runtime from the original DLG. Instructions uses the original local four-bit ESC bitmap.

The local reference viewer resolves the eight lesson-opening routes to the initial topic identifiers documented by the original NAVIGATE.C and SCREEN.C paths, and displays the topic text from database/WINTUTOR.REF at runtime. Formatting is simplified (original markup is not yet rendered); interactive demos, screen state machines, external application control and input playback are not executed. Return via Contents. This is a source port of the genuine dialog and initial lesson navigation, not a full tutorial simulation. No external actions or host setting changes occur.

```sh
root=/absolute/path/to/local/win31
private=/absolute/path/to/private-tutor
python3 tools/prepare-tutor.py "$root" "$private"
export CARGO_TARGET_DIR="$private/target"
export RUSTFLAGS="-C link-arg=$private/tutor-local.o"
cargo build --locked --release --features original-tutor --bin tutor-native
"$CARGO_TARGET_DIR/release/tutor-native" "$root/apps/tutor" --proof
"$CARGO_TARGET_DIR/release/tutor-native" "$root/apps/tutor" --smoke
"$CARGO_TARGET_DIR/release/tutor-native" "$root/apps/tutor" --x11
```

All original resources, reference text, generated original C objects and linked executables remain external to the repository.
