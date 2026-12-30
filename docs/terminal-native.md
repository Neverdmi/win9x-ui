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
private modes and string controls are ignored. The current grid is fixed
at 80×24 and displays ASCII text; full UTF-8, scrollback, advanced curses
screen modes, selection and full terminal emulation remain future work.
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
