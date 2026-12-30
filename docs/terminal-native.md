# Terminal (native Linux Bash / VT100 subset)

The native X11 Terminal opens the original DYNACOMM.RC interface and starts
an interactive **/bin/bash** running as the current user on a local Linux
pseudo-terminal (PTY). The shell's stdin, stdout and stderr are connected
to the PTY; Linux supplies job-control and terminal signals. No command
is interpreted or executed by the Rust UI itself.

Type commands, use Enter/Backspace/Tab, cursor keys and Bash history, Ctrl+C
and Ctrl+D in the terminal window. The Rust ANSI parser handles display
bytes, cursor movement, erase, tabs, attributes and save/restore; the Rust
host provides the bounded text grid and X11 drawing. Unsupported ANSI
private modes and string controls are ignored. The initial grid is 80x24; resizing derives rows and columns from actual
client dimensions (bounded at 250 rows / 700 columns), updates the PTY with
TIOCSWINSZ, and verifies the kernel's TIOCGWINSZ readback. Overlapping cells and
hidden columns survive shrinking; the cursor is clamped and rows above it
moved out during shrinking join a bounded 2,000-line scrollback. Wheel up/down
views history; keyboard input returns to the live prompt. Existing wrapped
lines are not reflowed; shrinking may clip rows below the cursor. Full UTF-8,
advanced curses modes, selection and full terminal emulation remain future
work. Native Linux tests must see actual resized rows/cols from stty size.
WSL1 4.4-Microsoft lacks necessary slave termios support; there tests explicitly
report that stty is unavailable and verify master ioctl readback and grid changes.
The port does not implement the original modem or serial/network features.

Build the complete native desktop through Cargo and open Terminal from the
Program Manager. For individual development builds:

```sh
cargo build --locked --release --no-default-features --features original-terminal --bin terminal-native
target/release/terminal-native local-original/apps/terminal/messages/usa/DYNACOMM.RC
target/release/terminal-native --proof
target/release/terminal-native --pty-proof
xvfb-run -a python3 tools/test-terminal-pty.py target/release/terminal-native local-original/apps/terminal/messages/usa/DYNACOMM.RC
```
