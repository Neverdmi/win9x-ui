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
const DEFAULT_SIZE: (u16, u16) = (520, 360);
const MIN_SIZE: (u32, u32) = (440, 240);
const MAX_SIZE: (u32, u32) = (1600, 1200);
#[derive(Clone, Copy)]
struct Layout {
    width: u16,
    height: u16,
}
impl Layout {
    fn new(width: u16, height: u16) -> Self {
        Self {
            width: width.clamp(1, MAX_SIZE.0 as u16),
            height: height.clamp(1, MAX_SIZE.1 as u16),
        }
    }
    fn list(self) -> Rect {
        Rect {
            x: 10,
            y: 80,
            w: self.width.saturating_sub(20).max(1),
            h: self.height.saturating_sub(180).max(1),
        }
    }
    fn rows(self) -> usize {
        usize::from(self.list().h.saturating_sub(4) / 21).max(1)
    }
    fn replay_y(self) -> i16 {
        self.height.saturating_sub(95) as i16
    }
    fn row_at(self, x: i16, y: i16, offset: usize) -> Option<usize> {
        let list = self.list();
        if !list.contains(x, y) || y < list.y + 2 || y >= list.y + 2 + 21 * self.rows() as i16 {
            return None;
        }
        Some(offset + ((y - list.y - 2) / 21) as usize)
    }
}
fn draw(p: &Paint<'_>, menu: &State, selected: usize, layout: Layout, offset: usize) -> Res<()> {
    let s = host::snapshot();
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: layout.width,
            h: layout.height,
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
    let list = layout.list();
    p.fill(list, p.white)?;
    p.frame(list)?;
    for (i, m) in s.macros.iter().enumerate().skip(offset).take(layout.rows()) {
        let y = list.y + 2 + (i - offset) as i16 * 21;
        let (fg, bg) = if i == selected {
            (p.white, p.black)
        } else {
            (p.black, p.white)
        };
        p.fill(
            Rect {
                x: 12,
                y,
                w: list.w.saturating_sub(4).max(1),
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
    p.text(
        10,
        layout.replay_y() + 15,
        "Local replay result:",
        p.black,
        p.gray,
    )?;
    for (i, event) in s.playback.iter().enumerate() {
        let idx = match event {
            host::ScratchEvent::Red => 0,
            host::ScratchEvent::Green => 1,
            host::ScratchEvent::Blue => 2,
        };
        p.fill(
            Rect {
                x: 140 + 55 * i as i16,
                y: layout.replay_y(),
                w: 45,
                h: 28,
            },
            p.colors[idx],
        )?;
    }
    p.text(
        10,
        layout.height.saturating_sub(25) as i16,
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
        DEFAULT_SIZE.0,
        DEFAULT_SIZE.1,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(gray).event_mask(
            EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::STRUCTURE_NOTIFY,
        ),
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
    let mut hints = [0u32; 18];
    hints[0] = (1 << 4) | (1 << 5);
    hints[5] = MIN_SIZE.0;
    hints[6] = MIN_SIZE.1;
    hints[7] = MAX_SIZE.0;
    hints[8] = MAX_SIZE.1;
    c.change_property32(
        PropMode::REPLACE,
        w,
        AtomEnum::WM_NORMAL_HINTS,
        AtomEnum::WM_SIZE_HINTS,
        &hints,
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
    let mut offset = 0usize;
    let mut layout = Layout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
    draw(&p, &state, selected, layout, offset)?;
    if args.len() == 2 {
        assert!(host::begin());
        draw(&p, &state, 0, layout, offset)?;
        host::end(true);
        draw(&p, &state, 0, layout, offset)?;
        assert!(host::play(0));
        draw(&p, &state, 0, layout, offset)?;
        assert_eq!(host::snapshot().playback.len(), 3);
        println!("RECORDER_RUST_X11_PASS fixture-only replay");
        host::new_file();
        return Ok(());
    }
    loop {
        match c.wait_for_event()? {
            Event::ConfigureNotify(e) if e.window == w => {
                layout = Layout::new(e.width, e.height);
                offset = offset.min(host::snapshot().macros.len().saturating_sub(layout.rows()));
                if selected < offset {
                    offset = selected;
                } else if selected >= offset + layout.rows() {
                    offset = selected + 1 - layout.rows();
                }
            }
            Event::ButtonPress(e)
                if (e.detail == 4 || e.detail == 5)
                    && !state.is_open()
                    && layout.list().contains(e.event_x, e.event_y) =>
            {
                offset = if e.detail == 4 {
                    offset.saturating_sub(3)
                } else {
                    (offset + 3).min(host::snapshot().macros.len().saturating_sub(layout.rows()))
                };
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                let open = state.is_open();
                match state.click(e.event_x, e.event_y) {
                    Action::Command(id) => match id.as_str() {
                        "ID_EXIT" => break,
                        "ID_NEW" => {
                            host::new_file();
                            selected = 0;
                            offset = 0;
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
                        } else if let Some(idx) = layout.row_at(e.event_x, e.event_y, offset) {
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
        draw(&p, &state, selected, layout, offset)?;
    }
    host::new_file();
    Ok(())
}
