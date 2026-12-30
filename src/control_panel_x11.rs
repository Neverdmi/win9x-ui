//! Native X11 window showing the original applet registry resources.
#[path = "resize_menu_min.rs"]
mod resize_menu_min;
use crate::{control_panel_abi::Session, control_panel_resource::Icon};
use std::{collections::BTreeMap, error::Error, path::Path, process::Command};
use win31_linux::{
    abi::Defines,
    model::{label, Action, Rect, State},
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{
            AtomEnum, ChangeGCAux, ConnectionExt, CreateGCAux, CreateWindowAux, EventMask,
            PropMode, Rectangle, WindowClass,
        },
        Event,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
struct Display {
    conn: RustConnection,
    win: u32,
    gc: u32,
    wm_protocols: u32,
    wm_delete: u32,
    w: u16,
    h: u16,
    black: u32,
    white: u32,
    gray: u32,
    dark: u32,
    blue: u32,
    palette: BTreeMap<[u8; 3], u32>,
}
impl Display {
    fn open(title: &str, w: u16, h: u16, min: (u16, u16), icons: &[Icon]) -> Result<Self> {
        let (conn, n) = x11rb::connect(None)?;
        let s = &conn.setup().roots[n];
        let cmap = s.default_colormap;
        let alloc = |rgb: [u8; 3]| -> Result<u32> {
            Ok(conn
                .alloc_color(
                    cmap,
                    u16::from(rgb[0]) * 257,
                    u16::from(rgb[1]) * 257,
                    u16::from(rgb[2]) * 257,
                )?
                .reply()?
                .pixel)
        };
        let black = s.black_pixel;
        let white = s.white_pixel;
        let gray = alloc([192; 3])?;
        let dark = alloc([80; 3])?;
        let blue = alloc([0, 0, 128])?;
        let mut palette = BTreeMap::new();
        for icon in icons {
            for rgb in icon.pixels.iter().flatten() {
                if !palette.contains_key(rgb) {
                    palette.insert(*rgb, alloc(*rgb)?);
                }
            }
        }
        let win = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win,
            s.root,
            0,
            0,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            s.root_visual,
            &CreateWindowAux::new().background_pixel(white).event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )?
        .check()?;
        let wp = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wd = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        conn.change_property32(PropMode::REPLACE, win, wp, AtomEnum::ATOM, &[wd])?
            .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title.as_bytes(),
        )?
        .check()?;
        let font = conn.generate_id()?;
        conn.open_font(font, b"fixed")?.check()?;
        let gc = conn.generate_id()?;
        conn.create_gc(
            gc,
            win,
            &CreateGCAux::new()
                .font(font)
                .foreground(black)
                .background(white),
        )?
        .check()?;
        conn.close_font(font)?.check()?;
        let mut normal = [0u32; 18];
        normal[0] = 1 << 4; // PMinSize
        normal[5] = u32::from(min.0);
        normal[6] = u32::from(min.1);
        conn.change_property32(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            &normal,
        )?
        .check()?;
        conn.map_window(win)?.check()?;
        conn.flush()?;
        Ok(Self {
            conn,
            win,
            gc,
            wm_protocols: wp,
            wm_delete: wd,
            w,
            h,
            black,
            white,
            gray,
            dark,
            blue,
            palette,
        })
    }
    fn color(&self, c: u32) -> Result<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(c))?
            .check()?;
        Ok(())
    }
    fn draw_rect(&self, r: Rect, c: u32, fill: bool) -> Result<()> {
        self.color(c)?;
        let r = Rectangle {
            x: r.x,
            y: r.y,
            width: r.w,
            height: r.h,
        };
        if fill {
            self.conn
                .poly_fill_rectangle(self.win, self.gc, &[r])?
                .check()?;
        } else {
            self.conn.poly_rectangle(self.win, self.gc, &[r])?.check()?;
        }
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, c: u32) -> Result<()> {
        let b = s
            .chars()
            .take(120)
            .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
            .collect::<Vec<_>>();
        let mut item = vec![b.len() as u8, 0];
        item.extend(b);
        self.color(c)?;
        self.conn
            .poly_text8(self.win, self.gc, x, y, &item)?
            .check()?;
        Ok(())
    }
    fn icon(&self, icon: &Icon, x: i16, y: i16) -> Result<()> {
        let mut groups: BTreeMap<[u8; 3], Vec<Rectangle>> = BTreeMap::new();
        for iy in 0..icon.height {
            let mut ix = 0;
            while ix < icon.width {
                let col = icon.pixels[iy * icon.width + ix];
                let mut next = ix + 1;
                while next < icon.width && icon.pixels[iy * icon.width + next] == col {
                    next += 1;
                }
                if let Some(rgb) = col {
                    groups.entry(rgb).or_default().push(Rectangle {
                        x: x + ix as i16,
                        y: y + iy as i16,
                        width: (next - ix) as u16,
                        height: 1,
                    });
                }
                ix = next;
            }
        }
        for (rgb, rects) in groups {
            self.color(self.palette[&rgb])?;
            self.conn
                .poly_fill_rectangle(self.win, self.gc, &rects)?
                .check()?;
        }
        Ok(())
    }
}
fn grid(w: u16, h: u16, session: &Session) -> (u16, usize, usize) {
    let cw = session
        .entries
        .iter()
        .map(|a| label(&a.name).len().min(32) as u16 * 6 + 24)
        .max()
        .unwrap_or(90)
        .max(72);
    let cols = usize::from((w / cw).max(1));
    let rows = usize::from(h.saturating_sub(46) / 62).max(1);
    (cw, cols, rows)
}
fn max_offset(w: u16, h: u16, session: &Session) -> usize {
    let (_, cols, rows) = grid(w, h, session);
    session.entries.len().div_ceil(cols).saturating_sub(rows)
}
fn reveal(w: u16, h: u16, session: &Session, selected: usize, offset: &mut usize) {
    let (_, cols, rows) = grid(w, h, session);
    let row = selected / cols;
    if row < *offset {
        *offset = row;
    }
    if row >= *offset + rows {
        *offset = row + 1 - rows;
    }
    *offset = (*offset).min(max_offset(w, h, session));
}
fn cells(w: u16, h: u16, session: &Session, offset: usize) -> Vec<(usize, Rect)> {
    let (cw, cols, rows) = grid(w, h, session);
    (offset * cols..session.entries.len())
        .take(cols * rows)
        .map(|i| {
            let x = (i % cols) as u16 * cw;
            let y = 26 + (i / cols - offset) as u16 * 62;
            (
                i,
                Rect {
                    x: x as i16,
                    y: y as i16,
                    w: cw,
                    h: 62,
                },
            )
        })
        .collect()
}
fn draw(
    d: &Display,
    session: &Session,
    icons: &[Icon],
    menu: &State,
    selected: usize,
    offset: usize,
    status: &str,
) -> Result<()> {
    d.draw_rect(
        Rect {
            x: 0,
            y: 0,
            w: d.w,
            h: d.h,
        },
        d.white,
        true,
    )?;
    for (i, r) in cells(d.w, d.h, session, offset) {
        let icon = &icons[i];
        let x = r.x + (r.w - icon.width as u16) as i16 / 2;
        d.icon(icon, x, r.y + 5)?;
        let text = label(&session.entries[i].name);
        let width = text.len() as u16 * 6;
        let tx = r.x + (r.w.saturating_sub(width) as i16) / 2;
        if i == selected {
            d.draw_rect(
                Rect {
                    x: tx - 2,
                    y: r.y + 41,
                    w: width + 4,
                    h: 17,
                },
                d.blue,
                true,
            )?;
        }
        d.text(
            tx,
            r.y + 53,
            &text,
            if i == selected { d.white } else { d.black },
        )?;
    }
    let y = d.h.saturating_sub(20) as i16;
    d.draw_rect(
        Rect {
            x: 0,
            y,
            w: d.w,
            h: 20,
        },
        d.gray,
        true,
    )?;
    d.draw_rect(
        Rect {
            x: 0,
            y,
            w: d.w,
            h: 20,
        },
        d.dark,
        false,
    )?;
    let last = max_offset(d.w, d.h, session);
    let status_width = if last > 0 {
        d.w.saturating_sub(112)
    } else {
        d.w.saturating_sub(8)
    };
    let shown: String = status.chars().take(usize::from(status_width / 6)).collect();
    d.text(4, y + 14, &shown, d.black)?;
    if last > 0 {
        d.text(
            d.w.saturating_sub(104) as i16,
            y + 14,
            &format!("Scroll {}/{}", offset + 1, last + 1),
            d.black,
        )?;
    }
    d.draw_rect(
        Rect {
            x: 0,
            y: 0,
            w: d.w,
            h: 26,
        },
        d.gray,
        true,
    )?;
    for r in menu.bars() {
        d.draw_rect(r.area, d.dark, false)?;
        d.text(r.area.x + 8, 18, &r.label, d.black)?;
    }
    d.draw_rect(
        Rect {
            x: d.w.saturating_sub(90) as i16,
            y: 1,
            w: 88,
            h: 23,
        },
        d.dark,
        false,
    )?;
    d.text(d.w.saturating_sub(84) as i16, 17, "Settings...", d.black)?;
    for panel in menu.panels() {
        for r in panel {
            d.draw_rect(r.area, d.gray, true)?;
            d.draw_rect(r.area, d.dark, false)?;
            if r.separator {
                d.draw_rect(
                    Rect {
                        x: r.area.x + 4,
                        y: r.area.y + 3,
                        w: r.area.w.saturating_sub(8),
                        h: 1,
                    },
                    d.dark,
                    true,
                )?;
            } else {
                d.text(r.area.x + 6, r.area.y + 16, &r.label, d.black)?;
            }
        }
    }
    d.conn.flush()?;
    Ok(())
}
pub fn run(
    session: Session,
    icons: Vec<Icon>,
    title: &str,
    mut menu: State,
    main_defs: &Defines,
    keyboard_id: i32,
    keyboard: Option<&Path>,
    control: &Path,
    smoke: bool,
) -> Result<()> {
    let w = main_defs.resolve("CPL_DEFDIMW").ok_or("missing width")?;
    let h = main_defs.resolve("CPL_DEFDIMH").ok_or("missing height")?;
    let exit = main_defs.resolve("MENU_EXIT").ok_or("missing exit id")?;
    let min = resize_menu_min::minimum_with_menus(&menu, (300, 110));
    let mut d = Display::open(title, w.max(min.0), h.max(min.1), min, &icons)?;
    let mut selected = 0usize;
    let mut offset = 0usize;
    let mut last_click = None::<(usize, u32)>;
    let mut status = session.entries[0].info.clone();
    draw(&d, &session, &icons, &menu, selected, offset, &status)?;
    if smoke {
        let geometry = d.conn.get_geometry(d.win)?.reply()?;
        println!(
            "CONTROL_PANEL_X11_SMOKE_OK icons={} geometry={}x{}",
            icons.len(),
            geometry.width,
            geometry.height
        );
    } else {
        let mut activate = false;
        loop {
            match d.conn.wait_for_event()? {
                Event::Expose(e) if e.count == 0 => {}
                Event::ConfigureNotify(e) if e.window == d.win => {
                    d.w = e.width;
                    d.h = e.height;
                    reveal(d.w, d.h, &session, selected, &mut offset);
                    last_click = None;
                }
                Event::ButtonPress(e) if matches!(e.detail, 4 | 5) && !menu.is_open() => {
                    offset = if e.detail == 4 {
                        offset.saturating_sub(1)
                    } else {
                        (offset + 1).min(max_offset(d.w, d.h, &session))
                    };
                    last_click = None;
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    if !menu.is_open()
                        && e.event_y < 26
                        && e.event_x >= d.w.saturating_sub(90) as i16
                    {
                        modern_window(0)?;
                        continue;
                    }
                    let open = menu.is_open();
                    let action = menu.click(e.event_x, e.event_y);
                    if let Action::Command(symbol) = action {
                        if main_defs.resolve(&symbol) == Some(exit) {
                            break;
                        }
                        status = format!("{}: help viewer not connected", symbol);
                    } else if !open && e.event_y >= 26 {
                        if let Some((i, _)) = cells(d.w, d.h, &session, offset)
                            .into_iter()
                            .find(|(_, r)| r.contains(e.event_x, e.event_y))
                        {
                            selected = i;
                            status = session.entries[i].info.clone();
                            if last_click
                                .is_some_and(|(last, t)| last == i && e.time.wrapping_sub(t) <= 500)
                            {
                                activate = true;
                                last_click = None;
                            } else {
                                last_click = Some((i, e.time));
                            }
                        }
                    }
                }
                Event::KeyPress(e) => {
                    let keys = d.conn.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    match keys.first().copied().unwrap_or(0) {
                        0xff1b => {
                            if menu.is_open() {
                                menu.close()
                            } else {
                                break;
                            }
                        }
                        0xff0d => activate = true,
                        0xff51 => selected = selected.saturating_sub(1),
                        0xff53 => selected = (selected + 1).min(session.entries.len() - 1),
                        0xff52 => selected = selected.saturating_sub(grid(d.w, d.h, &session).1),
                        0xff54 => {
                            selected = (selected + grid(d.w, d.h, &session).1)
                                .min(session.entries.len() - 1)
                        }
                        _ => {}
                    }
                    reveal(d.w, d.h, &session, selected, &mut offset);
                    status = session.entries[selected].info.clone();
                }
                Event::ClientMessage(e)
                    if e.type_ == d.wm_protocols && e.data.as_data32()[0] == d.wm_delete =>
                {
                    break
                }
                Event::DestroyNotify(e) if e.window == d.win => {
                    session.finish()?;
                    return Ok(());
                }
                _ => {}
            }
            if activate {
                let child = session.launch(selected)?;
                println!(
                    "CPL_ORIGINAL_DBLCLK child={} icon={} help={}",
                    child,
                    session.entries[selected].id.icon,
                    session.entries[selected].help_context
                );
                if child == keyboard_id {
                    if let Some(exe) = keyboard {
                        // Explicit local binary and separate argv, no shell. Modal wait.
                        let rc = Command::new(exe)
                            .arg(control.join("CONTROL.H"))
                            .arg(control.join("messages/usa/CONTROL.RC"))
                            .arg("--x11")
                            .status()?;
                        status = format!(
                            "{}: exit status {}",
                            label(&session.entries[selected].name),
                            rc
                        );
                    } else {
                        status = "Keyboard local executable not supplied".into();
                    }
                } else {
                    status = format!(
                        "{}: applet handler not connected",
                        label(&session.entries[selected].name)
                    );
                }
                activate = false;
            }
            draw(&d, &session, &icons, &menu, selected, offset, &status)?;
        }
    }
    d.conn.free_gc(d.gc)?.check()?;
    d.conn.destroy_window(d.win)?.check()?;
    d.conn.flush()?;
    session.finish()?;
    Ok(())
}

