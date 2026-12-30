# Architecture

- `resource`: backend-independent, bounded MENU resource reader; preserves labels, symbolic command IDs, flags, separators and nested popup hierarchy.
- `model`: deterministic menu layout, hit testing, mnemonic interpretation and command dispatch events. No application-specific hard-coded labels.
- `x11`: native X11 window, drawing, input and server lifecycle. No Win16 or Windows execution dependency.
- `main`: inspect, interactive probe and X11 smoke-test entry points.

The initial milestone uses a local legacy menu resource verbatim as input, rather than designing a replacement menu. It is not the original full desktop. Implementing the source port requires adapting 16:16 pointers, segmented allocation, handles and resource structures to a safe host boundary while retaining application behavior. Avoid direct casts of Win16 on-disk structures to modern native C structs.

A future native Wayland backend will share the resource and model layers. Wayland shell/window management must be designed around compositor protocols rather than pretending that the X11 root window exists. No native Wayland support is claimed yet.
