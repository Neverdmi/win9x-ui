# Session memory and Program Manager

The normal `winui session` starts one Rust window manager, one Rust
Program Manager and a small supervisor. All four independent group windows
reuse one X11 connection, fixed font, event dispatcher, and icon color cache.
The ordinary standalone `progman-group` command still works. Closing a group
does not close another; each retains its own menu, selection, scroll position,
resize and app-launch state. Other applications remain demand-launched.
The on-disk session manifest format is unchanged. A failure of the shared
Program Manager process itself now affects all its groups.

## Measured memory

Three matched idle sessions were run on separate 1600x1000x24 Xvfb displays
under WSL1, using the exact release builds before and after the change.
PSS (proportional set size) was summed from each process's `/proc/PID/smaps`.
This is a comparison of the shell, not an estimate of a Debian installation.

| Before | After |
| --- | --- |
| 6 resident WinUI processes | 3 resident WinUI processes |
| 2291 / 2303 / 2303 KiB PSS | 1980 / 1976 / 1984 KiB PSS |
| Median 2303 KiB | Median 1980 KiB (323 KiB, 14.0% lower) |

No display features or system services were disabled. Xvfb itself used
roughly 22â€“32 MiB PSS; its observed values varied with shared mappings.
These figures do not prove a Debian RAM reduction of that magnitude.
The OS/kernel and real Xorg may differ significantly.

Run the real Debian memory report to distinguish the shell from Xorg and
the system:

```sh
python3 tools/memory-report.py --system --children
```

A minimal Debian installation without a second desktop environment avoids
unneeded background packages. Screen resolution also directly affects
framebuffer/storage sizes. Keep essential services and graphics support
enabled; disabling them is not a valid shell-memory optimization.

Run the repeatable group-process/PSS/keyboard smoke test (fresh display):

```sh
xvfb-run -a -s '-screen 0 1600x1000x24 -nolisten tcp' \
  python3 tools/test-session-memory.py target/release
```
