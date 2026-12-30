#[path = "../recorder_abi.rs"]
mod host;
use std::{error::Error, fs};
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
fn proof() {
    host::prime();
    host::fail_allocate(true);
    assert!(!host::begin());
    assert_eq!(host::snapshot().errors, vec![2000]);
    host::fail_allocate(false);
    assert!(host::begin());
    let s = host::snapshot();
    assert!(s.recording && s.pending_count == 3);
    host::end(false);
    let s = host::snapshot();
    assert!(!s.recording && s.pending_count == 0 && s.macros.is_empty());
    assert!(host::begin());
    host::fail_stop(true);
    host::end(true);
    host::fail_stop(false);
    assert!(host::snapshot().macros.is_empty());
    assert!(host::begin());
    host::end(true);
    let s = host::snapshot();
    assert!(s.changed);
    assert_eq!(
        (s.macros[0].flags, s.macros[0].count, s.macros[0].id),
        (0x110, 3, 1)
    );
    assert!(host::begin());
    host::end(true);
    assert_eq!(host::snapshot().macros[1].id, 2);
    assert!(host::play(1));
    let s = host::snapshot();
    assert!(s.playing);
    assert_eq!(
        s.playback,
        vec![
            host::ScratchEvent::Red,
            host::ScratchEvent::Green,
            host::ScratchEvent::Blue
        ]
    );
    host::stop();
    assert!(!host::snapshot().playing);
    host::new_file();
    let cleared = host::snapshot();
    assert!(cleared.macros.is_empty() && cleared.playback.is_empty() && !cleared.changed);
    assert!(!host::play(0));
    for expected in 1..=16 {
        assert!(host::begin());
        assert!(!host::begin());
        assert!(!host::play(0));
        host::end(true);
        assert_eq!(host::snapshot().macros.last().unwrap().id, expected);
    }
    assert!(!host::begin());
    assert!(!host::play(16));
    assert!(host::play(15));
    host::new_file();
    assert!(host::snapshot().macros.is_empty());
    println!("RECORDER_RUST_LIFECYCLE_PASS allocation failure, discard, record failure, commit, bounded list IDs, isolated fixture replay, stop, cleanup");
}
fn mark(entries: &mut [Entry]) {
    for e in entries {
        match e {
            Entry::Popup { entries, .. } => mark(entries),
            Entry::Item {
                command, enabled, ..
            } => {
                *enabled = matches!(
                    command.as_str(),
                    "ID_NEW" | "ID_EXIT" | "ID_RECORD" | "ID_PLAYBACK"
                )
            }
            _ => {}
        }
    }
}
fn caption(rc: &str) -> Res<String> {
    for line in rc.lines() {
        let line = line.trim_start();
        if line.starts_with("M_CAPTION,") {
            if let Some((_, s)) = line.split_once('"') {
                if let Some((v, _)) = s.split_once('"') {
                    return Ok(v.into());
                }
            }
        }
    }
    Err("title resource missing".into())
}
struct Paint<'a> {
    c: &'a RustConnection,
    w: u32,
    gc: u32,
    gray: u32,
    black: u32,
    white: u32,
    colors: [u32; 3],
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
    fn text(&self, x: i16, y: i16, s: &str, fg: u32, bg: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?
            .check()?;
        self.c
            .image_text8(self.w, self.gc, x, y, s.as_bytes())?
            .check()?;
        Ok(())
    }
}
const STOP: Rect = Rect {
    x: 10,
    y: 40,
    w: 140,
    h: 28,
};
const DISCARD: Rect = Rect {
    x: 160,
    y: 40,
    w: 120,
    h: 28,
};
const PBSTOP: Rect = Rect {
    x: 290,
    y: 40,
    w: 130,
    h: 28,
};
fn draw(p: &Paint<'_>, menu: &State, selected: usize) -> Res<()> {
    let s = host::snapshot();
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: 520,
            h: 360,
        },
        p.gray,
    )?;
    if s.recording {
        p.frame(STOP)?;
        p.text(20, 58, "Keep fixture", p.black, p.gray)?;
        p.frame(DISCARD)?;
        p.text(170, 58, "Discard fixture", p.black, p.gray)?;
    } else {
        p.text(
            10,
            58,
            "Macro > Record creates only a synthetic color fixture.",
            p.black,
            p.gray,
        )?;
    }
    if s.playing {
        p.frame(PBSTOP)?;
        p.text(300, 58, "Stop preview", p.black, p.gray)?;
    }
    p.fill(
        Rect {
            x: 10,
            y: 80,
            w: 500,
            h: 180,
        },
        p.white,
    )?;
    p.frame(Rect {
        x: 10,
        y: 80,
        w: 500,
        h: 180,
    })?;
    for (i, m) in s.macros.iter().enumerate().take(8) {
        let y = 82 + i as i16 * 21;
        let (fg, bg) = if i == selected {
            (p.white, p.black)
        } else {
            (p.black, p.white)
        };
        p.fill(
            Rect {
                x: 12,
                y,
                w: 496,
                h: 20,
            },
            bg,
        )?;
        p.text(
            18,
            y + 14,
            &format!("Fixture #{}   {} in-process color events", m.id, m.count),
            fg,
            bg,
        )?;
    }
    p.text(10, 280, "Local replay result:", p.black, p.gray)?;
    for (i, event) in s.playback.iter().enumerate() {
        let idx = match event {
            host::ScratchEvent::Red => 0,
            host::ScratchEvent::Green => 1,
            host::ScratchEvent::Blue => 2,
        };
        p.fill(
            Rect {
                x: 140 + 55 * i as i16,
                y: 265,
                w: 45,
                h: 28,
            },
            p.colors[idx],
        )?;
    }
    p.text(
        10,
        335,
        "No input capture, hotkeys, global hooks, or OS event replay.",
        p.black,
        p.gray,
    )?;
    for row in menu.bars().iter().chain(menu.panels().iter().flatten()) {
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
fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        proof();
        return Ok(());
    }
    if args.is_empty() || args.len() > 2 || args.len() == 2 && args[1] != "--smoke" {
        return Err("usage: recorder-native RECORDER.RC [--smoke]".into());
    }
    let mut menu = read_menu(&args[0], "RMENU")?;
    mark(&mut menu.entries);
    let mut state = State::new(menu);
    let title = caption(&fs::read_to_string(&args[0])?)?;
    host::prime();
    let (c, n) = x11rb::connect(None)?;
    let s = &c.setup().roots[n];
    let w = c.generate_id()?;
    let gc = c.generate_id()?;
    let color =
        |r, g, b| -> Res<u32> { Ok(c.alloc_color(s.default_colormap, r, g, b)?.reply()?.pixel) };
    let gray = color(0xc000, 0xc000, 0xc000)?;
    let colors = [
        color(0xa000, 0, 0)?,
        color(0, 0xa000, 0)?,
        color(0, 0, 0xa000)?,
    ];
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        w,
        s.root,
        0,
        0,
        520,
        360,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(gray)
            .event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS),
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
        title.as_bytes(),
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
        colors,
    };
    let mut selected = 0usize;
    draw(&p, &state, selected)?;
    if args.len() == 2 {
        assert!(host::begin());
        draw(&p, &state, 0)?;
        host::end(true);
        draw(&p, &state, 0)?;
        assert!(host::play(0));
        draw(&p, &state, 0)?;
        assert_eq!(host::snapshot().playback.len(), 3);
        println!("RECORDER_RUST_X11_PASS fixture-only replay");
        host::new_file();
        return Ok(());
    }
    loop {
        match c.wait_for_event()? {
            Event::ButtonPress(e) if e.detail == 1 => {
                let open = state.is_open();
                match state.click(e.event_x, e.event_y) {
                    Action::Command(id) => match id.as_str() {
                        "ID_EXIT" => break,
                        "ID_NEW" => {
                            host::new_file();
                            selected = 0;
                        }
                        "ID_RECORD" => {
                            if !host::snapshot().recording {
                                host::begin();
                            }
                        }
                        "ID_PLAYBACK" => {
                            host::play(selected);
                        }
                        _ => {}
                    },
                    Action::None if !open => {
                        if STOP.contains(e.event_x, e.event_y) && host::snapshot().recording {
                            host::end(true);
                        } else if DISCARD.contains(e.event_x, e.event_y)
                            && host::snapshot().recording
                        {
                            host::end(false);
                        } else if PBSTOP.contains(e.event_x, e.event_y) {
                            host::stop();
                        } else if e.event_y >= 82 && e.event_y < 250 {
                            let idx = ((e.event_y - 82) / 21) as usize;
                            if idx < host::snapshot().macros.len() {
                                selected = idx;
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::ClientMessage(e) if e.type_ == proto && e.data.as_data32()[0] == delete => break,
            _ => {}
        }
        draw(&p, &state, selected)?;
    }
    host::new_file();
    Ok(())
}
