# Independent Rust games and Calculator

The game and calculation state machines are owned by their Rust sessions, not C globals, linked objects, or a native shim. No C implementation is required for these three binaries. The existing X11 painting, original bitmaps, card images, menus and calculator labels remain in use. The application binaries keep their names and resource-path arguments.

- Minesweeper: deterministic seeded placement, first-click relocation, flags/question marks, adjacent counts, flood opening, chording, loss and victory sprites, and a bounded elapsed timer. The exact random arrangement need not match the old C RNG.
- Solitaire: seeded shuffle, Klondike deal, one/three card draw, stock recycle, manual tableau flip, alternating-colour descending runs, ascending same-suit foundations and victory. Original face/back resource mapping retained. The exact random deal differs from the old C RNG. Historical score/undo/dialogs remain unimplemented as before.
- Calculator: standard sequential and scientific precedence-based arithmetic, repeat equals, decimals, clear/backspace, memory, factorial, reciprocal, roots, powers, sign, percent, logarithms, trigonometry with degrees/radians/gradians and inverse/hyperbolic modes. Historical buttons outside the prior supported command set remain unsupported; scientific statistics, arbitrary-base input, and parentheses are not advertised as implemented. Resource labels and classic gray key geometry are retained.

Verify independently, without preparing any C object:

```sh
cargo build --locked --release --no-default-features --features x11,original-calc,original-winmine,original-solitaire --bin accessory-calc --bin winmine-native --bin solitaire-native
target/release/accessory-calc local-original/apps/calc/messages/usa/CALC.RC local-original/apps/calc/messages/usa/CALC.DLG --proof
target/release/winmine-native --proof
target/release/solitaire-native --proof
xvfb-run -a target/release/accessory-calc local-original/apps/calc/messages/usa/CALC.RC local-original/apps/calc/messages/usa/CALC.DLG --smoke
xvfb-run -a target/release/winmine-native local-original/apps/games/winmine --smoke
xvfb-run -a target/release/solitaire-native local-original/apps/games/sol --smoke
```

The feature names above are retained for compatibility; the three engines are native Rust.
