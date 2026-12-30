use crate::abi::Defines;
use crate::model::{Action, Rect, State, BAR_H};
use crate::resource::Menu;
use std::error::Error;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeGCAux, ConnectionExt, CreateGCAux, CreateWindowAux, EventMask, PropMode,
    Rectangle, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::COPY_DEPTH_FROM_PARENT;

type R<T> = Result<T, Box<dyn Error>>;
struct Palette {
    body: u32,
    panel: u32,
    ink: u32,
    disabled: u32,
    border: u32,
}
struct Display {
    conn: RustConnection,
    window: u32,
    gc: u32,
    wm_protocols: u32,
    wm_delete: u32,
    width: u16,
    height: u16,
    colors: Palette,
}
fn allocate(conn: &RustConnection, cmap: u32, r: u16, g: u16, b: u16) -> R<u32> {
    Ok(conn.alloc_color(cmap, r, g, b)?.reply()?.pixel)
}
fn rect(r: Rect) -> Rectangle {
    Rectangle {
        x: r.x,
        y: r.y,
        width: r.w,
        height: r.h,
    }
}
impl Display {
    fn connect(title: &str) -> R<Self> {
        Self::connect_size(title, None)
    }
    fn connect_size(title: &str, size: Option<(u16, u16)>) -> R<Self> {
        let (conn, n) = x11rb::connect(None)?;
        let s = &conn.setup().roots[n];
        let (root, visual, black, cmap) =
            (s.root, s.root_visual, s.black_pixel, s.default_colormap);
        let width = size
            .map(|v| v.0)
            .unwrap_or(s.width_in_pixels.min(800).max(100));
        let height = size
            .map(|v| v.1)
            .unwrap_or(s.height_in_pixels.min(500).max(100));
        let colors = Palette {
            body: allocate(&conn, cmap, 0xb000, 0xb000, 0xb000)?,
            panel: allocate(&conn, cmap, 0xd800, 0xd800, 0xd800)?,
            ink: black,
            disabled: allocate(&conn, cmap, 0x7800, 0x7800, 0x7800)?,
            border: allocate(&conn, cmap, 0x5500, 0x5500, 0x5500)?,
        };
        let window = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            width,
            height,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .background_pixel(colors.body)
                .event_mask(
                    EventMask::EXPOSURE
                        | EventMask::BUTTON_PRESS
                        | EventMask::KEY_PRESS
                        | EventMask::STRUCTURE_NOTIFY,
                ),
        )?
        .check()?;
        let wm_protocols = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wm_delete = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete],
        )?
        .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            window,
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
            window,
            &CreateGCAux::new()
                .font(font)
                .foreground(black)
                .background(colors.panel),
        )?
        .check()?;
        conn.close_font(font)?.check()?;
        // Resource dialogs have a fixed control grid. Keep them fixed instead
        // of allowing a larger empty client or clipping their controls.
        if size.is_some() {
            let normal = conn.intern_atom(false, b"WM_NORMAL_HINTS")?.reply()?.atom;
            let kind = conn.intern_atom(false, b"WM_SIZE_HINTS")?.reply()?.atom;
            let mut hints = [0u32; 18];
            hints[0] = (1 << 4) | (1 << 5);
            hints[5] = u32::from(width);
            hints[6] = u32::from(height);
            hints[7] = hints[5];
            hints[8] = hints[6];
            conn.change_property32(PropMode::REPLACE, window, normal, kind, &hints)?
                .check()?;
        }
        conn.map_window(window)?.check()?;
        conn.flush()?;
        Ok(Self {
            conn,
            window,
            gc,
            wm_protocols,
            wm_delete,
            width,
            height,
            colors,
        })
    }
    fn fill(&self, r: Rect, pixel: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        self.conn
            .poly_fill_rectangle(self.window, self.gc, &[rect(r)])?
            .check()?;
        Ok(())
    }
    fn outline(&self, r: Rect) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.colors.border))?
            .check()?;
        self.conn
            .poly_rectangle(self.window, self.gc, &[rect(r)])?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, label: &str, pixel: u32) -> R<()> {
        let bytes: Vec<u8> = label
            .chars()
            .map(|c| if c as u32 <= 255 { c as u8 } else { b'?' })
            .take(255)
            .collect();
        // poly_text8 uses X11's text-item encoding, without filling the
        // background; one item at most 254 bytes (255 is a font-change marker).
        let bytes = &bytes[..bytes.len().min(254)];
        let mut item = Vec::with_capacity(bytes.len() + 2);
        item.push(bytes.len() as u8);
        item.push(0);
        item.extend_from_slice(bytes);
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        self.conn
            .poly_text8(self.window, self.gc, x, y, &item)?
            .check()?;
        Ok(())
    }
    fn draw(&self, state: &State) -> R<()> {
        self.fill(
            Rect {
                x: 0,
                y: 0,
                w: self.width,
                h: self.height,
            },
            self.colors.body,
        )?;
        self.fill(
            Rect {
                x: 0,
                y: 0,
                w: self.width,
                h: BAR_H,
            },
            self.colors.panel,
        )?;
        for row in state.bars() {
            self.outline(row.area)?;
            self.text(row.area.x + 9, row.area.y + 18, &row.label, self.colors.ink)?;
        }
        for panel in state.panels() {
            for row in panel {
                self.fill(row.area, self.colors.panel)?;
                self.outline(row.area)?;
                if row.separator {
                    self.fill(
                        Rect {
                            x: row.area.x + 4,
                            y: row.area.y + 3,
                            w: row.area.w.saturating_sub(8),
                            h: 1,
                        },
                        self.colors.border,
                    )?;
                } else {
                    self.text(
                        row.area.x + 7,
                        row.area.y + 16,
                        &row.label,
                        if row.enabled {
                            self.colors.ink
                        } else {
                            self.colors.disabled
                        },
                    )?;
                    if row.submenu {
                        self.text(
                            row.area.x + row.area.w.saturating_sub(12) as i16,
                            row.area.y + 16,
                            ">",
                            self.colors.ink,
                        )?;
                    }
                }
            }
        }
        self.conn.flush()?;
        Ok(())
    }
    fn escape(&self, keycode: u8) -> R<bool> {
        let r = self.conn.get_keyboard_mapping(keycode, 1)?.reply()?;
        Ok(r.keysyms.contains(&0xff1b))
    }
    fn close(self) -> R<()> {
        self.conn.free_gc(self.gc)?.check()?;
        self.conn.destroy_window(self.window)?.check()?;
        self.conn.flush()?;
        Ok(())
    }
}
pub fn run(menu: Menu, ids: Defines, smoke: bool) -> R<()> {
    run_with(menu, ids, smoke, |_| Ok(false))
}

