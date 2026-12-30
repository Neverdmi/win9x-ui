# Native Rust Paintbrush

The current X11 editor uses an independently authored Rust raster engine.
The original Windows 3.1 menu and toolbar bitmap are still loaded from local
resources. The original 28 swatches are stored as plain RGB numeric data in
`PALETTE.RGB` (one decimal `R G B` triplet per line). No C or ASM implementation,
old ABI object, or C compiler participates in the editor build or runtime.

Current tools: brush, eraser, line (Shift constrains to horizontal, vertical,
or diagonal), outlined and filled rectangles, rounded rectangles and ellipses
(Shift constrains their bounds to squares), and connected-color flood fill.
The editor clips operations to the canvas; one-step undo restores the actual
prior pixel buffer, and cancel/no-op strokes do not replace it. The toolbox
inverts only the selected bitmap cell. Color palette, line sizes and resource
menus retain their original appearance.

Full historical file formats, text, airbrush, selection, printing, OLE,
magnification and some original menu commands remain unimplemented. The
optional scratch BMP export creates a new file only and never overwrites.

## Build and test

```sh
cargo build --locked --release --no-default-features --features x11,original-pbrush --bin pbrush-native
xvfb-run -a target/release/pbrush-native local-original/apps/pbrush --smoke
# Interactive:
target/release/pbrush-native local-original/apps/pbrush
```

Choose a supported tool on the toolbar, select a foreground swatch, drag
on the canvas and release. Right click cancels a pending drag or selects a
background swatch. Ctrl+Z undoes the previously committed operation.

## Window resizing

The client supports 350×380 through 2128×2163 pixels. It fits the same
620×350 logical canvas proportionally into the current viewport, using
nearest-neighbor pixels and an inverse mouse transform. Shrinking or growing
the window never resamples the backing drawing, clears the undo buffer, or
changes BMP export dimensions. The palette reflows along the bottom. A pending
drag is canceled on a size change to avoid a discontinuity from old coordinates.