use crate::control_panel_modern as modern;
#[derive(Clone, Copy)]
enum SettingAction {
    Tab(usize),
    Refresh,
    Next,
    Prev,
    Apply,
    Radio,
    Vol(i32),
    Key(usize),
    Save,
    Defaults,
    Exit,
}
struct Settings {
    tab: usize,
    rows: Vec<String>,
    choices: Vec<(String, String)>,
    selected: usize,
    radio: Option<bool>,
    sound: Option<(&'static str, u32)>,
    keys: Vec<String>,
    capture: Option<usize>,
    status: String,
}
impl Settings {
    fn new(tab: usize) -> Self {
        let (keys, status) = match modern::load_keys() {
            Ok(k) => (k, String::new()),
            Err(e) => (modern::keys_defaults(), e),
        };
        let mut s = Self {
            tab,
            rows: vec![],
            choices: vec![],
            selected: 0,
            radio: None,
            sound: None,
            keys,
            capture: None,
            status,
        };
        s.refresh();
        s
    }
    fn refresh(&mut self) {
        self.rows.clear();
        self.choices.clear();
        self.radio = None;
        self.sound = None;
        match self.tab {
            0 => {
                match modern::call(
                    "nmcli",
                    &[
                        "-t",
                        "-f",
                        "DEVICE,TYPE,STATE,CONNECTION",
                        "device",
                        "status",
                    ],
                    2,
                ) {
                    Ok(raw) => {
                        let devices = modern::network_devices(&raw);
                        self.rows.extend(
                            devices
                                .iter()
                                .take(6)
                                .map(|v| format!("{}: {} / {} ({})", v[0], v[1], v[2], v[3])),
                        );
                        if devices.iter().any(|v| v[1] == "wifi") {
                            self.radio = modern::call("nmcli", &["radio", "wifi"], 2)
                                .ok()
                                .and_then(|s| match s.trim() {
                                    "enabled" => Some(true),
                                    "disabled" => Some(false),
                                    _ => None,
                                });
                            self.rows.push(format!(
                                "Wi-Fi radio: {}",
                                match self.radio {
                                    Some(true) => "On",
                                    Some(false) => "Off",
                                    None => "Unavailable",
                                }
                            ));
                            self.choices = modern::call(
                                "nmcli",
                                &["-t", "-f", "UUID,TYPE,NAME", "connection", "show"],
                                2,
                            )
                            .ok()
                            .map(|s| modern::profiles(&s))
                            .unwrap_or_default();
                            if self.choices.is_empty() {
                                self.rows.push("No saved Wi-Fi profiles available".into());
                            }
                        } else {
                            self.rows
                                .push("Wi-Fi hardware not reported; Ethernet may work.".into());
                        }
                    }
                    Err(_) => {
                        self.rows
                            .push("NetworkManager unavailable; interfaces only:".into());
                        if let Ok(entries) = std::fs::read_dir("/sys/class/net") {
                            for e in entries.flatten().take(6) {
                                let name = e.file_name().to_string_lossy().into_owned();
                                let state = std::fs::read_to_string(e.path().join("operstate"))
                                    .unwrap_or_else(|_| "?".into());
                                self.rows.push(format!("{name}: {}", state.trim()));
                            }
                        }
                    }
                }
            }
            1 => {
                if let Ok(raw) = modern::call("xrandr", &["--query"], 2) {
                    let modes = modern::display_modes(&raw);
                    self.rows.extend(
                        modes
                            .iter()
                            .filter(|m| m.2)
                            .take(6)
                            .map(|m| format!("Current: {} {}", m.0, m.1)),
                    );
                    self.choices = modes.into_iter().map(|(o, m, _)| (o, m)).collect();
                    if self.choices.is_empty() {
                        self.rows.push("No selectable RandR modes".into());
                    }
                } else {
                    self.rows.push("RandR unavailable".into());
                }
            }
            2 => {
                for (exe, args) in [
                    ("pactl", &["get-sink-volume", "@DEFAULT_SINK@"][..]),
                    ("amixer", &["get", "Master"][..]),
                ] {
                    if let Ok(raw) = modern::call(exe, args, 2) {
                        if let Some(v) = modern::volume(&raw) {
                            self.sound = Some((exe, v));
                            break;
                        }
                    }
                }
                if let Some((exe, v)) = self.sound {
                    self.rows.push(format!("{} volume: {}%", exe, v));
                } else {
                    self.rows.push("No supported default audio mixer".into());
                }
            }
            3 => {
                self.rows
                    .push("Click a shortcut, then press its new combination.".into());
                let map = std::env::var_os("WINUI_LAUNCH_MAP")
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .unwrap_or_default();
                let launcher = |action: &str| {
                    if map.lines().any(|l| l.split('\t').next() == Some(action)) {
                        "configured"
                    } else {
                        "unavailable"
                    }
                };
                self.rows.push(format!(
                    "Terminal {}, Settings {}",
                    launcher("terminal"),
                    launcher("settings")
                ));
            }
            _ => self.rows = modern::memory(),
        }
        self.selected = self.selected.min(self.choices.len().saturating_sub(1));
    }
    fn action(&mut self, a: SettingAction) -> bool {
        match a {
            SettingAction::Tab(t) => {
                self.tab = t;
                self.selected = 0;
                self.capture = None;
                self.status.clear();
                self.refresh();
            }
            SettingAction::Refresh => {
                self.status.clear();
                self.refresh();
            }
            SettingAction::Next => {
                self.selected = (self.selected + 1).min(self.choices.len().saturating_sub(1))
            }
            SettingAction::Prev => self.selected = self.selected.saturating_sub(1),
            SettingAction::Apply => {
                if let Some((id, name)) = self.choices.get(self.selected) {
                    let result = if self.tab == 0 && self.radio == Some(true) {
                        modern::call(
                            "nmcli",
                            &["--wait", "8", "connection", "up", "uuid", id],
                            10,
                        )
                    } else if self.tab == 1 {
                        modern::call("xrandr", &["--output", id, "--mode", name], 3)
                    } else {
                        Err("Action unavailable".into())
                    };
                    self.status = result
                        .map(|_| "Command completed; refreshed actual status".into())
                        .unwrap_or_else(|e| e);
                    self.refresh();
                }
            }
            SettingAction::Radio => {
                if let Some(on) = self.radio {
                    self.status = modern::call(
                        "nmcli",
                        &["radio", "wifi", if on { "off" } else { "on" }],
                        3,
                    )
                    .map(|_| "Radio request completed".into())
                    .unwrap_or_else(|e| e);
                    self.refresh();
                }
            }
            SettingAction::Vol(n) => {
                if let Some((exe, v)) = self.sound {
                    let target = format!("{}%", (v as i32 + n).clamp(0, 100));
                    let args = if exe == "pactl" {
                        ["set-sink-volume", "@DEFAULT_SINK@", &target]
                    } else {
                        ["sset", "Master", &target]
                    };
                    self.status = modern::call(exe, &args, 3)
                        .map(|_| "Volume request completed".into())
                        .unwrap_or_else(|e| e);
                    self.refresh();
                }
            }
            SettingAction::Key(i) => {
                self.capture = Some(i);
                self.status = "Press new shortcut (Esc cancels)".into();
            }
            SettingAction::Defaults => {
                self.keys = modern::keys_defaults();
                self.capture = None;
                self.status = "Defaults selected; Save to apply".into();
            }
            SettingAction::Save => {
                self.status = modern::save_keys(&self.keys)
                    .map(|_| "Saved; requesting WM reload".into())
                    .unwrap_or_else(|e| e);
                self.capture = None;
            }
            SettingAction::Exit => return false,
        }
        true
    }
}
fn setting_button(
    d: &Display,
    buttons: &mut Vec<(Rect, SettingAction)>,
    x: i16,
    y: i16,
    w: u16,
    label: &str,
    a: SettingAction,
) -> Result<()> {
    let r = Rect { x, y, w, h: 22 };
    d.draw_rect(r, d.gray, true)?;
    d.draw_rect(r, d.dark, false)?;
    d.draw_rect(
        Rect {
            x: x + 1,
            y: y + 1,
            w: w - 2,
            h: 1,
        },
        d.white,
        true,
    )?;
    d.text(x + 5, y + 15, label, d.black)?;
    buttons.push((r, a));
    Ok(())
}
fn settings_draw(d: &Display, s: &Settings) -> Result<Vec<(Rect, SettingAction)>> {
    d.draw_rect(
        Rect {
            x: 0,
            y: 0,
            w: d.w,
            h: d.h,
        },
        d.gray,
        true,
    )?;
    let mut bs = Vec::new();
    let panel_width = d.w.saturating_sub(16);
    let panel_bottom = d.h.saturating_sub(68);
    let tab_step = (d.w.saturating_sub(31) / 5).max(60);
    let choice_y = panel_bottom.saturating_sub(56) as i16;
    let action_y = panel_bottom.saturating_sub(40) as i16;
    let right = d.w.saturating_sub(222) as i16;
    for (i, t) in ["Network", "Display", "Sound", "Shortcuts", "System"]
        .iter()
        .enumerate()
    {
        setting_button(
            d,
            &mut bs,
            8 + i as i16 * tab_step as i16,
            8,
            tab_step - 3,
            t,
            SettingAction::Tab(i),
        )?;
    }
    d.draw_rect(
        Rect {
            x: 8,
            y: 38,
            w: panel_width,
            h: panel_bottom.saturating_sub(38),
        },
        d.white,
        true,
    )?;
    d.draw_rect(
        Rect {
            x: 8,
            y: 38,
            w: panel_width,
            h: panel_bottom.saturating_sub(38),
        },
        d.dark,
        false,
    )?;
    for (i, line) in s.rows.iter().take(8).enumerate() {
        let shown: String = line
            .chars()
            .take(usize::from(d.w.saturating_sub(32) / 6))
            .collect();
        d.text(16, 56 + i as i16 * 18, &shown, d.black)?;
    }
    if s.tab <= 1 {
        if let Some((id, name)) = s.choices.get(s.selected) {
            d.text(
                16,
                choice_y,
                &format!(
                    "{} / {}: {}",
                    s.selected + 1,
                    s.choices.len(),
                    if s.tab == 0 {
                        name.clone()
                    } else {
                        format!("{id} {name}")
                    }
                ),
                d.black,
            )?;
            setting_button(
                d,
                &mut bs,
                16,
                action_y,
                80,
                "Previous",
                SettingAction::Prev,
            )?;
            setting_button(d, &mut bs, 100, action_y, 62, "Next", SettingAction::Next)?;
            if s.tab == 1 || s.radio == Some(true) {
                setting_button(
                    d,
                    &mut bs,
                    168,
                    action_y,
                    110,
                    if s.tab == 0 { "Connect" } else { "Apply mode" },
                    SettingAction::Apply,
                )?;
            }
        }
        if let Some(on) = s.radio {
            setting_button(
                d,
                &mut bs,
                right,
                action_y,
                190,
                if on {
                    "Turn Wi-Fi off"
                } else {
                    "Turn Wi-Fi on"
                },
                SettingAction::Radio,
            )?;
        }
    }
    if s.tab == 2 && s.sound.is_some() {
        setting_button(
            d,
            &mut bs,
            16,
            100,
            100,
            "Volume -5%",
            SettingAction::Vol(-5),
        )?;
        setting_button(
            d,
            &mut bs,
            120,
            100,
            100,
            "Volume +5%",
            SettingAction::Vol(5),
        )?;
    }
    if s.tab == 3 {
        for (i, (name, key)) in modern::DEFAULTS
            .iter()
            .zip(&s.keys)
            .map(|((n, _), k)| (n, k))
            .enumerate()
        {
            setting_button(
                d,
                &mut bs,
                16,
                90 + i as i16 * 24,
                d.w.saturating_sub(236),
                &format!(
                    "{name}: {}",
                    if s.capture == Some(i) {
                        "<press key>"
                    } else {
                        key
                    }
                ),
                SettingAction::Key(i),
            )?;
        }
        setting_button(
            d,
            &mut bs,
            d.w.saturating_sub(212) as i16,
            90,
            95,
            "Defaults",
            SettingAction::Defaults,
        )?;
        setting_button(
            d,
            &mut bs,
            d.w.saturating_sub(212) as i16,
            114,
            95,
            "Save",
            SettingAction::Save,
        )?;
    }
    let status: String = s
        .status
        .chars()
        .take(usize::from(d.w.saturating_sub(20) / 6))
        .collect();
    d.text(10, d.h.saturating_sub(48) as i16, &status, d.black)?;
    let footer_y = d.h.saturating_sub(32) as i16;
    setting_button(
        d,
        &mut bs,
        8,
        footer_y,
        95,
        "Refresh",
        SettingAction::Refresh,
    )?;
    setting_button(
        d,
        &mut bs,
        d.w.saturating_sub(108) as i16,
        footer_y,
        100,
        "Close",
        SettingAction::Exit,
    )?;
    d.conn.flush()?;
    Ok(bs)
}
pub fn modern_window(tab: usize) -> Result<()> {
    let mut d = Display::open("Control Panel - Settings", 536, 352, (500, 352), &[])?;
    let mut s = Settings::new(tab);
    let mut bs = settings_draw(&d, &s)?;
    loop {
        match d.conn.wait_for_event()? {
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some((_, a)) = bs.iter().find(|(r, _)| r.contains(e.event_x, e.event_y)) {
                    let a = *a;
                    if !s.action(a) {
                        break;
                    }
                    if matches!(a, SettingAction::Save) && s.status.starts_with("Saved") {
                        let root = d.conn.get_geometry(d.win)?.reply()?.root;
                        let atom = d
                            .conn
                            .intern_atom(false, b"_WINUI_RELOAD_BINDINGS")?
                            .reply()?
                            .atom;
                        d.conn
                            .change_property32(
                                PropMode::REPLACE,
                                root,
                                atom,
                                AtomEnum::CARDINAL,
                                &[e.time],
                            )?
                            .check()?;
                    }
                }
            }
            Event::KeyPress(e) => {
                let k = d
                    .conn
                    .get_keyboard_mapping(e.detail, 1)?
                    .reply()?
                    .keysyms
                    .first()
                    .copied()
                    .unwrap_or(0);
                if k == 0xff1b && s.capture.is_none() {
                    break;
                }
                if let Some(i) = s.capture {
                    if k == 0xff1b && u16::from(e.state) & (1 | 4 | 8 | 64) == 0 {
                        s.capture = None;
                        s.status = "Cancelled".into();
                    } else {
                        let named = match k {
                            0xff0d => Some("Return"),
                            0xff09 => Some("Tab"),
                            0xff1b => Some("Escape"),
                            0xff51 => Some("Left"),
                            0xff52 => Some("Up"),
                            0xff53 => Some("Right"),
                            0xff54 => Some("Down"),
                            0xff50 => Some("Home"),
                            0xff57 => Some("End"),
                            0xff55 => Some("PageUp"),
                            0xff56 => Some("PageDown"),
                            0xff63 => Some("Insert"),
                            0xffff => Some("Delete"),
                            32 => Some("Space"),
                            _ => None,
                        };
                        let kname = if let Some(n) = named {
                            n.to_string()
                        } else if (0xffbe..=0xffd5).contains(&k) {
                            format!("F{}", k - 0xffbe + 1)
                        } else if char::from_u32(k).is_some_and(|c| c.is_ascii_alphanumeric()) {
                            char::from_u32(k).unwrap().to_string()
                        } else {
                            continue;
                        };
                        let masks = u16::from(e.state);
                        let mut parts = vec![];
                        for (mask, name) in [(4, "Ctrl"), (8, "Alt"), (1, "Shift"), (64, "Super")] {
                            if masks & mask != 0 {
                                parts.push(name);
                            }
                        }
                        parts.push(&kname);
                        if let Some(key) = modern::key(&parts.join("+")) {
                            if s.keys
                                .iter()
                                .enumerate()
                                .any(|(j, k)| j != i && modern::key(k).as_ref() == Some(&key))
                            {
                                s.status = "Shortcut already in use".into();
                            } else {
                                s.keys[i] = key;
                                s.capture = None;
                                s.status = "Modified; Save to apply".into();
                            }
                        } else {
                            s.status = "Use at least one modifier".into();
                        }
                    }
                }
            }
            Event::ClientMessage(e)
                if e.type_ == d.wm_protocols && e.data.as_data32()[0] == d.wm_delete =>
            {
                break
            }
            Event::DestroyNotify(e) if e.window == d.win => return Ok(()),
            Event::ConfigureNotify(e) if e.window == d.win => {
                d.w = e.width;
                d.h = e.height;
            }
            Event::Expose(_) => {}
            _ => continue,
        }
        bs = settings_draw(&d, &s)?;
    }
    d.conn.destroy_window(d.win)?.check()?;
    d.conn.flush()?;
    Ok(())
}
