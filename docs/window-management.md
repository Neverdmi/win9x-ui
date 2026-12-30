# Native X11 window management

The optional framed session host draws original USER captions and glyphs.
The native X11 host now handles the original minimize / maximize / restore
glyph hit rectangles and the original client geometry. This is window-manager
behavior around the native ports, not a second replacement application theme.

- Minimize hides the reparenting frame, preserving the mapped client and
  publishing ICCCM IconicState / EWMH hidden state. Alt+Tab restores the chosen
  hidden window and focuses it.
- Maximize uses the current private X11 root dimensions, with a saved normal
  geometry for restore. The original restore bitmap is used in the maximized
  state. Double-clicking the caption also toggles maximization.
- Drag the original frame edges or corners to resize. A caption drag moves a
  normal window. Native ConfigureNotify is sent to the client.
- Double-click the original system-menu bitmap, or use the close shortcut,
  for cooperative WM_DELETE_WINDOW. No process is forcibly terminated.

The host still requires an empty **private** X11 display. It is not a complete
ICCCM/EWMH implementation; client size-hint negotiation, icon taskbars,
multiple-monitor layout, and native Wayland are separate work. The original
renderer is bounded to client sizes 80×32 through 4000×4000.

## Global keybindings

The host reads
\`$XDG_CONFIG_HOME/winui/keybindings.conf\` (or
\`$HOME/.config/winui/keybindings.conf\` if the XDG path is unset or relative).
The file consists of one \`action=Modifier+Key\` per line; blank lines and
\`#\` comments are allowed. Omitted actions retain defaults.

~~~ini
close=Alt+F4
cycle=Alt+Tab
maximize=Super+Up
minimize=Super+Down
terminal=Super+Return
settings=Super+s
~~~

At least one modifier (Alt, Ctrl, Shift, Super) is required so ordinary input
is not intercepted. Names are case-insensitive. Supported named keys include
F1–F24, Return/Enter, Tab, Escape, arrows, Home, End, PageUp/PageDown,
Insert, Delete, Space, Backspace, letters and digits. Unknown actions,
unmapped keys, duplicate actions/chords, and malformed files fall back to
defaults as a whole. Caps/Num/Scroll Lock variants are ignored when they do
not overlap actual shortcut modifiers.

The settings UI can request live reload by changing the root CARDINAL
property \`_WINUI_RELOAD_BINDINGS\` on the private session display. A restarted
session always rereads configuration.

Terminal and Settings shortcuts only grab keys if an explicit developer
launcher map is supplied in \`WINUI_LAUNCH_MAP\`, an absolute path to a small
local TSV file:

~~~text
terminal<TAB>/absolute/path/terminal-native<TAB>/authorized/terminal/DYNACOMM.RC
settings<TAB>/absolute/path/control-panel<TAB>--settings
~~~

Here TAB means a literal tab separator. The host executes the supplied
argument array on the same private display, exactly as provided, with no
shell expansion, inherited legacy executable command, or archive instruction.
Without a valid launcher map the optional shortcuts remain inactive.

## Test

Use the already built original-frame host and authorized local display
resources:

~~~sh
xvfb-run -a -s '-screen 0 800x600x24 -nolisten tcp' \
  python3 tools/test-wm-modern.py /path/to/win31-framed-wm \
  /path/to/authorized/driver/CONFIG.ASM \
  /path/to/authorized/driver/RC_MED.RC
~~~

The isolated test creates test clients and temporary keybinding / launcher
fixtures; it does not modify the actual per-user config.
