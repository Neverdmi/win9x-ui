# Modern Control Panel

The original Control Panel applet registry and Keyboard dialog are retained. Open **Settings...** from the main Control Panel, or launch the native binary as `control-panel --settings`.
This page is a native X11 window using the same classic basic controls; no GTK/Qt framework or background polling is required.

- **Network:** uses NetworkManager (`nmcli`) to show actual device state and saved Wi-Fi profiles. Select a saved profile, then click Connect. Radio actions occur only after a button press. If NetworkManager is absent, Linux interface state from sysfs is read-only. Creating a new Wi-Fi profile and entering a password are not implemented. No secrets are requested or printed.
- **Display:** `xrandr --query` reports current and available modes. Previous/Next select a mode; Apply mode explicitly requests the selected supported output/mode. No automatic change.
- **Sound:** queries the PulseAudio-compatible default sink via `pactl` (also works with PipeWire's PulseAudio service) or ALSA `amixer` Master. Volume buttons set explicit values bounded to 0â€“100%.
- **Shortcuts:** click a row and press a modifier/key combination, or select Defaults, then Save. The per-user config is written atomically to `$XDG_CONFIG_HOME/winui/keybindings.conf` (or `~/.config/winui/keybindings.conf`). Duplicate combinations are refused. After save, X11 sends the window manager a reload property update; if the WM does not support it, restart the session to apply. Terminal, Settings, File Manager and Task Manager shortcuts require a configured session launcher.
- **System:** reports real MemTotal and MemAvailable from Linux, including all OS services; this is not WinUI-only memory usage.

External service permissions are unchanged. Optional Debian packages include network-manager, x11-xserver-utils, pulseaudio-utils or alsa-utils. No service installation, privilege escalation, or system changes occur when visiting the pages. Refresh reads the actual state again.

## Testing
Parser tests can be run by `rustc --edition 2021 --test src/control_panel_modern.rs` followed by the generated test executable. The X11 integration test `python3 tests/control-panel-modern-x11.py /path/to/control-panel` must run on a dedicated Xvfb with X11 and XTest libraries. It supplies mock executables and isolated configuration, and verifies exact mutations from clicks without changing host networking, mode or volume.
