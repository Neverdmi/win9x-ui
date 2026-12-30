# Original USER non-client drawing

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

This optional native Linux appearance backend links four original routines
from a caller-supplied authorized Windows source tree:

- DrawFrame and DrawPushButton: genuine frame and bevel/notched button drawing.
- DrawCaption (legacy non-fast-frame route): caption, active/inactive colors,
  original OEM system menu, minimize, maximize and restore bitmaps.
- CalcClientRect: actual original client area calculation.

The Rust host implements the bounded GDI rectangle operations, palette brush
selection, original bitmap blitting, system metrics and caption text command
recording. The original driver fast-frame operation is deliberately declined,
which invokes the original USER software fallback. Rust does not invent frame
or button geometry; it passes metrics and implements the drawing calls.

## Local build

On a native x86-64 Linux host:

~~~sh
python3 tools/prepare-win16-frame.py /path/to/authorized/win31/core /path/to/private-build
export CARGO_TARGET_DIR=/path/to/private-build/target
export RUSTFLAGS="-C link-arg=/path/to/private-build/win16-frame-original.o"
cargo build --locked --release --no-default-features --features original-win16-frame --bin win16-frame-proof
"$CARGO_TARGET_DIR/release/win16-frame-proof" \
  /path/to/authorized/win31/drivers/display/4plane/rc_med/CONFIG.ASM \
  /path/to/authorized/win31/drivers/display/4plane/rc_med/RC_MED.RC \
  /path/to/private-build/raster
~~~

The external source directory is only read. The generated original C, ELF
object and original-resource raster proofs stay outside the public repository.
The compiler bridge reads declarations and exact routine hashes from the
local originals and builds them without modifying the selected bodies.

## Frontend API

~~~rust
let theme = FrameTheme::load(driver_config_path, driver_rc_path)?;
let f = original::render(&theme, width, height, title,
    (measured_font_width, measured_font_height), CaptionStyle::default(),
    active, &[])?;
~~~

The frame image contains XRGB8888 pixels, original CalcClientRect result,
exact caption bar rectangle (original FillRect), original OEM glyph
destinations, and caption text runs (original ExtTextOut placement and clip).
Caption text font is chosen by the native frontend; X11 must add the measured
font ascent to the returned top-origin text y coordinate for baseline output.

The palette uses the actual nineteen RGB values from the external driver
configuration plus the two USER-added colors; border thickness and caption
glyph metrics come from the original driver. Sizing border count defaults to the genuine startup profile value 3 (`INLOADW.C`); a caller may select a bounded profile value via `FrameTheme.sizing_count`. The four caption bitmaps are
read from their manifest entries and decoded at runtime, not bundled.
The proof writes PPM images of the actual frame raster to the supplied
private output directory. Text remains a separate native rendering command,
so it is not baked into PPM files.

Current bounds: ASCII captions, solid rectangle/pattern operations,
uncompressed 1-/4-bit legacy bitmap resources, no non-client scrollbar/menu
layout (the Linux client owns its menu), no original GDI accelerated driver,
no native desktop/session changes. Button normal/default/pressed visuals are
supported; the parent control handles mouse events.
