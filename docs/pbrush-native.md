# Native Paintbrush: original drawing procedures

The optional Paintbrush build compiles twenty-four exact routine bodies from
a caller-authorized local Windows 3.1 Paintbrush source tree. New Rust code
provides the native X11 window, raster canvas, GDI pen/brush selection, shape
output, flood fill, input/event tracking, and scratch undo/export.

Original code executed in the editor includes the full LineDP, RectDP,
OvalDP, rounded-rectangle DP and RollerDP tool handlers; their original
Draw* procedures, shape/aspect constraints, color shape wrappers, brush
polygon path generation (PolyTo), and toolbox InvertButton. The original
tool handlers choose pen/brush and call the new native GDI operations.
The bridge runs color mode without magnification. Dormant monochrome code
paths are not supported. Brush erasing uses the actual original PolyTo
geometry with the selected background brush.

The original external PBRUSH.RC menu, CTOOLS.BMP toolbar, header tool IDs,
and 28-color WINDATA palette are read at runtime. No original resources or
sources are bundled. Unsupported original tool/menu entries do not perform
substitute actions.

Supported current tools: brush, eraser, line with shift snapping, hollow/
filled rectangle, hollow/filled rounded rectangle, hollow/filled ellipse,
and roller fill. Scratch one-step undo, canvas clearing, palette selection,
line size, tool/palette visibility are host-side functionality. Native
shape rasterization is a bounded GDI compatibility subset, not the original
display driver. Full Paintbrush persistence formats, text, airbrush,
selection tools, printing, OLE, magnification and original menus are future
work. The editor does not overwrite files: optional scratch export uses
create-new 24-bit BMP only.

## Local build

~~~sh
python3 tools/prepare-pbrush.py /path/to/authorized/apps/pbrush /path/to/private-build
export CARGO_TARGET_DIR=/path/to/private-build/target
export RUSTFLAGS="-C link-arg=/path/to/private-build/pbrush-original.o"
cargo build --locked --release --features original-pbrush --bin pbrush-native
"$CARGO_TARGET_DIR/release/pbrush-native" /path/to/authorized/apps/pbrush
~~~

For a native X11 smoke test:

~~~sh
xvfb-run -a "$CARGO_TARGET_DIR/release/pbrush-native" /path/to/authorized/apps/pbrush --smoke
~~~

Optional explicit scratch export when leaving the interactive window:

~~~sh
"$CARGO_TARGET_DIR/release/pbrush-native" /path/to/authorized/apps/pbrush --scratch-out /path/to/new-scratch.bmp
~~~

Choose a tool on the original bitmap, select color, drag on the canvas,
and release to commit. Right mouse cancels active drag or selects background
color in the palette. Ctrl+Z undoes one operation. Escape exits (or cancels a
drag/open menu first). Scratch translation is local only; no desktop changes.
The generated C and ELF object stay outside this repository.
