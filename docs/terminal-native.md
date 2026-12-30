# Terminal (native Linux Bash / VT100 subset)

The native X11 Terminal opens the original DYNACOMM.RC interface and starts
an interactive **/bin/bash** running as the current user on a local Linux
pseudo-terminal (PTY). The shell's stdin, stdout and stderr are connected
to the PTY; Linux supplies job-control and terminal signals. No command
is interpreted or executed by the Rust UI itself.

Type commands, use Enter/Backspace/Tab, cursor keys and Bash history, Ctrl+C
and Ctrl+D in the terminal window. The original ANSI parser handles display
bytes, cursor movement, erase, tabs, attributes and save/restore; the Rust
host provides the bounded text grid and X11 drawing. Unsupported ANSI
private modes and string controls are ignored. The current grid is fixed
at 80×24 and displays ASCII text; full UTF-8, scrollback, advanced curses
screen modes, selection and full terminal emulation remain future work.
The port does not implement the original modem or serial/network features.

Build the complete native desktop through Cargo and open Terminal from the
Program Manager. For individual legacy development builds:

```sh
python3 tools/prepare-terminal.py "$SOURCE" "$PRIVATE_BUILD"
CARGO_TARGET_DIR="$PRIVATE_BUILD/target" \
 cargo rustc --locked --release --no-default-features --features x11,original-terminal --bin terminal-native -- \
 -C "link-arg=$PRIVATE_BUILD/terminal-local.o"
"$PRIVATE_BUILD/target/release/terminal-native" "$SOURCE/messages/usa/DYNACOMM.RC"
```

SOURCE is the Terminal source directory. PRIVATE_BUILD must be outside
the Git repository.

Modes for testing and development:

- `--scratch` opens the original synthetic transcript without starting a shell.
- `--proof` verifies original ANSI parsing without X11 or a shell.
- `--pty-proof` checks a real Bash child, PTY output and Ctrl+C.
- `--smoke` verifies the scratch rendering on private Xvfb.
- The X11 keyboard test below starts a temporary Bash and checks actual
  keyboard input, output, history, interruption and exit using a private
  Xvfb display. Screen readback is enabled only in explicit test mode.

```sh
xvfb-run -a -s "-screen 0 800x600x24 -nolisten tcp" \
  python3 tools/test-terminal-pty.py target/release/terminal-native \
  local-original/apps/terminal/messages/usa/DYNACOMM.RC
```
