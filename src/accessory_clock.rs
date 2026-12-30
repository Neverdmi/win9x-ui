//! Local original Clock rendering adapter. Original drawing routines are linked
//! separately; no original resource bytes are compiled into this Rust crate.
#![allow(non_snake_case, non_upper_case_globals)]
use std::error::Error;
use std::path::Path;
use std::sync::Mutex;
use x11rb::COPY_DEPTH_FROM_PARENT;
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
pub struct ClockDisplay {
    iconic: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Black,
    White,
    Face,
    Shadow,
    Blob,
    Highlight,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    Fill(Rect, Ink),
    Outline(Rect, Ink),
    Line(Point, Point, Ink, bool),
}

#[no_mangle]
pub static mut ClockDisp: ClockDisplay = ClockDisplay { iconic: 0 };
#[no_mangle]
pub static mut HorzRes: i32 = 800;
#[no_mangle]
pub static mut aspectN: i32 = 1;
#[no_mangle]
pub static mut aspectD: i32 = 1;
#[no_mangle]
pub static mut clockRadius: i32 = 0;
#[no_mangle]
pub static mut clockRect: Rect = Rect {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
};
#[no_mangle]
pub static mut clockCenter: Point = Point { x: 0, y: 0 };
#[no_mangle]
pub static mut lpcirTab: *const Point = std::ptr::null();
#[no_mangle]
pub static mut hbrForeground: i32 = 101;
#[no_mangle]
pub static mut hbrColorWindow: i32 = 102;
#[no_mangle]
pub static mut hbrBlobColor: i32 = 103;
#[no_mangle]
pub static mut hpenBlobHlt: i32 = 104;
const BLACK_PEN: i32 = 7;
const WHITE_BRUSH: i32 = 0;
const BG_PEN: i32 = 105;
const R2_NOT: i32 = 6;
const R2_COPYPEN: i32 = 13;