pub fn run_with<F>(menu: Menu, ids: Defines, smoke: bool, mut handler: F) -> R<()>
where
    F: FnMut(crate::abi::MenuMessage) -> R<bool>,
{
    let mut state = State::new(menu);
    let mut d = Display::connect("Win31 Linux: native resource probe")?;
    d.draw(&state)?;
    if smoke {
        let g = d.conn.get_geometry(d.window)?.reply()?;
        if g.width == 0 || g.height == 0 {
            return Err("invalid X11 geometry".into());
        }
        println!("X11_SMOKE_OK window={}x{}", g.width, g.height);
        return d.close();
    }
    loop {
        match d.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => d.draw(&state)?,
            Event::ConfigureNotify(e) if e.window == d.window => {
                d.width = e.width;
                d.height = e.height;
                d.draw(&state)?;
            }
            Event::ButtonPress(e) => {
                let a = state.click(e.event_x, e.event_y);
                match a {
                    Action::Command(c) => {
                        let message = ids.message(&c);
                        let handled = if let Some(m) = message {
                            handler(m)?
                        } else {
                            false
                        };
                        if !handled {
                            println!("resource command: {c}, WM_COMMAND={message:?} (handler not attached)");
                        }
                        d.draw(&state)?;
                    }
                    Action::Redraw => d.draw(&state)?,
                    Action::None => {}
                }
            }
            Event::KeyPress(e) if d.escape(e.detail)? => {
                if state.is_open() {
                    state.close();
                    d.draw(&state)?;
                } else {
                    break;
                }
            }
            Event::ClientMessage(e)
                if e.type_ == d.wm_protocols && e.data.as_data32()[0] == d.wm_delete =>
            {
                break
            }
            Event::DestroyNotify(e) if e.window == d.window => return Ok(()),
            _ => {}
        }
    }
    d.close()
}

