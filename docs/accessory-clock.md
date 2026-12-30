# Original analog Clock (native X11)

This component ports the actual analog drawing routines from the user's local Windows Clock source, not a replacement illustration or an emulator. The preparation tool extracts three unmodified functions from the local CLOCK.C into a private C compilation unit, compiles them for Linux, and the new Rust host supplies the specific GDI calls (integer MulDiv, rectangle transforms, FillRect, SelectObject, Rectangle, MoveTo, LineTo, SetROP2, PatBlt). The original 60-entry geometry table and title string are read at runtime from the local CLOCKDAT.ASM and CLOCK.RC.

The native X11 frontend redraws the clock based on local wall time. It translates the original drawing instructions into X11 rectangles/lines, including the inverted second hand, with the stock button-face/shadow colors approximated in the new host. This currently supports the analog view and resizing. Original menus, digital/font settings, date and window-state persistence, and the full original message loop are not ported yet. The host uses Linux date(1) for wall time and square display pixels.

## Build and test on Linux

No original files belong in this repository. Supply a local source tree that you have permission to use. The preparation target must be outside this repository and the source tree.

```sh
clock_src=/absolute/path/to/apps/clock
private=/absolute/path/outside/repository/clock-build
python3 tools/prepare-accessory-clock.py "$clock_src" "$private"
CARGO_TARGET_DIR="$private/target" RUSTFLAGS="-C link-arg=$private/clock-local.o" \
  cargo build --locked --release --no-default-features --features original-clock --bin accessory-clock
"$private/target/release/accessory-clock" "$clock_src/CLOCKDAT.ASM" "$clock_src/messages/usa/CLOCK.RC"
```

Run the bounded pixel/drawing test on a private X server:

```sh
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  "$private/target/release/accessory-clock" "$clock_src/CLOCKDAT.ASM" "$clock_src/messages/usa/CLOCK.RC" --smoke
```

The test renders two different fixed times through the original routines and verifies actual X11 image readbacks differ, exactly 12 outlined hour markers, and one inverted second hand. A successful tested 800×600 Xvfb build printed **CLOCK_ORIGINAL_X11_RENDER_OK primitives=201 markers=12 invert=1 image_changed=true**. No resources or C object are in Git.
