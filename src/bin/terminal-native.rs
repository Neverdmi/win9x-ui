#[path = "../terminal_abi.rs"]
mod host;
use std::error::Error;
use win31_linux::{
    model::{Action, Rect, State},
    resource::{read_menu, Entry},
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
};
type Res<T> = Result<T, Box<dyn Error>>;
fn demo() {
    host::reset();
    host::feed(b"Terminal scratch transcript\r\n\x1b[1mOriginal ANSI handler\x1b[0m\r\nTab:\tcolumn 8\r\n\x1b[6;3HCursor moved by original CSI parser\r\nType here: ");
}
fn proof() {
    host::reset();
    host::feed(b"A\tB");
    assert_eq!(host::cursor(), (0, 9));
    assert_eq!(host::row(0)[8], b'B');
    host::feed(b"\x1b[4;6H");
    assert_eq!(host::cursor(), (3, 5));
    host::feed(b"\x1b[2A\x1b[3C");
    assert_eq!(host::cursor(), (1, 8));
    host::feed(b"\x1b[1;4mX");
    assert_eq!(host::attribute(1, 8), 9);
    host::feed(b"\x1b[0mY");
    assert_eq!(host::attribute(1, 9), 0);
    host::feed(b"\x1b7\x1b[20;20H\x1b8");
    assert_eq!(host::cursor(), (1, 10));
    host::feed(b"\x08\r");
    assert_eq!(host::cursor(), (1, 0));
    host::feed(b"\x1b[2K");
    assert!(host::row(1).iter().all(|b| *b == b' '));
    host::feed(b"\x1b[2J");
    assert_eq!(host::cursor(), (0, 0));
    assert!(host::row(0).iter().all(|b| *b == b' '));
    host::feed(b"\x1b[9999999999;99H");
    assert!(host::cursor().0 < 24 && host::cursor().1 < 80);
    println!(
        "TERMINAL_ORIGINAL_ANSI_PASS tab,cursor,relative,attributes,save/restore,CR,erase,bounds"
    );
}
fn mark(entries: &mut [Entry]) {
    for e in entries {
        match e {
            Entry::Popup { entries, .. } => mark(entries),
            Entry::Item {
                command, enabled, ..
            } => *enabled = matches!(command.as_str(), "FMNEW" | "FMEXIT" | "EMCLEAR"),
            _ => {}
        }
    }
}
struct Paint<'a> {
    c: &'a RustConnection,
    w: u32,
    gc: u32,
    gray: u32,
    black: u32,
    white: u32,
}
impl Paint<'_> {
    fn fill(&self, r: Rect, pixel: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        self.c
            .poly_fill_rectangle(
                self.w,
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
    fn frame(&self, r: Rect) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.black))?
            .check()?;
        self.c
            .poly_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: r.x,
                    y: r.y,
                    width: r.w.saturating_sub(1),
                    height: r.h.saturating_sub(1),
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, b: &[u8], fg: u32, bg: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?
            .check()?;
        self.c.image_text8(self.w, self.gc, x, y, b)?.check()?;
        Ok(())
    }
}
fn draw(p: &Paint<'_>, state: &State) -> Res<()> {
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: 500,
            h: 440,
        },
        p.white,
    )?;
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: 500,
            h: 26,
        },
        p.gray,
    )?;
    for r in 0..host::ROWS {
        let row = host::row(r);
        let y = 40 + r as i16 * 16;
        // Consecutive equal attributes form render runs. Original text cells and
        // attributes are not reconstructed from a screenshot.
        let mut col = 0usize;
        while col < host::COLS {
            let a = host::attribute(r, col);
            let mut end = col + 1;
            while end < host::COLS && host::attribute(r, end) == a {
                end += 1;
            }
            let (fg, bg) = if a & 2 != 0 {
                (p.white, p.black)
            } else {
                (p.black, p.white)
            };
            p.text(8 + 6 * col as i16, y, &row[col..end], fg, bg)?;
            if a & 8 != 0 {
                p.fill(
                    Rect {
                        x: 8 + 6 * col as i16,
                        y: y + 1,
                        w: ((end - col) * 6) as u16,
                        h: 1,
                    },
                    fg,
                )?;
            }
            if a & 1 != 0 {
                p.text(9 + 6 * col as i16, y, &row[col..end], fg, bg)?;
            }
            col = end;
        }
    }
    let (r, c) = host::cursor();
    p.fill(
        Rect {
            x: 8 + c as i16 * 6,
            y: 42 + r as i16 * 16,
            w: 6,
            h: 2,
        },
        p.black,
    )?;
    p.fill(
        Rect {
            x: 0,
            y: 420,
            w: 500,
            h: 20,
        },
        p.gray,
    )?;
    p.text(
        5,
        434,
        b"Scratch transcript; no connection or device access.",
        p.black,
        p.gray,
    )?;
    for row in state.bars().iter().chain(state.panels().iter().flatten()) {
        p.fill(row.area, p.gray)?;
        p.frame(row.area)?;
        if !row.separator {
            p.text(
                row.area.x + 7,
                row.area.y + 17,
                row.label.as_bytes(),
                if row.enabled { p.black } else { p.white },
                p.gray,
            )?;
        }
    }
    p.c.flush()?;
    Ok(())
}
fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        proof();
        return Ok(());
    }
    if args.is_empty() || args.len() > 2 || args.len() == 2 && args[1] != "--smoke" {
        return Err("usage: terminal-native DYNACOMM.RC [--smoke]".into());
    }
    let mut menu = read_menu(&args[0], "Terminal")?;
    mark(&mut menu.entries);
    let mut state = State::new(menu);
    demo();
    let (c, n) = x11rb::connect(None)?;
    let s = &c.setup().roots[n];
    let w = c.generate_id()?;
    let gc = c.generate_id()?;
    let gray = c
        .alloc_color(s.default_colormap, 0xc000, 0xc000, 0xc000)?
        .reply()?
        .pixel;
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        w,
        s.root,
        0,
        0,
        500,
        440,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(s.white_pixel)
            .event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::KEY_PRESS),
    )?
    .check()?;
    let proto = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(PropMode::REPLACE, w, proto, AtomEnum::ATOM, &[delete])?
        .check()?;
    c.change_property8(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"Terminal",
    )?
    .check()?;
    let font = c.generate_id()?;
    c.open_font(font, b"fixed")?.check()?;
    c.create_gc(gc, w, &CreateGCAux::new().font(font))?
        .check()?;
    c.map_window(w)?.check()?;
    let p = Paint {
        c: &c,
        w,
        gc,
        gray,
        black: s.black_pixel,
        white: s.white_pixel,
    };
    draw(&p, &state)?;
    if args.len() == 2 {
        assert_eq!(host::row(5)[2], b'C');
        host::feed(b"Test");
        draw(&p, &state)?;
        assert_eq!(c.get_geometry(w)?.reply()?.width, 500);
        println!("TERMINAL_ORIGINAL_X11_PASS");
        return Ok(());
    }
    loop {
        match c.wait_for_event()? {
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Action::Command(id) = state.click(e.event_x, e.event_y) {
                    match id.as_str() {
                        "FMEXIT" => break,
                        "FMNEW" => demo(),
                        "EMCLEAR" => host::clear(),
                        _ => {}
                    }
                }
            }
            Event::KeyPress(e) => {
                let keys = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                let idx = usize::from(e.state.contains(x11rb::protocol::xproto::KeyButMask::SHIFT));
                let k = keys.get(idx).or(keys.first()).copied().unwrap_or(0);
                match k {
                    0xff1b => {
                        if state.is_open() {
                            state.close();
                        } else {
                            break;
                        }
                    }
                    0xff0d => host::feed(b"\r\n"),
                    0xff08 => host::feed(b"\x08"),
                    0xff09 => host::feed(b"\t"),
                    0xff51 => host::feed(b"\x1b[D"),
                    0xff52 => host::feed(b"\x1b[A"),
                    0xff53 => host::feed(b"\x1b[C"),
                    0xff54 => host::feed(b"\x1b[B"),
                    32..=126 => host::feed(&[k as u8]),
                    _ => {}
                }
            }
            Event::ClientMessage(e) if e.type_ == proto && e.data.as_data32()[0] == delete => break,
            _ => {}
        }
        draw(&p, &state)?;
    }
    Ok(())
}
