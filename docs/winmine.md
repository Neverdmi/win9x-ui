# Original Minesweeper on native Linux/X11

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

The entire original RTNS.C game-core body (after its platform-specific include preamble) and original Rnd from UTIL.C are compiled locally unchanged against the original local headers. The Rust host supplies display hooks, window sizing, user input and X11 bitmap rendering. Original gameplay handles mine generation, empty-square propagation, first-click relocation of mines, marking/question-mark cycling, chord reveal, timing, win/lose, and reset. Beginner, Intermediate, and Expert use original level sizes and mine counts. Sound callbacks intentionally do nothing: no tunes are reproduced.

The Rust frontend loads the original color or monochrome BLOCKS, LED and BUTTON BMP sprite sheets, slices tiles in their original bottom-up order, and uploads their original palette pixels directly to X11 pixmaps. Original menu and title are loaded from MENU.INC and STRINGS.INC. Left click reveal, right click mark, Shift+left or middle click chord, face button reset, New/F2, level switching and color/mark toggles work. Original custom-level and best-time dialogs, timer pausing on inactive windows, mouse-down face animation and help are not yet ported.

## Build from a separately supplied local source tree

```sh
src=/absolute/path/to/apps/games/winmine
private=/absolute/path/outside/repository/winmine-build
python3 tools/prepare-winmine.py "$src" "$private"
CARGO_TARGET_DIR="$private/target" RUSTFLAGS="-C link-arg=$private/winmine-local.o" \
  cargo build --locked --release --no-default-features --features original-winmine --bin winmine-native
"$private/target/release/winmine-native" --proof
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' "$private/target/release/winmine-native" "$src" --smoke
"$private/target/release/winmine-native" "$src"
```

Verified deterministic original game-core proof covers mine relocation, marks, timer, win, loss, intermediate and expert mine counts. Actual Xvfb sprite/window readback changed on flag and reveal, and real X11 click test checked marking, safe reveal and face reset. Original code, bitmaps, and compiled object stay outside this repository.