struct State {
    pen: Ink,
    brush: Ink,
    pt: Point,
    invert: bool,
    ops: Vec<Draw>,
}
impl State {
    fn new() -> Self {
        Self {
            pen: Ink::Black,
            brush: Ink::White,
            pt: Point::default(),
            invert: false,
            ops: vec![],
        }
    }
}
static HOST: Mutex<Option<State>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());
fn host<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(HOST.lock().unwrap().as_mut().expect("active Clock render"))
}
fn color(handle: i32) -> Ink {
    match handle {
        0 => Ink::White,
        101 => Ink::Shadow,
        102 | 105 => Ink::Face,
        103 => Ink::Blob,
        104 => Ink::Highlight,
        _ => Ink::Black,
    }
}
#[no_mangle]
pub extern "C" fn MulDiv(a: i32, b: i32, c: i32) -> i32 {
    if c == 0 {
        return -1;
    }
    let p = i64::from(a) * i64::from(b);
    let c = i64::from(c);
    let sign = if (p < 0) ^ (c < 0) { -1 } else { 1 };
    let q = sign * ((p.abs() + c.abs() / 2) / c.abs());
    i32::try_from(q).unwrap_or(-1)
}
#[no_mangle]
pub unsafe extern "C" fn InflateRect(r: *mut Rect, x: i32, y: i32) -> i32 {
    if let Some(r) = r.as_mut() {
        r.left -= x;
        r.right += x;
        r.top -= y;
        r.bottom += y;
        1
    } else {
        0
    }
}
#[no_mangle]
pub unsafe extern "C" fn OffsetRect(r: *mut Rect, x: i32, y: i32) -> i32 {
    if let Some(r) = r.as_mut() {
        r.left += x;
        r.right += x;
        r.top += y;
        r.bottom += y;
        1
    } else {
        0
    }
}
#[no_mangle]
pub unsafe extern "C" fn FillRect(_: i32, r: *const Rect, brush: i32) -> i32 {
    if let Some(r) = r.as_ref() {
        host(|s| s.ops.push(Draw::Fill(*r, color(brush))));
        1
    } else {
        0
    }
}
#[no_mangle]
pub extern "C" fn GetStockObject(id: i32) -> i32 {
    id
}
#[no_mangle]
pub extern "C" fn SelectObject(_: i32, id: i32) -> i32 {
    host(|s| {
        if matches!(id, BLACK_PEN | 104 | BG_PEN) {
            s.pen = color(id);
            BLACK_PEN
        } else {
            s.brush = color(id);
            WHITE_BRUSH
        }
    })
}
#[no_mangle]
pub extern "C" fn Rectangle(_: i32, left: i32, top: i32, right: i32, bottom: i32) -> i32 {
    host(|s| {
        let r = Rect {
            left,
            top,
            right,
            bottom,
        };
        s.ops.push(Draw::Fill(r, s.brush));
        s.ops.push(Draw::Outline(r, s.pen));
    });
    1
}
#[no_mangle]
pub extern "C" fn MoveTo(_: i32, x: i32, y: i32) -> i32 {
    host(|s| s.pt = Point { x, y });
    1
}
#[no_mangle]
pub extern "C" fn LineTo(_: i32, x: i32, y: i32) -> i32 {
    host(|s| {
        let p = Point { x, y };
        s.ops.push(Draw::Line(s.pt, p, s.pen, s.invert));
        s.pt = p;
    });
    1
}
#[no_mangle]
pub extern "C" fn SetROP2(_: i32, rop: i32) -> i32 {
    host(|s| {
        let old = if s.invert { R2_NOT } else { R2_COPYPEN };
        s.invert = rop == R2_NOT;
        old
    })
}
#[no_mangle]
pub extern "C" fn PatBlt(_: i32, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32 {
    host(|s| {
        s.ops.push(Draw::Fill(
            Rect {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            if rop == 0x42 { Ink::Black } else { Ink::White },
        ))
    });
    1
}
extern "C" {
    fn DrawFace(hdc: i32);
    fn DrawFatHand(hdc: i32, pos: i32, pen: i32, hour: i32);
    fn DrawHand(hdc: i32, pos: i32, pen: i32, scale: i32, rop: i32);
}
pub fn read_table(path: &Path) -> Result<Vec<Point>> {
    let data = std::fs::read_to_string(path)?;
    if data.len() > 64 * 1024 {
        return Err("clock table limit".into());
    }
    let mut pts = vec![];
    for line in data.lines() {
        let Some(rest) = line.trim().strip_prefix("dw ") else {
            continue;
        };
        let (x, y) = rest.split_once(',').ok_or("invalid clock table")?;
        let x = x.trim().parse::<i32>()?;
        let y = y.trim().parse::<i32>()?;
        if !(-8000..=8000).contains(&x) || !(-8000..=8000).contains(&y) {
            return Err("invalid point range".into());
        }
        pts.push(Point { x, y });
    }
    if pts.len() != 60 {
        return Err("expected 60 original clock points".into());
    }
    Ok(pts)
}
pub fn render(
    table: &[Point],
    w: u16,
    h: u16,
    screen_w: u16,
    hour: u8,
    minute: u8,
    second: u8,
) -> Result<Vec<Draw>> {
    if table.len() != 60
        || w < 64
        || h < 64
        || w > 4096
        || h > 4096
        || screen_w == 0
        || hour >= 24
        || minute >= 60
        || second >= 60
    {
        return Err("invalid Clock render bounds".into());
    }
    let _serial = SERIAL.lock().unwrap();
    *HOST.lock().unwrap() = Some(State::new());
    let side = i32::from(w.min(h)) - 4;
    let x = (i32::from(w) - side) / 2;
    let y = (i32::from(h) - side) / 2;
    unsafe {
        ClockDisp.iconic = 0;
        HorzRes = i32::from(screen_w);
        aspectN = 1;
        aspectD = 1;
        clockRect = Rect {
            left: x,
            top: y,
            right: x + side,
            bottom: y + side,
        };
        lpcirTab = table.as_ptr();
        DrawFace(1);
        DrawFatHand(
            1,
            i32::from(hour % 12) * 5 + i32::from(minute / 12),
            BLACK_PEN,
            1,
        );
        DrawFatHand(1, i32::from(minute), BLACK_PEN, 0);
        DrawHand(1, i32::from(second), BG_PEN, 80, R2_NOT);
        lpcirTab = std::ptr::null();
    }
    Ok(HOST.lock().unwrap().take().unwrap().ops)
}
fn current_time() -> Result<(u8, u8, u8)> {
    let out = std::process::Command::new("date")
        .arg("+%H:%M:%S")
        .output()?;
    if !out.status.success() {
        return Err("date failed".into());
    }
    let s = String::from_utf8(out.stdout)?;
    let v = s
        .trim()
        .split(':')
        .map(str::parse::<u8>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if v.len() != 3 {
        return Err("invalid local time".into());
    }
    Ok((v[0], v[1], v[2]))
}
pub fn run(table: &[Point], title: &str, smoke: bool) -> Result<()> {
    let (c, n) = x11rb::connect(None)?;
    let screen = &c.setup().roots[n];
    let root = screen.root;
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let mut w = 320u16;
    let mut h = 320u16;
    let colorv = |r: u16, g: u16, b: u16| -> Result<u32> {
        Ok(c.alloc_color(screen.default_colormap, r, g, b)?
            .reply()?
            .pixel)
    };
    let palette = [
        screen.black_pixel,
        screen.white_pixel,
        colorv(0xc000, 0xc000, 0xc000)?,
        colorv(0x8000, 0x8000, 0x8000)?,
        colorv(0, 0x8000, 0x8000)?,
        colorv(0, 0xffff, 0xffff)?,
    ];
    let pix = |ink: Ink| palette[ink as usize];
    c.create_window(
        COPY_DEPTH_FROM_PARENT,
        win,
        root,
        0,
        0,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(pix(Ink::Face))
            .event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY | EventMask::KEY_PRESS),
    )?
    .check()?;
    let protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(PropMode::REPLACE, win, protocols, AtomEnum::ATOM, &[delete])?
        .check()?;
    c.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        title.as_bytes(),
    )?
    .check()?;
    c.create_gc(gc, win, &CreateGCAux::new().foreground(pix(Ink::Black)))?
        .check()?;
    c.map_window(win)?.check()?;
    let paint = |w: u16, h: u16, t: (u8, u8, u8)| -> Result<Vec<Draw>> {
        let ops = render(table, w, h, screen.width_in_pixels, t.0, t.1, t.2)?;
        c.change_gc(
            gc,
            &ChangeGCAux::new()
                .function(GX::COPY)
                .foreground(pix(Ink::Face)),
        )?;
        c.poly_fill_rectangle(
            win,
            gc,
            &[x11rb::protocol::xproto::Rectangle {
                x: 0,
                y: 0,
                width: w,
                height: h,
            }],
        )?;
        for op in &ops {
            match *op {
                Draw::Fill(r, ink) | Draw::Outline(r, ink) => {
                    if r.right <= r.left || r.bottom <= r.top {
                        continue;
                    }
                    c.change_gc(
                        gc,
                        &ChangeGCAux::new().function(GX::COPY).foreground(pix(ink)),
                    )?;
                    let outline = matches!(op, Draw::Outline(..));
                    let r = x11rb::protocol::xproto::Rectangle {
                        x: r.left as i16,
                        y: r.top as i16,
                        width: (r.right - r.left - i32::from(outline)) as u16,
                        height: (r.bottom - r.top - i32::from(outline)) as u16,
                    };
                    if outline {
                        c.poly_rectangle(win, gc, &[r])?;
                    } else {
                        c.poly_fill_rectangle(win, gc, &[r])?;
                    }
                }
                Draw::Line(a, b, ink, invert) => {
                    c.change_gc(
                        gc,
                        &ChangeGCAux::new()
                            .function(if invert { GX::INVERT } else { GX::COPY })
                            .foreground(pix(ink)),
                    )?;
                    c.poly_line(
                        CoordMode::ORIGIN,
                        win,
                        gc,
                        &[
                            x11rb::protocol::xproto::Point {
                                x: a.x as i16,
                                y: a.y as i16,
                            },
                            x11rb::protocol::xproto::Point {
                                x: b.x as i16,
                                y: b.y as i16,
                            },
                        ],
                    )?;
                }
            }
        }
        c.flush()?;
        Ok(ops)
    };
    if smoke {
        let ops = paint(w, h, (3, 15, 30))?;
        let first = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        let other = paint(w, h, (5, 47, 12))?;
        let second = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        if ops.len() < 48 || other.len() != ops.len() || first == second {
            return Err("original clock rendering failed".into());
        }
        let inverted = ops
            .iter()
            .filter(|op| matches!(op, Draw::Line(_, _, _, true)))
            .count();
        let outlined = ops
            .iter()
            .filter(|op| matches!(op, Draw::Outline(..)))
            .count();
        if inverted != 1 || outlined != 12 {
            return Err("original GDI primitive count mismatch".into());
        }
        println!(
            "CLOCK_ORIGINAL_X11_RENDER_OK primitives={} markers={} invert={} image_changed=true",
            ops.len(),
            outlined,
            inverted
        );
        c.destroy_window(win)?.check()?;
        return Ok(());
    }
    let mut last = None;
    loop {
        let mut redraw = false;
        while let Some(ev) = c.poll_for_event()? {
            match ev {
                Event::Expose(_) => redraw = true,
                Event::ConfigureNotify(e) => {
                    w = e.width.max(64);
                    h = e.height.max(64);
                    redraw = true
                }
                Event::ClientMessage(e)
                    if e.type_ == protocols && e.data.as_data32()[0] == delete =>
                {
                    return Ok(())
                }
                Event::DestroyNotify(_) => return Ok(()),
                Event::KeyPress(e)
                    if c.get_keyboard_mapping(e.detail, 1)?
                        .reply()?
                        .keysyms
                        .contains(&0xff1b) =>
                {
                    return Ok(())
                }
                _ => {}
            }
        }
        let t = current_time()?;
        if redraw || last != Some(t) {
            paint(w, h, t)?;
            last = Some(t);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}
pub fn read_title(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    if bytes.len() > 1024 * 1024 {
        return Err("resource limit".into());
    }
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines() {
        if line.trim_start().starts_with("IDS_APPNAME,") {
            let (_, s) = line.split_once('"').ok_or("missing clock title")?;
            let (s, _) = s.split_once('"').ok_or("missing title close")?;
            if s.is_empty() || s.len() > 128 {
                return Err("invalid clock title".into());
            }
            return Ok(s.into());
        }
    }
    Err("IDS_APPNAME unavailable".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn muldiv_signed() {
        assert_eq!(MulDiv(5, 1, 2), 3);
        assert_eq!(MulDiv(-5, 1, 2), -3);
        assert_eq!(MulDiv(1, 1, 0), -1)
    }
}
