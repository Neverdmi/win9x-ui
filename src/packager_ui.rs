//! Native X11 drawing and input helpers for these local accessory adapters.
use std::error::Error;
use win31_linux::abi::Defines;
use win31_linux::dialog::{Control, Dialog};
use win31_linux::model::{label, Rect, State, BAR_H};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::COPY_DEPTH_FROM_PARENT;
pub type R<T> = Result<T, Box<dyn Error>>;
pub struct Window {
    pub conn: RustConnection,
    pub xid: u32,
    pub gc: u32,
    pub wm_protocols: u32,
    pub wm_delete: u32,
    pub w: u16,
    pub h: u16,
    pub bg: u32,
    pub white: u32,
    pub ink: u32,
    pub muted: u32,
    pub highlight: u32,
}
impl Window {
    pub fn new(title: &str, size: (u16, u16), parent: Option<u32>) -> R<Self> {
        Self::new_with_minimum(title, size, parent, None)
    }
    /// Modal resource dialogs are fixed; main windows may provide a usable minimum.
    pub fn new_with_minimum(
        title: &str,
        size: (u16, u16),
        parent: Option<u32>,
        minimum: Option<(u16, u16)>,
    ) -> R<Self> {
        let (conn, n) = x11rb::connect(None)?;
        let s = &conn.setup().roots[n];
        let (root, visual, cmap, ink, white) = (
            s.root,
            s.root_visual,
            s.default_colormap,
            s.black_pixel,
            s.white_pixel,
        );
        let w = size.0.min(s.width_in_pixels);
        let h = size.1.min(s.height_in_pixels);
        let bg = conn
            .alloc_color(cmap, 0xc000, 0xc000, 0xc000)?
            .reply()?
            .pixel;
        let muted = conn
            .alloc_color(cmap, 0x7000, 0x7000, 0x7000)?
            .reply()?
            .pixel;
        let highlight = conn.alloc_color(cmap, 0, 0, 0x9000)?.reply()?.pixel;
        let xid = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            xid,
            root,
            0,
            0,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new().background_pixel(bg).event_mask(
                EventMask::EXPOSURE
                    | EventMask::KEY_PRESS
                    | EventMask::BUTTON_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )?
        .check()?;
        let wm_protocols = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wm_delete = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        conn.change_property32(
            PropMode::REPLACE,
            xid,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete],
        )?
        .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            xid,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title.as_bytes(),
        )?
        .check()?;
        if let Some(p) = parent {
            conn.change_property32(
                PropMode::REPLACE,
                xid,
                AtomEnum::WM_TRANSIENT_FOR,
                AtomEnum::WINDOW,
                &[p],
            )?
            .check()?;
            let state = conn.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
            let modal = conn
                .intern_atom(false, b"_NET_WM_STATE_MODAL")?
                .reply()?
                .atom;
            conn.change_property32(PropMode::REPLACE, xid, state, AtomEnum::ATOM, &[modal])?
                .check()?;
        }
        let font = conn.generate_id()?;
        conn.open_font(font, b"fixed")?.check()?;
        let gc = conn.generate_id()?;
        conn.create_gc(
            gc,
            xid,
            &CreateGCAux::new().font(font).foreground(ink).background(bg),
        )?
        .check()?;
        conn.close_font(font)?.check()?;
        if let Some((min_w, min_h)) = if parent.is_some() {
            Some((w, h))
        } else {
            minimum
        } {
            let mut normal = [0u32; 18];
            normal[0] = 1 << 4; // PMinSize
            normal[5] = u32::from(min_w);
            normal[6] = u32::from(min_h);
            if parent.is_some() {
                normal[0] |= 1 << 5; // PMaxSize
                normal[7] = normal[5];
                normal[8] = normal[6];
            }
            conn.change_property32(
                PropMode::REPLACE,
                xid,
                AtomEnum::WM_NORMAL_HINTS,
                AtomEnum::WM_SIZE_HINTS,
                &normal,
            )?
            .check()?;
        }
        conn.map_window(xid)?.check()?;
        if parent.is_some()
            && conn.get_window_attributes(xid)?.reply()?.map_state == MapState::VIEWABLE
        {
            conn.set_input_focus(InputFocus::PARENT, xid, x11rb::CURRENT_TIME)?
                .check()?;
        }
        conn.flush()?;
        Ok(Self {
            conn,
            xid,
            gc,
            wm_protocols,
            wm_delete,
            w,
            h,
            bg,
            white,
            ink,
            muted,
            highlight,
        })
    }
    pub fn fill(&self, r: Rect, p: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?
            .check()?;
        self.conn
            .poly_fill_rectangle(
                self.xid,
                self.gc,
                &[Rectangle {
                    x: r.x,
                    y: r.y,
                    width: r.w,
                    height: r.h,
                }],
            )?
            .check()?;
        Ok(())
    }
    pub fn frame(&self, r: Rect, p: u32) -> R<()> {
        if r.w == 0 || r.h == 0 {
            return Ok(());
        }
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?
            .check()?;
        self.conn
            .poly_rectangle(
                self.xid,
                self.gc,
                &[Rectangle {
                    x: r.x,
                    y: r.y,
                    width: r.w - 1,
                    height: r.h - 1,
                }],
            )?
            .check()?;
        Ok(())
    }
    pub fn text(&self, x: i16, y: i16, text: &str, p: u32, limit: usize) -> R<()> {
        let b = text
            .chars()
            .map(|c| {
                if c.is_ascii() && !c.is_ascii_control() {
                    c as u8
                } else {
                    b'?'
                }
            })
            .take(limit.min(254))
            .collect::<Vec<_>>();
        let mut data = vec![b.len() as u8, 0];
        data.extend(b);
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?
            .check()?;
        self.conn
            .poly_text8(self.xid, self.gc, x, y, &data)?
            .check()?;
        Ok(())
    }
    pub fn clear(&self) -> R<()> {
        self.fill(
            Rect {
                x: 0,
                y: 0,
                w: self.w,
                h: self.h,
            },
            self.bg,
        )
    }
    pub fn menu(&self, menu: &State) -> R<()> {
        self.fill(
            Rect {
                x: 0,
                y: 0,
                w: self.w,
                h: BAR_H,
            },
            self.bg,
        )?;
        for r in menu.bars() {
            self.text(r.area.x + 8, 17, &r.label, self.ink, 200)?;
        }
        for panel in menu.panels() {
            for row in panel {
                self.fill(row.area, self.bg)?;
                if row.separator {
                    self.fill(
                        Rect {
                            x: row.area.x + 4,
                            y: row.area.y + 3,
                            w: row.area.w.saturating_sub(8),
                            h: 1,
                        },
                        self.ink,
                    )?;
                } else {
                    self.text(
                        row.area.x + 7,
                        row.area.y + 16,
                        &row.label,
                        if row.enabled { self.ink } else { self.muted },
                        200,
                    )?;
                }
            }
        }
        self.conn.flush()?;
        Ok(())
    }
    pub fn keysym(&self, k: u8, shift: bool) -> R<u32> {
        let syms = self.conn.get_keyboard_mapping(k, 1)?.reply()?.keysyms;
        Ok(if shift {
            syms.get(1)
                .copied()
                .filter(|v| *v != 0)
                .or(syms.first().copied())
                .unwrap_or(0)
        } else {
            syms.first().copied().unwrap_or(0)
        })
    }
    pub fn is_close(&self, e: &ClientMessageEvent) -> bool {
        e.type_ == self.wm_protocols && e.data.as_data32()[0] == self.wm_delete
    }
}
pub fn bounds(r: &win31_linux::dialog::DluRect) -> Rect {
    Rect {
        x: r.x * 2,
        y: r.y * 2,
        w: r.w * 2,
        h: r.h * 2,
    }
}
pub fn validate_dialog(d: &Dialog) -> R<()> {
    if d.rect.w > 400
        || d.rect.h > 400
        || d.controls.iter().any(|c| {
            c.rect.x < 0
                || c.rect.y < 0
                || c.rect.x as u16 + c.rect.w > d.rect.w
                || c.rect.y as u16 + c.rect.h > d.rect.h
        })
    {
        return Err("dialog geometry out of supported bounds".into());
    }
    Ok(())
}
#[derive(Clone)]
pub struct Edit {
    pub text: String,
    pub limit: usize,
    pub selected_all: bool,
    pub checked: bool,
    pub enabled: bool,
}
impl Edit {
    pub fn key(&mut self, key: u32, ctrl: bool) -> bool {
        if !self.enabled {
            return false;
        }
        if ctrl && (key == b'a' as u32 || key == b'A' as u32) {
            self.selected_all = true;
            return false;
        }
        if key == 0xff08 || key == 0xffff {
            if self.selected_all {
                self.text.clear();
                self.selected_all = false;
            } else {
                self.text.pop();
            }
            return true;
        }
        if !ctrl && (0x20..=0x7e).contains(&key) {
            if self.selected_all {
                self.text.clear();
                self.selected_all = false;
            }
            if self.text.len() < self.limit {
                self.text.push(char::from(key as u8));
                return true;
            }
        }
        false
    }
}
pub fn draw_dialog(
    win: &Window,
    d: &Dialog,
    defs: &Defines,
    edit: &Edit,
    is_enabled: impl Fn(u16) -> bool,
) -> R<()> {
    win.clear()?;
    for c in &d.controls {
        let r = bounds(&c.rect);
        let text = label(&c.label);
        if c.class.eq_ignore_ascii_case("static") {
            win.text(r.x, r.y + 12, &text, win.ink, r.w as usize / 6 + 1)?;
        } else if c.class.eq_ignore_ascii_case("edit") {
            win.fill(r, win.white)?;
            win.frame(r, win.ink)?;
            let len = r.w.saturating_sub(8) as usize / 6;
            let shown = if edit.selected_all {
                edit.text.chars().take(len).collect::<String>()
            } else {
                edit.text
                    .chars()
                    .rev()
                    .take(len)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            };
            if edit.selected_all {
                win.fill(
                    Rect {
                        x: r.x + 3,
                        y: r.y + 3,
                        w: (shown.len() * 6) as u16,
                        h: r.h.saturating_sub(6),
                    },
                    win.highlight,
                )?;
            }
            win.text(
                r.x + 4,
                r.y + ((r.h as i16 + 8) / 2),
                &shown,
                if edit.selected_all {
                    win.white
                } else {
                    win.ink
                },
                len,
            )?;
        } else if c.style.contains("CHECKBOX") {
            let boxr = Rect {
                x: r.x,
                y: r.y + 4,
                w: 12,
                h: 12,
            };
            win.fill(boxr, win.white)?;
            win.frame(boxr, win.ink)?;
            if edit.checked {
                win.text(r.x + 3, r.y + 14, "X", win.ink, 1)?;
            }
            win.text(
                r.x + 18,
                r.y + 14,
                &text,
                win.ink,
                r.w.saturating_sub(18) as usize / 6,
            )?;
        } else if c.style.contains("PUSHBUTTON") {
            let id = control_id(c, defs)?;
            let color = if is_enabled(id) { win.ink } else { win.muted };
            win.frame(r, color)?;
            win.text(
                r.x + ((r.w as i16 - text.len() as i16 * 6) / 2).max(2),
                r.y + (r.h as i16 + 8) / 2,
                &text,
                color,
                r.w as usize / 6,
            )?;
        } else {
            return Err("unsupported native dialog control".into());
        }
    }
    win.conn.flush()?;
    Ok(())
}
pub fn control_id(c: &Control, defs: &Defines) -> R<u16> {
    match c.id.as_str() {
        "IDOK" => Ok(1),
        "IDCANCEL" => Ok(2),
        _ => defs
            .resolve(&c.id)
            .ok_or_else(|| format!("unknown control id {}", c.id).into()),
    }
}
