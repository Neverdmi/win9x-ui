# Resizable classic games and Calculator

Minesweeper, Solitaire and Calculator retain their native logical layouts, fonts and bitmaps when their X11 windows are resized. The visible interface scales proportionally and is centered in the client area, with nearest-neighbour sampling (integer scale is exactly pixel-perfect). Mouse coordinates are transformed by the very same integer mapping; letterbox clicks do not interact with the game. Scaling is capped at 3x native size, so very large windows have additional margins. Min-size hints preserve a reasonably usable layout; the user can still maximize/restore or drag the frame edges.

The scaler uses one native-size X server pixmap per app, not a full-window backing buffer. At 1x it presents via CopyArea. Other sizes use an on-demand native-pixmap readback and up to 256 KiB pixel upload batches, reusing one bounded buffer. No continuous scaled repaint loop is added; actual input/resize/expose damage triggers redraw. Minesweeper only updates for elapsed timer changes, not idle ticks. Game state is retained on resize, and an ordinary click never reconfigures the window. Difficulty or Calculator mode changes may request a new natural size if the original size was previously in use, or honor the current size where possible.

## Tests

Run on the private X server with the built native binaries:

```sh
xvfb-run -a -s '-screen 0 1600x1200x24 -nolisten tcp' python3 tools/test-games-resize.py "$PWD/target/release"
```

The test sends real X11 pointer events, checks actual server window geometry and compares 512 deterministic sampled destination pixels against the native source raster at each resize. It checks all three application state transitions across native, larger, and smaller windows. No actual desktop or user file is changed.