pub fn run_chooser(
    dialog: crate::dialog::Dialog,
    defs: Defines,
    ids: crate::chooser_types::ChooserIds,
    smoke: bool,
    state: impl Fn(&[u16]) -> crate::chooser_types::Snapshot,
) -> R<()> {
    use crate::model::label as display_label;
    let bounds = |r: &crate::dialog::DluRect| Rect {
        x: r.x * 2,
        y: r.y * 2,
        w: r.w * 2,
        h: r.h * 2,
    };
    let mut d = Display::connect_size(
        &dialog.caption,
        Some((dialog.rect.w * 2, dialog.rect.h * 2)),
    )?;
    let mut commands = Vec::new();
    let mut s = state(&commands);
    let id = |c: &crate::dialog::Control| defs.resolve(&c.id).or_else(|| c.id.parse::<u16>().ok());
    let enabled = |c: &crate::dialog::Control, s: &crate::chooser_types::Snapshot| {
        let k = id(c);
        (k != Some(ids.group) || s.group_enabled) && (k != Some(ids.item) || s.item_enabled)
    };
    let draw = |d: &Display, s: &crate::chooser_types::Snapshot| -> R<()> {
        d.fill(
            Rect {
                x: 0,
                y: 0,
                w: d.width,
                h: d.height,
            },
            d.colors.panel,
        )?;
        for c in &dialog.controls {
            let r = bounds(&c.rect);
            let fg = if enabled(c, s) {
                d.colors.ink
            } else {
                d.colors.disabled
            };
            let label = display_label(&c.label);
            if c.style.contains("BS_GROUPBOX") {
                let mut box_r = r;
                box_r.y += 7;
                box_r.h = box_r.h.saturating_sub(7);
                d.outline(box_r)?;
                d.fill(
                    Rect {
                        x: r.x + 5,
                        y: r.y,
                        w: (label.len() as u16 * 6 + 4).min(r.w.saturating_sub(10)),
                        h: 13,
                    },
                    d.colors.panel,
                )?;
                d.text(r.x + 7, r.y + 10, &label, fg)?;
            } else if c.style.contains("RADIOBUTTON") {
                let a = x11rb::protocol::xproto::Arc {
                    x: r.x + 2,
                    y: r.y + 2,
                    width: 11,
                    height: 11,
                    angle1: 0,
                    angle2: 23040,
                };
                d.conn
                    .change_gc(d.gc, &ChangeGCAux::new().foreground(fg))?
                    .check()?;
                d.conn.poly_arc(d.window, d.gc, &[a])?.check()?;
                if id(c).is_some() && id(c) == s.checked {
                    let dot = x11rb::protocol::xproto::Arc {
                        x: a.x + 3,
                        y: a.y + 3,
                        width: 5,
                        height: 5,
                        ..a
                    };
                    d.conn.poly_fill_arc(d.window, d.gc, &[dot])?.check()?;
                }
                d.text(r.x + 17, r.y + 12, &label, fg)?;
            } else {
                d.outline(r)?;
                d.text(
                    r.x + ((r.w as i16 - label.len() as i16 * 6) / 2).max(2),
                    r.y + (r.h as i16 + 8) / 2,
                    &label,
                    fg,
                )?;
            }
        }
        d.conn.flush()?;
        Ok(())
    };
    draw(&d, &s)?;
    if smoke {
        let geo = d.conn.get_geometry(d.window)?.reply()?;
        let steps = state(&[ids.group, 1]);
        if steps.dialog_result != Some(true) || steps.selection != ids.type_group {
            return Err("original handler result mismatch".into());
        }
        draw(&d, &steps)?;
        println!(
            "X11_ORIGINAL_DIALOG_OK controls={} geometry={}x{}",
            dialog.controls.len(),
            geo.width,
            geo.height
        );
        return d.close();
    }
    loop {
        match d.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => draw(&d, &s)?,
            Event::ConfigureNotify(e) if e.window == d.window => {
                d.width = e.width;
                d.height = e.height;
                draw(&d, &s)?;
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some(c) = dialog.controls.iter().rev().find(|c| {
                    let r = bounds(&c.rect);
                    !c.style.contains("BS_GROUPBOX")
                        && enabled(c, &s)
                        && e.event_x >= r.x
                        && e.event_y >= r.y
                        && e.event_x < r.x + r.w as i16
                        && e.event_y < r.y + r.h as i16
                }) {
                    if let Some(id) = id(c) {
                        if commands.len() >= 128 {
                            return Err("local proof command limit".into());
                        }
                        commands.push(id);
                        s = state(&commands);
                        println!("Original handler: {:?}", s);
                        draw(&d, &s)?;
                        if s.dialog_result.is_some() {
                            break;
                        }
                    }
                }
            }
            Event::KeyPress(e) if d.escape(e.detail)? => {
                println!("Original handler: {:?}", state(&[2]));
                break;
            }
            Event::ClientMessage(e)
                if e.type_ == d.wm_protocols && e.data.as_data32()[0] == d.wm_delete =>
            {
                break
            }
            Event::DestroyNotify(e) if e.window == d.window => return Ok(()),
            _ => {}
        }
    }
    d.close()
}
