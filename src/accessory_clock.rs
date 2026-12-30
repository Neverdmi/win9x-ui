//! Native Rust analog clock. Geometry and title remain resource-driven.
#[path = "classic_resize_hints.rs"]
mod size_hints;
use std::error::Error;
use std::path::Path;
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
    let side = i32::from(w.min(h)) - 4;
    let center = Point {
        x: i32::from(w) / 2,
        y: i32::from(h) / 2,
    };
    let radius = side / 2 - (side / 22).max(4);
    let point = |pos: usize, scale: i32| -> Point {
        let p = table[pos % 60];
        let d = radius * scale;
        let axis = |v: i32| ((i64::from(v) * i64::from(d)) as f64 / 800000.0).round() as i32;
        Point {
            x: center.x + axis(p.x),
            y: center.y + axis(p.y),
        }
    };
    let box_at = |p: Point, half: i32| Rect {
        left: p.x - half,
        top: p.y - half,
        right: p.x + half + 1,
        bottom: p.y + half + 1,
    };
    let mut ops = Vec::with_capacity(200);
    let face = box_at(center, side / 2 - 1);
    ops.push(Draw::Fill(face, Ink::Face));
    // Each minute is marked, with raised square markers at five-minute intervals.
    for pos in 0..60 {
        let p = point(pos, 100);
        if pos % 5 == 0 {
            let half = (side / 70).max(2);
            let marker = box_at(p, half);
            ops.push(Draw::Fill(marker, Ink::Blob));
            ops.push(Draw::Outline(marker, Ink::Shadow));
            ops.push(Draw::Line(
                Point {
                    x: marker.left,
                    y: marker.top,
                },
                Point {
                    x: marker.right - 1,
                    y: marker.top,
                },
                Ink::White,
                false,
            ));
            ops.push(Draw::Line(
                Point {
                    x: marker.left,
                    y: marker.top,
                },
                Point {
                    x: marker.left,
                    y: marker.bottom - 1,
                },
                Ink::Highlight,
                false,
            ));
        } else {
            ops.push(Draw::Fill(box_at(p, (side / 260).max(1)), Ink::Black));
        }
    }
    // Use the resource directions to form two contrasting filled pointer shapes.
    let mut hand = |position: usize, length: i32, half_width: i32| {
        let tip = point(position, length);
        let shoulder = point(position, 15);
        let dx = tip.x - center.x;
        let dy = tip.y - center.y;
        let norm = (f64::from(dx).hypot(f64::from(dy))).max(1.0);
        for offset in -half_width..=half_width {
            let base = Point {
                x: shoulder.x + (-f64::from(dy) * f64::from(offset) / norm).round() as i32,
                y: shoulder.y + (f64::from(dx) * f64::from(offset) / norm).round() as i32,
            };
            ops.push(Draw::Line(base, tip, Ink::Black, false));
        }
    };
    hand(
        usize::from(hour % 12) * 5 + usize::from(minute / 12),
        57,
        (side / 55).max(2),
    );
    hand(usize::from(minute), 88, (side / 85).max(1));
    ops.push(Draw::Fill(box_at(center, (side / 100).max(1)), Ink::Black));
    ops.push(Draw::Line(
        center,
        point(usize::from(second), 80),
        Ink::Face,
        true,
    ));
    Ok(ops)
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
    size_hints::set(&c, win, (64, 64), (4096, 4096))?;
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
            return Err("native clock rendering failed".into());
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
            return Err("native clock marker count mismatch".into());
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
                Event::ConfigureNotify(e) if e.window == win => {
                    w = e.width.clamp(64, 4096);
                    h = e.height.clamp(64, 4096);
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
    fn resource_directions_and_clock_geometry() {
        let table: Vec<_> = (0..60)
            .map(|n| {
                let angle = f64::from(n) * std::f64::consts::TAU / 60.0;
                Point {
                    x: (angle.sin() * 7999.0).round() as i32,
                    y: (-angle.cos() * 7999.0).round() as i32,
                }
            })
            .collect();
        let first = render(&table, 320, 320, 800, 0, 0, 0).unwrap();
        let second = render(&table, 320, 320, 800, 3, 15, 30).unwrap();
        assert!(first != second);
        assert_eq!(
            first
                .iter()
                .filter(|op| matches!(op, Draw::Outline(..)))
                .count(),
            12
        );
        assert_eq!(
            first
                .iter()
                .filter(|op| matches!(op, Draw::Line(_, _, _, true)))
                .count(),
            1
        );
    }
}
