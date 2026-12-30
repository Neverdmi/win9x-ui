#[path = "classic_resize_hints.rs"]
mod size_hints;
use crate::{charmap_abi as cm, charmap_resource::Dialog};
use std::{collections::BTreeMap, error::Error};
use win31_linux::model::{label, Rect};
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
    c: RustConnection,
    w: u32,
    g: u32,
    wp: u32,
    wd: u32,
    bg: u32,
    white: u32,
    black: u32,
    blue: u32,
    dark: u32,
}
impl Display {
    fn open(d: &Dialog) -> Result<Self> {
        let (c, n) = x11rb::connect(None)?;
        let s = &c.setup().roots[n];
        let alloc = |r: u16, g: u16, b: u16| -> Result<u32> {
            Ok(c.alloc_color(s.default_colormap, r, g, b)?.reply()?.pixel)
        };
        let bg = alloc(0xc000, 0xc000, 0xc000)?;
        let blue = alloc(0, 0, 0x8000)?;
        let dark = alloc(0x5000, 0x5000, 0x5000)?;
        let (black, white) = (s.black_pixel, s.white_pixel);
        let w = c.generate_id()?;
        c.create_window(
            COPY_DEPTH_FROM_PARENT,
            w,
            s.root,
            0,
            0,
            d.width,
            d.height,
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
        let wp = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wd = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        c.change_property32(PropMode::REPLACE, w, wp, AtomEnum::ATOM, &[wd])?
            .check()?;
        c.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            d.title.as_bytes(),
        )?
        .check()?;
        let f = c.generate_id()?;
        c.open_font(f, b"fixed")?.check()?;
        let g = c.generate_id()?;
        c.create_gc(
            g,
            w,
            &CreateGCAux::new().font(f).foreground(black).background(bg),
        )?
        .check()?;
        c.close_font(f)?.check()?;
        size_hints::set(&c, w, (d.width.min(620), d.height.min(220)), (4096, 4096))?;
        c.map_window(w)?.check()?;
        c.flush()?;
        Ok(Self {
            c,
            w,
            g,
            wp,
            wd,
            bg,
            white,
            black,
            blue,
            dark,
        })
    }
    fn font(&self, name: &str) -> Result<()> {
        let f = self.c.generate_id()?;
        self.c.open_font(f, name.as_bytes())?.check()?;
        self.c
            .change_gc(self.g, &ChangeGCAux::new().font(f))?
            .check()?;
        self.c.close_font(f)?.check()?;
        Ok(())
    }
    fn color(&self, col: u32) -> Result<()> {
        self.c
            .change_gc(self.g, &ChangeGCAux::new().foreground(col))?
            .check()?;
        Ok(())
    }
    fn rect(&self, r: Rect, col: u32, fill: bool) -> Result<()> {
        self.color(col)?;
        let a = Rectangle {
            x: r.x,
            y: r.y,
            width: r.w,
            height: r.h,
        };
        if fill {
            self.c.poly_fill_rectangle(self.w, self.g, &[a])?.check()?;
        } else {
            self.c.poly_rectangle(self.w, self.g, &[a])?.check()?;
        }
        Ok(())
    }
    fn bytes(&self, x: i16, y: i16, s: &[u8], col: u32) -> Result<()> {
        let b = &s[..s.len().min(254)];
        let mut item = vec![b.len() as u8, 0];
        item.extend(b);
        self.color(col)?;
        self.c.poly_text8(self.w, self.g, x, y, &item)?.check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, col: u32) -> Result<()> {
        self.bytes(
            x,
            y,
            &s.chars()
                .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
                .collect::<Vec<_>>(),
            col,
        )
    }
}
/// Keep text and button heights at their resource sizes. Horizontal anchors
/// follow the window edges, and the grid consumes the remaining height.
fn layout(base: &Dialog, width: u16, height: u16) -> Dialog {
    let width = width.clamp(base.width.min(620), 4096);
    let height = height.clamp(base.height.min(220), 4096);
    let mut out = base.clone();
    out.width = width;
    out.height = height;
    let scale = |v: i32| v * i32::from(width) / i32::from(base.width);
    for c in &mut out.controls {
        let left = scale(i32::from(c.rect.x));
        let right = scale(i32::from(c.rect.x) + i32::from(c.rect.w));
        c.rect.x = left as i16;
        c.rect.w = (right - left).max(1) as u16;
    }
    out
}
struct Grid {
    ox: i16,
    oy: i16,
    cw: i32,
    ch: i32,
    cols: i32,
    rows: i32,
    first: i32,
    last: i32,
}
impl Grid {
    fn from(d: &Dialog, ids: cm::Ids) -> Result<Self> {
        let b = d
            .controls
            .iter()
            .find(|c| c.id == ids.close)
            .ok_or("close control missing")?
            .rect;
        let (cols, rows, first, last) = cm::shape();
        let ox = 4;
        let oy = b.y + b.h as i16 + 5;
        let cw = (i32::from(b.x) - i32::from(ox) - 3) / cols;
        let ch = (i32::from(d.height) - 22 - i32::from(oy)) / rows;
        if cw < 9 || ch < 10 {
            return Err("grid too small".into());
        }
        Ok(Self {
            ox,
            oy,
            cw,
            ch,
            cols,
            rows,
            first,
            last,
        })
    }
    fn bounds(&self, ch: u8) -> Rect {
        let i = i32::from(ch) - self.first;
        Rect {
            x: self.ox + (i % self.cols * self.cw) as i16,
            y: self.oy + (i / self.cols * self.ch) as i16,
            w: self.cw as u16,
            h: self.ch as u16,
        }
    }
    fn hit(&self, x: i16, y: i16) -> Option<u8> {
        let px = i32::from(x - self.ox);
        let py = i32::from(y - self.oy);
        if px >= 0 && py >= 0 && px < self.cols * self.cw && py < self.rows * self.ch {
            Some(cm::hit(px, py, self.cw, self.ch))
        } else {
            None
        }
    }
}
fn draw(
    x: &Display,
    d: &Dialog,
    g: &Grid,
    ids: cm::Ids,
    ch: u8,
    font: &str,
    status: &str,
) -> Result<()> {
    x.font("fixed")?;
    x.rect(
        Rect {
            x: 0,
            y: 0,
            w: d.width,
            h: d.height,
        },
        x.bg,
        true,
    )?;
    for c in &d.controls {
        let r = c.rect;
        if c.kind == "LTEXT" {
            x.text(r.x, r.y + 12, &label(&c.name), x.black)?;
        } else if c.id == ids.font {
            let r = Rect { h: 28, ..r };
            x.rect(r, x.white, true)?;
            x.rect(r, x.dark, false)?;
            x.text(r.x + 5, r.y + 17, font, x.black)?;
            x.text(r.x + r.w as i16 - 12, r.y + 17, "v", x.black)?;
        } else if c.id == ids.edit {
            x.rect(r, x.white, true)?;
            x.rect(r, x.dark, false)?;
            let text = cm::text();
            let n = ((r.w.saturating_sub(6)) / 6) as usize;
            x.bytes(
                r.x + 3,
                r.y + 17,
                &text[text.len().saturating_sub(n)..],
                x.black,
            )?;
        } else {
            x.rect(r, x.bg, true)?;
            x.rect(r, x.dark, false)?;
            let l = label(&c.name);
            x.text(
                r.x + (r.w.saturating_sub(l.len() as u16 * 6) / 2) as i16,
                r.y + 17,
                &l,
                if c.id == ids.copy && cm::text().is_empty() {
                    x.dark
                } else {
                    x.black
                },
            )?;
        }
    }
    x.font(font)?;
    for n in g.first..=g.last {
        let b = g.bounds(n as u8);
        x.rect(b, if ch == n as u8 { x.blue } else { x.white }, true)?;
        x.rect(b, x.dark, false)?;
        x.bytes(
            b.x + (b.w.saturating_sub(8) / 2) as i16,
            b.y + (b.h / 2) as i16 + 5,
            &[n as u8],
            if ch == n as u8 { x.white } else { x.black },
        )?;
    }
    x.font("fixed")?;
    let y = d.height as i16 - 20;
    x.rect(
        Rect {
            x: 0,
            y,
            w: d.width,
            h: 20,
        },
        x.bg,
        true,
    )?;
    x.rect(
        Rect {
            x: 0,
            y,
            w: d.width,
            h: 20,
        },
        x.dark,
        false,
    )?;
    x.text(4, y + 14, status, x.black)?;
    x.text(
        d.width as i16 - 90,
        y + 14,
        &format!("0x{ch:02X} / {ch}"),
        x.black,
    )?;
    x.c.flush()?;
    Ok(())
}
pub fn run(base: Dialog, ids: cm::Ids, strings: BTreeMap<u16, String>, smoke: bool) -> Result<()> {
    let x = Display::open(&base)?;
    let mut d = base.clone();
    let mut grid = Grid::from(&d, ids)?;
    let mut ch = grid.first as u8;
    let mut font = "fixed";
    let fonts = ["fixed", "6x13", "9x15"]
        .into_iter()
        .filter(|f| {
            x.c.list_fonts(1, f.as_bytes())
                .ok()
                .and_then(|v| v.reply().ok())
                .is_some_and(|r| !r.names.is_empty())
        })
        .collect::<Vec<_>>();
    let mut fi = 0usize;
    let mut status = String::new();
    draw(&x, &d, &grid, ids, ch, font, &status)?;
    if smoke {
        ch = grid
            .hit(grid.ox + grid.cw as i16 + 3, grid.oy + 3)
            .ok_or("grid hit failed")?;
        cm::append(ch)?;
        let (plain, rtf) = cm::copy()?;
        if plain != vec![ch] || rtf.is_empty() {
            return Err("copy mismatch".into());
        }
        draw(&x, &d, &grid, ids, ch, font, "scratch copy complete")?;
        let geom = x.c.get_geometry(x.w)?.reply()?;
        println!(
            "CHARMAP_X11_SMOKE_OK geometry={}x{} glyphs={}",
            geom.width,
            geom.height,
            grid.cols * grid.rows
        );
    } else {
        loop {
            match x.c.wait_for_event()? {
                Event::Expose(e) if e.count == 0 => {}
                Event::ConfigureNotify(e) if e.window == x.w => {
                    d = layout(&base, e.width, e.height);
                    grid = Grid::from(&d, ids)?;
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    if let Some(new) = grid.hit(e.event_x, e.event_y) {
                        ch = new;
                        status = format!("selected {}", ch);
                    } else if let Some(c) = d.controls.iter().find(|c| {
                        let r = if c.id == ids.font {
                            Rect { h: 28, ..c.rect }
                        } else {
                            c.rect
                        };
                        r.contains(e.event_x, e.event_y)
                    }) {
                        status = strings.get(&c.id).cloned().unwrap_or_default();
                        if c.id == ids.select {
                            cm::append(ch)?;
                        } else if c.id == ids.copy && !cm::text().is_empty() {
                            let (p, r) = cm::copy()?;
                            println!(
                                "CHARMAP_ORIGINAL_COPY scratch_bytes={p:?} rtf_bytes={}",
                                r.len()
                            );
                            status = format!("Scratch copy: {} bytes", p.len());
                        } else if c.id == ids.close {
                            break;
                        } else if c.id == ids.font && !fonts.is_empty() {
                            fi = (fi + 1) % fonts.len();
                            font = fonts[fi];
                            cm::font(font)?;
                        } else if c.id == ids.help {
                            status = "Help viewer not connected".into();
                        }
                    }
                }
                Event::KeyPress(e) => {
                    let k = x.c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    let k = k.first().copied().unwrap_or(0);
                    if k == 0xff1b {
                        break;
                    }
                    if k == 0xff0d {
                        cm::append(ch)?;
                    } else if k == 0xff08 {
                        let mut v = cm::text();
                        v.pop();
                        let n = v.len() as u16;
                        cm::set_text(v, n, n)?;
                    } else if let Some(n) = match k {
                        0xff51 => Some(i32::from(ch) - 1),
                        0xff53 => Some(i32::from(ch) + 1),
                        0xff52 => Some(i32::from(ch) - grid.cols),
                        0xff54 => Some(i32::from(ch) + grid.cols),
                        _ => None,
                    } {
                        ch = n.clamp(grid.first, grid.last) as u8;
                    }
                }
                Event::ClientMessage(e) if e.type_ == x.wp && e.data.as_data32()[0] == x.wd => {
                    break
                }
                Event::DestroyNotify(e) if e.window == x.w => return Ok(()),
                _ => continue,
            }
            draw(&x, &d, &grid, ids, ch, font, &status)?;
        }
    }
    x.c.free_gc(x.g)?.check()?;
    x.c.destroy_window(x.w)?.check()?;
    x.c.flush()?;
    Ok(())
}
