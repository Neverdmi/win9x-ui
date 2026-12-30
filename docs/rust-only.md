# Rust-only implementation

The desktop binaries use independently authored Rust logic and original visual/data resources. There is no build script invoking a native compiler on Windows implementation sources, no original C or executable assembly, and no prebuilt original object files. Linux still uses the normal system ABI and X11 protocol.

## Resources

`local-original/` is deliberately at its historical path so existing Program Manager session files continue to work. It contains only the chosen original resource inputs: BMP/DIB/ICO/CUR images, RC/DLG/RCV menu/dialog/string resources, tutorial references, text and document samples, and limited resource metadata. The `.H` files are now numeric resource IDs only; the two historical `.ASM` filenames contain data tables only (clock coordinates, border sizes and colors), not assembly instructions. Paintbrush reads `PALETTE.RGB`. No original code is needed at build or runtime.

The artwork and original resource data remain third-party materials; inclusion does not establish a redistribution license. Earlier Git commits are unchanged. Removing files from the current checkout does not erase them from history. The user's extracted source archive outside the repository was not modified.

## Build

```sh
cargo build --locked --release
./target/release/winui start
```

Run the latter at a local Linux text console. Saved sessions, settings and data are retained. `original-*` feature names remain compatibility names for targets that use original resources, not a request to link original code.

## Verification

`python3 tools/check-resource-only.py` verifies the resource-only input tree and absence of the old build/link path. `cargo build --locked --release` builds all desktop binaries from Rust. Run the X11 regression tests on a private Xvfb display; no real user files, network or settings are changed. Individual behavior tests verify the implemented native functions, not binary equivalence with Windows 3.1. Full Win16 application compatibility, Wayland, and unported functions remain separate work.
