#[path = "../printman_abi.rs"]
mod host;
#[path = "../resize_menu_min.rs"]
mod resize_menu_min;
use std::{error::Error, fs};
use win31_linux::{
    abi::Defines,
    model::{label, Action, Rect, State},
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
type ResultT<T> = Result<T, Box<dyn Error>>;
fn resolve(defs: &Defines, id: &str) -> Option<u16> {
    if let Some((base, offset)) = id.split_once('+') {
        return defs.resolve(base)?.checked_add(offset.parse().ok()?);
    }
    defs.resolve(id)
}
fn allowed(id: u16) -> bool {
    matches!(id,2..=4|10..=12|25|51|52|54|100..=102)
}
fn mark(entries: &mut [Entry], defs: &Defines) {
    for entry in entries {
        match entry {
            Entry::Popup { entries, .. } => mark(entries, defs),
            Entry::Item {
                command, enabled, ..
            } => *enabled &= resolve(defs, command).is_some_and(allowed),
            _ => {}
        }
    }
}
fn get_string(rc: &str, key: &str) -> ResultT<String> {
    for line in rc.lines() {
        let line = line.trim_start();
        if line.split(|c: char| c.is_whitespace() || c == ',').next() != Some(key) {
            continue;
        }
        if let Some((_, rest)) = line.split_once('"') {
            if let Some((s, _)) = rest.split_once('"') {
                return Ok(s.into());
            }
        }
    }
    Err(format!("missing resource string {key}").into())
}
fn proof() -> ResultT<()> {
    host::start();
    assert!(host::select(2));
    assert_eq!(host::snapshot().selected, 1);
    assert!(host::command(2, true));
    assert_eq!(host::snapshot().paused, 1);
    host::command(3, true);
    assert_eq!(host::snapshot().paused, 0);
    host::command(4, false);
    assert_eq!(host::snapshot().jobs.len(), 2);
    assert_eq!(host::snapshot().paused, 0);
    host::command(4, true);
    let s = host::snapshot();
    assert_eq!((s.jobs.len(), s.deletions), (1, 1));
    assert!(host::select(1));
    host::command(4, true);
    let s = host::snapshot();
    assert_eq!((s.kind, s.resets), (-1, 1));
    host::command(12, true);
    host::command(102, true);
    host::command(51, true);
    host::command(52, true);
    host::command(54, true);
    let s = host::snapshot();
    assert_eq!(
        (s.priority, s.alert, s.time, s.size, s.writes, s.refresh),
        (2, 102, true, true, 4, 1)
    );
    assert!(!host::command(29, true));
    assert!(!host::select(99));
    host::command(25, true);
    assert!(host::snapshot().closed);
    println!("PRINTMAN_ORIGINAL_HANDLER_PASS {:?}", host::snapshot());
    Ok(())
}
struct Paint<'a> {
    c: &'a RustConnection,
    w: u32,
    width: u16,
    height: u16,
    gc: u32,
    gray: u32,
    white: u32,
    black: u32,
    blue: u32,
}
impl Paint<'_> {
    fn fill(&self, b: Rect, pixel: u32) -> ResultT<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?
            .check()?;
        self.c
            .poly_fill_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: b.x,
                    y: b.y,
                    width: b.w,
                    height: b.h,
                }],
            )?
            .check()?;
        Ok(())
    }
    fn frame(&self, b: Rect) -> ResultT<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.black))?
            .check()?;
        self.c
            .poly_rectangle(
                self.w,
                self.gc,
                &[Rectangle {
                    x: b.x,
                    y: b.y,
                    width: b.w.saturating_sub(1),
                    height: b.h.saturating_sub(1),
                }],
            )?
            .check()?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, s: &str, fg: u32, bg: u32) -> ResultT<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?
            .check()?;
        let bytes: Vec<_> = s
            .chars()
            .map(|q| if q.is_ascii() { q as u8 } else { b'?' })
            .take(usize::from(self.width.saturating_sub(x.max(0) as u16) / 6).min(120))
            .collect();
        self.c.image_text8(self.w, self.gc, x, y, &bytes)?.check()?;
        Ok(())
    }
}
fn draw(
    p: &Paint<'_>,
    m: &State,
    buttons: &[(Rect, String, u16)],
    status: &[String],
    confirm: bool,
) -> ResultT<()> {
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: p.width,
            h: p.height,
        },
        p.gray,
    )?;
    let s = host::snapshot();
    for (r, title, _) in buttons {
        p.frame(*r)?;
        p.text(r.x + 9, r.y + 20, &label(title), p.black, p.gray)?;
    }
    p.fill(
        Rect {
            x: 8,
            y: 70,
            w: p.width.saturating_sub(16),
            h: p.height.saturating_sub(130),
        },
        p.white,
    )?;
    p.frame(Rect {
        x: 8,
        y: 70,
        w: 524,
        h: 180,
    })?;
    let port = if s.paused != 0 {
        &status[0]
    } else if s.kind == -1 {
        &status[1]
    } else {
        &status[2]
    };
    let (fg, bg) = if s.selected == -1 {
        (p.white, p.blue)
    } else {
        (p.black, p.white)
    };
    p.fill(
        Rect {
            x: 10,
            y: 72,
            w: p.width.saturating_sub(20),
            h: 20,
        },
        bg,
    )?;
    p.text(14, 85, &format!("Local scratch queue [{port}]"), fg, bg)?;
    for (i, job) in s.jobs.iter().enumerate() {
        let y = 93 + i as i16 * 21;
        let (fg, bg) = if s.selected == i as i16 {
            (p.white, p.blue)
        } else {
            (p.black, p.white)
        };
        p.fill(
            Rect {
                x: 10,
                y,
                w: p.width.saturating_sub(20),
                h: 20,
            },
            bg,
        )?;
        let extra = format!(
            "{}{}",
            if s.time { " 12:00" } else { "" },
            if s.size { " 1K" } else { "" }
        );
        p.text(32, y + 14, &format!("{job}{extra}"), fg, bg)?;
    }
    p.text(
        12,
        p.height.saturating_sub(40) as i16,
        "Scratch queue only; no real printer or spooler access.",
        p.black,
        p.gray,
    )?;
    p.text(
        12,
        p.height.saturating_sub(21) as i16,
        if confirm {
            "Press Delete again to confirm scratch job removal."
        } else {
            "Select document or queue, then choose an operation."
        },
        p.black,
        p.gray,
    )?;
    for row in m.bars().iter().chain(m.panels().iter().flatten()) {
        p.fill(row.area, p.gray)?;
        p.frame(row.area)?;
        if !row.separator {
            p.text(
                row.area.x + 7,
                row.area.y + 17,
                &row.label,
                if row.enabled { p.black } else { p.white },
                p.gray,
            )?;
        }
    }
    p.c.flush()?;
    Ok(())
}
fn main() -> ResultT<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        return proof();
    }
    if args.len() < 3 || args.len() > 4 || args.len() == 4 && args[3] != "--smoke" {
        return Err("usage: printman-native SPOOLER.H SPOOLIDS.H SPOOLER.RC [--smoke]".into());
    }
    let defs = Defines::parse(&format!(
        "{}\n{}",
        fs::read_to_string(&args[0])?,
        fs::read_to_string(&args[1])?
    ));
    let rc = fs::read_to_string(&args[2])?;
    let mut menu = read_menu(&args[2], "1L")?;
    mark(&mut menu.entries, &defs);
    let mut state = State::new(menu);
    let min = resize_menu_min::minimum_with_menus(&state, (360, 210));
    let width = 540u16.max(min.0);
    let height = 310u16.max(min.1);
    let keys = ["IDS_PAUSEBTN", "IDS_RESUMEBTN", "IDS_ABORTBTN"];
    let mut buttons = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        buttons.push((
            Rect {
                x: 8 + i as i16 * 115,
                y: 34,
                w: 108,
                h: 30,
            },
            get_string(&rc, key)?,
            defs.resolve(["ID_PAUSE", "ID_RESUME", "ID_ABORT"][i])
                .ok_or("button ID missing")?,
        ));
    }
    let status = ["IDS_SERVERPAUSE", "IDS_SERVEREOF", "IDS_SERVERTEXT"]
        .iter()
        .map(|s| get_string(&rc, s))
        .collect::<Result<Vec<_>, _>>()?;
    let title = get_string(&rc, "IDS_NAME")?;
    host::start();
    let (c, idx) = x11rb::connect(None)?;
    let s = &c.setup().roots[idx];
    let w = c.generate_id()?;
    let gc = c.generate_id()?;
    let gray = c
        .alloc_color(s.default_colormap, 0xc000, 0xc000, 0xc000)?
        .reply()?
        .pixel;
    let blue = c
        .alloc_color(s.default_colormap, 0, 0, 0x8000)?
        .reply()?
        .pixel;
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        w,
        s.root,
        0,
        0,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(gray).event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::KEY_PRESS
                | EventMask::STRUCTURE_NOTIFY,
        ),
    )?
    .check()?;
    let wm_protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let wm_delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(
        PropMode::REPLACE,
        w,
        wm_protocols,
        AtomEnum::ATOM,
        &[wm_delete],
    )?
    .check()?;
    c.change_property8(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        title.as_bytes(),
    )?
    .check()?;
    let font = c.generate_id()?;
    c.open_font(font, b"fixed")?.check()?;
    c.create_gc(gc, w, &CreateGCAux::new().font(font))?
        .check()?;
    let mut normal = [0u32; 18];
    normal[0] = 1 << 4;
    normal[5] = u32::from(min.0);
    normal[6] = u32::from(min.1);
    c.change_property32(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NORMAL_HINTS,
        AtomEnum::WM_SIZE_HINTS,
        &normal,
    )?
    .check()?;
    c.map_window(w)?.check()?;
    let mut paint = Paint {
        c: &c,
        w,
        width,
        height,
        gc,
        gray,
        white: s.white_pixel,
        black: s.black_pixel,
        blue,
    };
    draw(&paint, &state, &buttons, &status, false)?;
    if args.len() == 4 {
        host::select(2);
        host::command(2, true);
        draw(&paint, &state, &buttons, &status, false)?;
        assert_eq!(host::snapshot().paused, 1);
        host::command(3, true);
        host::command(4, true);
        draw(&paint, &state, &buttons, &status, false)?;
        assert_eq!(host::snapshot().jobs.len(), 1);
        assert_eq!(c.get_geometry(w)?.reply()?.width, width);
        println!(
            "PRINTMAN_ORIGINAL_X11_PASS queue state {:?}",
            host::snapshot()
        );
        return Ok(());
    }
    let mut confirm = false;
    while !host::snapshot().closed {
        match c.wait_for_event()? {
            Event::Expose(_) => {}
            Event::ConfigureNotify(e) if e.window == w => {
                paint.width = e.width;
                paint.height = e.height;
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                let open = state.is_open();
                match state.click(e.event_x, e.event_y) {
                    Action::Command(id) => {
                        if let Some(id) = resolve(&defs, &id).filter(|id| allowed(*id)) {
                            host::command(id, true);
                            confirm = false;
                        }
                    }
                    Action::None if !open => {
                        if let Some((_, _, id)) = buttons
                            .iter()
                            .find(|(r, _, _)| r.contains(e.event_x, e.event_y))
                        {
                            if *id == 4 && !confirm {
                                confirm = true;
                            } else {
                                host::command(*id, true);
                                confirm = false;
                            }
                        } else if e.event_x >= 10
                            && e.event_x < paint.width.saturating_sub(10) as i16
                            && e.event_y >= 72
                            && e.event_y < paint.height.saturating_sub(60) as i16
                        {
                            let row = if e.event_y < 93 {
                                0
                            } else {
                                1 + (e.event_y - 93) / 21
                            };
                            host::select(row);
                            confirm = false;
                        }
                    }
                    _ => {}
                }
            }
            Event::KeyPress(e) => {
                let k = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                if k.contains(&0xff1b) {
                    if state.is_open() {
                        state.close();
                    } else if confirm {
                        confirm = false;
                    } else {
                        host::command(25, true);
                    }
                }
            }
            Event::ClientMessage(e)
                if e.type_ == wm_protocols && e.data.as_data32()[0] == wm_delete =>
            {
                host::command(25, true);
            }
            Event::DestroyNotify(e) if e.window == w => return Ok(()),
            _ => {}
        }
        draw(&paint, &state, &buttons, &status, confirm)?;
    }
    Ok(())
}
