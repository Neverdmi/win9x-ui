# Native Terminal

The classic WinUI title bar and menus surround a white, high-contrast terminal with dark text and a classic navy selection. The ANSI palette is tuned for light backgrounds; indexed color cube and truecolor preserve their explicit RGB values.
The ordinary launcher starts a local interactive Bash on its own Linux PTY.
It updates the real PTY size when the window is resized.

- 16-color ANSI, 256-color palette and 24-bit RGB foreground/background;
  bold, underline, inverse, UTF-8 Cyrillic and box drawing.
- Arrow and function keys, VT cursor controls, scroll regions, alternate
  screen (tested with Vim), bracketed paste.
- Mouse drag selects text. Ctrl+Shift+C and Ctrl+Shift+V use the X11 clipboard;
  Ctrl+C remains a shell interrupt. Wheel or Shift+PageUp/PageDown scrolls history.
- History is capped at 2,000 lines and 131,072 retained cells, about 1.5 MiB
  of cell data plus row metadata at the cap. It trims unused trailing cells.
- Clipboard exchanges UTF8_STRING up to 16 KiB on explicit paste; large
  incremental transfers and arbitrary escape/control sequences are not supported.

The terminal advertises xterm-256color and COLORTERM=truecolor as a
compatibility subset, not complete xterm emulation. It uses the fixed
Unicode X11 font provided by xfonts-base, with ASCII fallback if unavailable;
complex grapheme clusters and wide emoji are not fully supported.

Verify actual colors, Bash, resize, Vim, and clipboard in an isolated display:

```sh
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  python3 tools/test-terminal-pty.py target/release/terminal-native \
  local-original/apps/terminal/messages/usa/DYNACOMM.RC
```
