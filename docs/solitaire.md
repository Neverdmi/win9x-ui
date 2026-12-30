# Original Solitaire (Klondike) on native Linux/X11

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

This local native port compiles 18 actual original procedures unchanged from KLOND.C, COL.C, and UTIL.C. They include the real DeckInit, DefShuffle, KlondDeal, stock click and recycle (KlondMouseDown and DeckHit), DefSel, DefFlip, DefInvert, DefMove/DefRemove/DefInsert, FTabValidMove and FFoundValidMove, and KlondIsWinner. Original routines therefore create and shuffle the 52-card deck, deal the seven columns, turn and recycle the stock, reject invalid moves, actually move selected cards, and determine victory.

The private C platform shim adapts original integer pointer messages by resolving them only against known live columns (including a bounded temporary column); no arbitrary truncated pointer is dereferenced. The original message dispatch for unsupported visual operations and scoring is stubbed. Native X11 window/input handling and card display are new Rust. The Rust host loads all 52 original faces, 12 card backs, ghost and stock images from original CARDS.RC, SOL.H and the local BMP files with DIB extensions. The shared indexed BMP decoder supports both 12-byte core and 40-byte info headers, preserving original indexed pixels. The frontend draws a green table, original sprites, and original menu from SOL.RC.

## Current controls and scope

- Click stock to draw (default draw-three, `--draw-one` for draw-one). Click empty stock to recycle.
- Click a face-up tableau suffix or exposed waste/foundation card, then the intended tableau/foundation destination. Move acceptance and the actual card transfer are original logic.
- Click a newly exposed face-down tableau card to turn it.
- Game→Deal/F2 creates a new original deal. Game→Deck cycles the original 12 card backs. Game→Exit closes the window.
- `--seed N` gives a reproducible Linux shuffle (the original shuffle routine uses the host libc rand; not necessarily the same numbered deal as Win16).

Original score/timed-score system, undo, animation, drag outline/drag-and-drop, keyboard selection, options and deck selection dialogs, and Help are not ported. The private C bridge deliberately supports only selected-column tail moves and append, which are sufficient for normal Klondike moves. No original score or UI operation is simulated as completed when not implemented.

## Private build

```sh
src=/absolute/path/to/apps/games/sol
private=/absolute/path/outside/repository/solitaire-build
python3 tools/prepare-solitaire.py "$src" "$private"
CARGO_TARGET_DIR="$private/target" RUSTFLAGS="-C link-arg=$private/solitaire-local.o" \
  cargo build --locked --release --no-default-features --features original-solitaire --bin solitaire-native
"$private/target/release/solitaire-native" --proof
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  "$private/target/release/solitaire-native" "$src" --seed 1234 --smoke
"$private/target/release/solitaire-native" "$src"
```

Verified deterministic proof: a valid 52-card original deal, draw-three and full stock recycle, valid/invalid alternating-color tableau moves, valid/invalid foundation moves, a legal terminal-position fixture completed by four actual original winning moves, draw-one. A native Xvfb image-readback proof verified the 52 original faces and 12 backs loaded and stock/waste images changed after an original stock action. Source archive, resource images and compiled C object remain outside this repository.

Real XTest click proof: SOLITAIRE_NATIVE_X11_CLICK_MOVE_PASS. Seed 1234 actual deal: selected Ace of spades from tableau and placed it on foundation; turned the exposed card; stock draw changed 24/0 to 21/3; moved the exposed red ten onto a black jack, changing waste from 3 to 2. This also verified the native frontend after disabling X11 NoExposure events on pixmap copies.
