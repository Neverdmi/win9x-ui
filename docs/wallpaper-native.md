# Original wallpaper resource set

The original apps/wallpape directory contains 30 bitmap assets and source
control metadata, not an executable/application source. This new Rust
native X11 picker is an independent read-only viewer of those actual
external originals.

~~~sh
cargo build --locked --release --bin wallpaper-native
target/release/wallpaper-native /path/to/authorized/apps/wallpape
~~~

Select a bitmap from the list and choose Center or Tile to preview. Use
mouse-wheel/arrow keys to navigate and Escape to close. The preview
interprets original monochrome, 4-bit and 8-bit palette data. It never
sets wallpaper, edits an asset or bundles the resource files.

~~~sh
xvfb-run -a target/release/wallpaper-native /path/to/authorized/apps/wallpape --smoke
~~~

## Window resizing

The native preview client supports 400×260 through 2248×2138 pixels. The
list gains or loses visible rows and scrolls as needed; a selected wallpaper
remains selected on resize. Center and Tile render into the actual current
preview rectangle, with the mode buttons and status anchored below it.
There are no changes to the host wallpaper.
