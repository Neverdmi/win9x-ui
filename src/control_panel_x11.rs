//! Native X11 window showing the original applet registry resources.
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
    fn open(title: &str, w: u16, h: u16, icons: &[Icon]) -> Result<Self> {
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
fn cells(w: u16, h: u16, session: &Session) -> Vec<Rect> {
    let cw = session
        .entries
        .iter()
        .map(|a| label(&a.name).len().min(32) as u16 * 6 + 24)
        .max()
        .unwrap_or(90)
        .max(72);
    let cols = (w / cw).max(1);
    let ch = 62u16;
    (0..session.entries.len())
        .filter_map(|i| {
            let x = (i as u16 % cols) * cw;
            let y = 26 + i as u16 / cols * ch;
            (y + ch <= h.saturating_sub(20)).then_some(Rect {
                x: x as i16,
                y: y as i16,
                w: cw,
                h: ch,
            })
        })
        .collect()
}
fn draw(
    d: &Display,
    session: &Session,
    icons: &[Icon],
    menu: &State,
    selected: usize,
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
    for (i, r) in cells(d.w, d.h, session).iter().enumerate() {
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
    d.text(4, y + 14, status, d.black)?;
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
    let mut d = Display::open(title, w, h, &icons)?;
    let mut selected = 0usize;
    let mut last_click = None::<(usize, u32)>;
    let mut status = session.entries[0].info.clone();
    draw(&d, &session, &icons, &menu, selected, &status)?;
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
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    let open = menu.is_open();
                    let action = menu.click(e.event_x, e.event_y);
                    if let Action::Command(symbol) = action {
                        if main_defs.resolve(&symbol) == Some(exit) {
                            break;
                        }
                        status = format!("{}: help viewer not connected", symbol);
                    } else if !open && e.event_y >= 26 {
                        if let Some(i) = cells(d.w, d.h, &session)
                            .iter()
                            .position(|r| r.contains(e.event_x, e.event_y))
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
                        _ => {}
                    }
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
            draw(&d, &session, &icons, &menu, selected, &status)?;
        }
    }
    d.conn.free_gc(d.gc)?.check()?;
    d.conn.destroy_window(d.win)?.check()?;
    d.conn.flush()?;
    session.finish()?;
    Ok(())
}
