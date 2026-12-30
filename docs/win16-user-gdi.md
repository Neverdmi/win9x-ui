# Native USER/GDI host (first interoperable subset)

> Historical implementation milestone: descriptions of linked original routines and private C-object preparation below refer to the earlier port. The current desktop is Rust-only, uses resource data, and builds with `cargo build --locked --release`. See [current migration](rust-only.md).

The public Rust module **win16_user_gdi** supplies:

- 16-bit opaque logical handles, parent/child control trees, control IDs,
  visibility/disabled/group/tabstop flags and focus ownership;
- ordered child traversal and a bounded native message queue;
- destruction invalidating an entire subtree and its queued messages;
- dialog construction from the external resource model with base-font
  dialog-unit conversion, retaining resource control order;
- device contexts, selected solid pens and brushes, object deletion checks,
  clipping and a bounded XRGB8888 raster.

These are platform components, not a binary emulator or a complete USER/GDI
replacement. The software drawing API currently supports solid rectangles.
No original system font, driver, executable, resource or source body is packaged.

## Original native routines

With the optional feature, private local build preparation extracts six exact
routine bodies from a developer-supplied, authorized Windows source tree.
These are compiled unchanged as native C with the new Rust platform glue:

- USER: mnemonic matching (English/ASCII configuration), next/previous
  dialog group navigation and tab navigation.
- GDI: vector pen realization through selected native brush and pen handles.

The generated C ABI header declares only touched fields/pointers and renames
host callbacks into a private namespace. It does not pretend to preserve the
original segmented memory layout. The 32-bit Win16 DWORD used by the
mnemonic routine is only used to encode ASCII character values, not actual
native pointers; the ANSI callback accepts this restricted API only.

The local proof checks normal mnemonic behavior, escaped prefixes, keyboard
navigation across disabled/hidden controls, group wrapping, nested controls,
and actual GDI selected-object restoration and pixel color.

## Local build and test

On an x86-64 Linux host with Python, GCC and Rust installed:

~~~sh
python3 tools/prepare-win16.py /path/to/authorized/win31/core /path/to/private-build
export CARGO_TARGET_DIR=/path/to/private-build/target
export RUSTFLAGS="-C link-arg=/path/to/private-build/win16-original.o"
cargo build --locked --release --no-default-features --features original-win16 --bin win16-proof
"$CARGO_TARGET_DIR/release/win16-proof"
~~~

Optional external-resource verification:

~~~sh
"$CARGO_TARGET_DIR/release/win16-proof" \
    /path/to/authorized/win31/core/shell/progman/messages/usa/PROGMAN.DLG \
    CHOOSERDLG \
    /path/to/authorized/win31/core/shell/progman/PMDLG.H
~~~

The private ELF object and all generated C source must stay outside the public
repository. The script prints exact original routine hashes for auditing.
The default build does not require or link any private implementation.
