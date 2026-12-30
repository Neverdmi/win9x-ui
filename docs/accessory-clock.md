# Native analog Clock (X11)

The Clock uses independent Rust geometry and drawing primitives. The original 60-entry direction table and title string are read from `CLOCKDAT.ASM` (data only) and `CLOCK.RC`. The square hour markers, minor minute dots, analog hands and inverted second hand retain the classic appearance. The native geometry is not claimed to be pixel-identical to the Win16 GDI routine.

The X11 frontend redraws based on local wall time using Linux date(1), supports resizing, and renders in the classic palette. Original menus, digital/font settings, date and window-state persistence remain unported.

```sh
cargo build --locked --release --no-default-features --features original-clock --bin accessory-clock
./target/release/accessory-clock local-original/apps/clock/CLOCKDAT.ASM local-original/apps/clock/messages/usa/CLOCK.RC
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' ./target/release/accessory-clock local-original/apps/clock/CLOCKDAT.ASM local-original/apps/clock/messages/usa/CLOCK.RC --smoke
```

The smoke renders two times and checks X11 image readback changes, exactly 12 outlined hour markers and one inverted second hand. No original executable code is compiled.

Window resizing uses actual X11 client geometry, with ICCCM minimum 64×64 and maximum 4096×4096. The dial remains centered with a square aspect ratio in both wide and tall windows.
