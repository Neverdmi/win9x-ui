//! Native X11 host for a runtime-supplied keyboard applet dialog.
use crate::{
    control_keyboard as kb,
    control_resource::{Dialog, Kind, Rect},
};
use std::error::Error;
use win31_linux::model::label;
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
    bg: u32,
    white: u32,
    black: u32,
    gray: u32,
    dark: u32,
}
fn fill_rect(r: Rect) -> Rectangle {
    Rectangle {
        x: r.x as i16,
        y: r.y as i16,
        width: r.w,
        height: r.h,
    }
}
impl Display {
    fn open(dialog: &Dialog) -> Result<Self> {
        let (conn, n) = x11rb::connect(None)?;
        let s = &conn.setup().roots[n];
        let alloc = |v: u16| -> Result<u32> {
            Ok(conn
                .alloc_color(s.default_colormap, v, v, v)?
                .reply()?
                .pixel)
        };
        let bg = alloc(0xc000)?;
        let gray = alloc(0xe000)?;
        let dark = alloc(0x6000)?;
        let (black, white) = (s.black_pixel, s.white_pixel);
        let win = conn.generate_id()?;
        let r = dialog.rect.scale();
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win,
            s.root,
            0,
            0,
            r.w,
            r.h,
            0,
            WindowClass::INPUT_OUTPUT,
            s.root_visual,
            &CreateWindowAux::new().background_pixel(bg).event_mask(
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
            win,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete],
        )?
        .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            dialog.caption.as_bytes(),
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
                .background(bg),
        )?
        .check()?;
        conn.close_font(font)?.check()?;
        // The classic dialog uses immutable resource coordinates.
        let mut normal = [0u32; 18];
        normal[0] = (1 << 4) | (1 << 5); // PMinSize | PMaxSize
        normal[5] = u32::from(r.w);
        normal[6] = u32::from(r.h);
        normal[7] = normal[5];
        normal[8] = normal[6];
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
            wm_protocols,
            wm_delete,
            bg,
            white,
            black,
            gray,
            dark,
        })
    }
    fn color(&self, v: u32) -> Result<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(v))?
            .check()?;
        Ok(())
    }
    fn fill(&self, r: Rect, v: u32) -> Result<()> {
        self.color(v)?;
        self.conn
            .poly_fill_rectangle(self.win, self.gc, &[fill_rect(r)])?
            .check()?;
        Ok(())
    }
    fn outline(&self, r: Rect) -> Result<()> {
        self.color(self.dark)?;
        self.conn
            .poly_rectangle(self.win, self.gc, &[fill_rect(r)])?
            .check()?;
        Ok(())
    }
    fn text(&self, x: u16, y: u16, s: &str) -> Result<()> {
        let b: Vec<u8> = s
            .chars()
            .take(120)
            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
            .collect();
        let mut item = vec![b.len() as u8, 0];
        item.extend(b);
        self.color(self.black)?;
        self.conn
            .poly_text8(self.win, self.gc, x as i16, y as i16, &item)?
            .check()?;
        Ok(())
    }
    fn button(&self, r: Rect, s: &str, emphasis: bool) -> Result<()> {
        self.fill(r, self.bg)?;
        if emphasis {
            self.color(self.black)?;
            self.conn
                .poly_rectangle(self.win, self.gc, &[fill_rect(r)])?
                .check()?;
        }
        let rr = Rect {
            x: r.x + 2,
            y: r.y + 2,
            w: r.w.saturating_sub(4),
            h: r.h.saturating_sub(4),
        };
        self.color(self.white)?;
        self.conn
            .poly_line(
                x11rb::protocol::xproto::CoordMode::ORIGIN,
                self.win,
                self.gc,
                &[
                    x11rb::protocol::xproto::Point {
                        x: rr.x as i16,
                        y: (rr.y + rr.h) as i16,
                    },
                    x11rb::protocol::xproto::Point {
                        x: rr.x as i16,
                        y: rr.y as i16,
                    },
                    x11rb::protocol::xproto::Point {
                        x: (rr.x + rr.w) as i16,
                        y: rr.y as i16,
                    },
                ],
            )?
            .check()?;
        self.outline(rr)?;
        let tw = (s.chars().count() as u16) * 6;
        self.text(r.x + r.w.saturating_sub(tw) / 2, r.y + r.h / 2 + 4, s)
    }
    fn draw(&self, dialog: &Dialog, h: &kb::Host) -> Result<()> {
        self.fill(
            Rect {
                x: 0,
                y: 0,
                ..dialog.rect.scale()
            },
            self.bg,
        )?;
        for c in &dialog.controls {
            let r = c.rect.scale();
            let text = label(&c.label);
            match c.kind {
                Kind::Group => {
                    let frame = Rect {
                        x: r.x,
                        y: r.y + 6,
                        h: r.h.saturating_sub(6),
                        ..r
                    };
                    self.outline(frame)?;
                    self.fill(
                        Rect {
                            x: r.x + 5,
                            y: r.y,
                            w: (text.len() as u16 * 6 + 4).min(r.w - 8),
                            h: 13,
                        },
                        self.bg,
                    )?;
                    self.text(r.x + 7, r.y + 10, &text)?;
                }
                Kind::Left => {
                    self.text(r.x, r.y + 12, &text)?;
                }
                Kind::Right => {
                    self.text(
                        r.x + r.w.saturating_sub(text.len() as u16 * 6),
                        r.y + 12,
                        &text,
                    )?;
                }
                Kind::DefaultButton | Kind::Button => {
                    self.button(r, &text, c.kind == Kind::DefaultButton)?
                }
                Kind::Edit => {
                    self.fill(r, self.white)?;
                    self.outline(r)?;
                    let visible = h
                        .text
                        .chars()
                        .rev()
                        .take(r.w.saturating_sub(8) as usize / 6)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<String>();
                    self.text(r.x + 3, r.y + 15, &visible)?;
                }
                Kind::Scrollbar => {
                    let id = c.id.ok_or("scroll id")?;
                    let sr = h
                        .scroll
                        .get(&id)
                        .ok_or("original handler did not initialize scrollbar")?;
                    self.fill(r, self.gray)?;
                    self.outline(r)?;
                    let aw = r.h;
                    self.button(Rect { w: aw, ..r }, "<", false)?;
                    self.button(
                        Rect {
                            x: r.x + r.w - aw,
                            w: aw,
                            ..r
                        },
                        ">",
                        false,
                    )?;
                    let track = r.w.saturating_sub(aw * 3);
                    let thumb = (i32::from(track) * (sr.position - sr.min)
                        / (sr.max - sr.min).max(1)) as u16;
                    self.button(
                        Rect {
                            x: r.x + aw + thumb,
                            w: aw,
                            ..r
                        },
                        "",
                        false,
                    )?;
                }
            }
        }
        self.conn.flush()?;
        Ok(())
    }
}
pub fn run(dialog: Dialog, ids: kb::Ids, smoke: bool) -> Result<()> {
    let mut h = kb::init(
        ids,
        kb::Settings {
            speed: 15,
            delay: 1,
        },
        true,
    );
    let d = Display::open(&dialog)?;
    d.draw(&dialog, &h)?;
    let mut text_focus = false;
    if smoke {
        kb::scroll(ids.speed, kb::SB_THUMBPOSITION, 27)?;
        h = kb::scroll(ids.speed, kb::SB_ENDSCROLL, 0)?;
        d.draw(&dialog, &h)?;
        if h.live.speed != 27 || h.persisted.speed != 15 {
            return Err("smoke preview mismatch".into());
        }
        h = kb::command(kb::IDCANCEL)?;
        if h.live != h.initial {
            return Err("smoke rollback mismatch".into());
        }
        let g = d.conn.get_geometry(d.win)?.reply()?;
        println!(
            "CONTROL_X11_SMOKE_OK resource_controls={} geometry={}x{}",
            dialog.controls.len(),
            g.width,
            g.height
        );
    } else {
        while !h.closed {
            match d.conn.wait_for_event()? {
                Event::Expose(e) if e.count == 0 => d.draw(&dialog, &h)?,
                Event::ButtonPress(e) if e.detail == 1 => {
                    if let Some(c) = dialog.controls.iter().rev().find(|c| {
                        c.kind != Kind::Group && c.rect.scale().hits(e.event_x, e.event_y)
                    }) {
                        let r = c.rect.scale();
                        text_focus = c.kind == Kind::Edit;
                        match c.kind {
                            Kind::Scrollbar => {
                                let id = c.id.unwrap();
                                let x = e.event_x as u16 - r.x;
                                let aw = r.h;
                                let sr = h.scroll[&id].clone();
                                let (verb, pos) = if x < aw {
                                    (kb::SB_LINEUP, 0)
                                } else if x >= r.w - aw {
                                    (kb::SB_LINEDOWN, 0)
                                } else {
                                    let p = i32::from(x.saturating_sub(aw + aw / 2))
                                        * (sr.max - sr.min)
                                        / i32::from(r.w.saturating_sub(aw * 3).max(1))
                                        + sr.min;
                                    (kb::SB_THUMBPOSITION, p.clamp(sr.min, sr.max) as u16)
                                };
                                kb::scroll(id, verb, pos)?;
                                h = kb::scroll(id, kb::SB_ENDSCROLL, 0)?;
                                println!("preview speed={} delay={}", h.live.speed, h.live.delay);
                            }
                            Kind::Button | Kind::DefaultButton => {
                                h = kb::command(c.id.ok_or("button without command")?)?;
                                if h.help > 0 && !h.closed {
                                    println!("original help request count={}", h.help);
                                }
                            }
                            _ => {}
                        }
                    }
                    if !h.closed {
                        d.draw(&dialog, &h)?;
                    }
                }
                Event::KeyPress(e) => {
                    let keys = d.conn.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    let shifted = u16::from(e.state) & 1 != 0;
                    let key = if shifted {
                        keys.get(1).or(keys.first())
                    } else {
                        keys.first()
                    }
                    .copied()
                    .unwrap_or(0);
                    if key == 0xff1b {
                        h = kb::command(kb::IDCANCEL)?;
                    } else if key == 0xff0d {
                        h = kb::command(kb::IDOK)?;
                    } else if text_focus {
                        let mut s = h.text.clone();
                        if key == 0xff08 {
                            s.pop();
                        } else if (32..=126).contains(&key) && s.len() < 120 {
                            s.push(char::from_u32(key).unwrap());
                        }
                        kb::edit_text(s);
                        h = kb::snapshot();
                        d.draw(&dialog, &h)?;
                    }
                }
                Event::ClientMessage(e)
                    if e.type_ == d.wm_protocols && e.data.as_data32()[0] == d.wm_delete =>
                {
                    h = kb::command(kb::IDCANCEL)?;
                }
                Event::DestroyNotify(e) if e.window == d.win => {
                    h = kb::command(kb::IDCANCEL)?;
                    println!("closed by window destroy: {:?}", h.live);
                    return Ok(());
                }
                _ => {}
            }
        }
        println!(
            "CONTROL_ORIGINAL_DIALOG_END live={:?} persisted={:?} notifications={}",
            h.live, h.persisted, h.notifications
        );
    }
    if !h.errors.is_empty() {
        return Err(format!("host errors: {:?}", h.errors).into());
    }
    d.conn.free_gc(d.gc)?.check()?;
    d.conn.destroy_window(d.win)?.check()?;
    d.conn.flush()?;
    Ok(())
}
