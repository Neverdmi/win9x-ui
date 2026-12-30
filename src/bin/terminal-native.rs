#[path = "../terminal_abi.rs"]
mod host;
#[path = "../terminal_pty.rs"]
mod pty;
#[path = "../file_edit_viewport.rs"]
mod viewport;
use std::{
    error::Error,
    thread,
    time::{Duration, Instant},
};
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
fn demo(rows: usize, cols: usize) {
    host::reset();
    host::resize(rows, cols);
    host::feed(b"Terminal scratch transcript\r\n\x1b[1mANSI terminal handler\x1b[0m\r\nTab:\tcolumn 8\r\n\x1b[6;3HCursor moved by native CSI parser\r\nType here: ");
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
    host::reset();
    host::feed(b"preserve text");
    host::resize(36, 120);
    assert_eq!(host::dimensions(), (36, 120));
    assert_eq!(&host::row(0)[..13], b"preserve text");
    host::resize(12, 8);
    assert_eq!(host::dimensions(), (12, 8));
    assert_eq!(&host::row(0)[..], b"preserve");
    host::resize(24, 80);
    assert_eq!(&host::row(0)[..13], b"preserve text");
    for _ in 0..30 {
        host::feed(b"\r\nline");
    }
    host::scroll(2000);
    assert!(!host::at_bottom());
    assert_eq!(&host::row(0)[..13], b"preserve text");
    host::follow();
    println!("TERMINAL_RESIZE_SCROLLBACK_PASS");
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
fn grid(width: u16, height: u16) -> (usize, usize) {
    (
        (height.saturating_sub(56) as usize / 16).clamp(1, 250),
        (width.saturating_sub(16) as usize / 6).clamp(1, 700),
    )
}
fn draw(p: &Paint<'_>, state: &State, live: bool, width: u16, height: u16) -> Res<()> {
    let (rows, cols) = host::dimensions();
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        },
        p.white,
    )?;
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: width,
            h: 26,
        },
        p.gray,
    )?;
    for r in 0..rows {
        let row = host::row(r);
        let y = 40 + r as i16 * 16;
        // Consecutive equal attributes form render runs. Text cells and
        // attributes are not reconstructed from a screenshot.
        let mut col = 0usize;
        while col < cols {
            let a = host::attribute(r, col);
            let mut end = col + 1;
            while end < cols && end - col < 250 && host::attribute(r, end) == a {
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
    if host::at_bottom() {
        p.fill(
            Rect {
                x: 8 + c as i16 * 6,
                y: 42 + r as i16 * 16,
                w: 6,
                h: 2,
            },
            p.black,
        )?;
    }
    p.fill(
        Rect {
            x: 0,
            y: height.saturating_sub(20) as i16,
            w: width,
            h: 20,
        },
        p.gray,
    )?;
    p.text(
        5,
        height.saturating_sub(6) as i16,
        if !host::at_bottom() {
            b"Scrollback (wheel down to return)"
        } else if live {
            b"Bash - local terminal"
        } else {
            b"Scratch transcript; no connection or device access."
        },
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

fn key_bytes(k: u32, ctrl: bool, alt: bool) -> Vec<u8> {
    let mut result = if ctrl {
        match k {
            0x20 | 0x40 => vec![0],
            0x41..=0x5f | 0x61..=0x7a => vec![(k as u8) & 0x1f],
            0x3f => vec![0x7f],
            _ => vec![],
        }
    } else {
        match k {
            0xff1b => vec![27],
            0xff0d | 0xff8d => vec![13],
            0xff08 => vec![127],
            0xff09 => vec![9],
            0xff51 => b"\x1b[D".to_vec(),
            0xff52 => b"\x1b[A".to_vec(),
            0xff53 => b"\x1b[C".to_vec(),
            0xff54 => b"\x1b[B".to_vec(),
            0xff50 => b"\x1b[H".to_vec(),
            0xff57 => b"\x1b[F".to_vec(),
            0xff63 => b"\x1b[2~".to_vec(),
            0xffff => b"\x1b[3~".to_vec(),
            0xff55 => b"\x1b[5~".to_vec(),
            0xff56 => b"\x1b[6~".to_vec(),
            32..=126 => vec![k as u8],
            _ => vec![],
        }
    };
    if alt && !result.is_empty() && result[0] != 27 {
        result.insert(0, 27);
    }
    result
}
fn screen_text() -> Vec<u8> {
    let mut bytes = Vec::new();
    for r in 0..host::dimensions().0 {
        bytes.extend(host::row(r));
        bytes.push(b'\n');
    }
    bytes
}
fn wait_marker(shell: &mut pty::Shell, output: &mut pty::Output, marker: &[u8]) -> Res<()> {
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        let (_, ended) = shell.pump(output)?;
        if screen_text().windows(marker.len()).any(|w| w == marker) {
            return Ok(());
        }
        if ended {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err(format!(
        "missing PTY marker {:?}: {}",
        String::from_utf8_lossy(marker),
        String::from_utf8_lossy(&screen_text())
    )
    .into())
}
fn check_shell_size(
    shell: &mut pty::Shell,
    output: &mut pty::Output,
    rows: usize,
    cols: usize,
) -> Res<bool> {
    // Linux stty reads the slave's window size. WSL1 has incomplete PTY
    // emulation and fails stty's preliminary termios check; TIOCGWINSZ on
    // the master was still verified immediately after the resize.
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let wsl1 = release.starts_with("4.4.") && release.trim().ends_with("-Microsoft");
    if wsl1 {
        println!(
            "WSL1: shell stty unsupported; master TIOCGWINSZ readback validated {rows}x{cols}"
        );
        return Ok(false);
    }
    shell.send(b"stty size\r")?;
    wait_marker(shell, output, format!("{rows} {cols}").as_bytes())?;
    Ok(true)
}
fn pty_proof() -> Res<()> {
    host::reset();
    let mut shell = pty::Shell::start()?;
    let mut output = pty::Output::default();
    assert_eq!(key_bytes(b'c' as u32, true, false), [3]);
    assert_eq!(key_bytes(0xff52, false, false), b"\x1b[A");
    assert_eq!(key_bytes(0xff08, false, false), [127]);
    shell.send(b"tty; printf 'WIN31_%s\\n' 'PTY_LIVE'\r")?;
    wait_marker(&mut shell, &mut output, b"WIN31_PTY_LIVE")?;
    assert!(screen_text().windows(9).any(|w| w == b"/dev/pts/"));
    host::resize(36, 100);
    shell.resize(36, 100, 616, 632)?;
    let shell_sizes = check_shell_size(&mut shell, &mut output, 36, 100)?;
    host::resize(12, 40);
    shell.resize(12, 40, 256, 248)?;
    let shell_sizes = check_shell_size(&mut shell, &mut output, 12, 40)? && shell_sizes;
    if shell_sizes {
        println!("TERMINAL_PTY_RESIZE_PASS actual stty 36x100 and 12x40");
    } else {
        println!("TERMINAL_PTY_RESIZE_WSL1_MASTER_READBACK_PASS");
    }
    shell.send(b"sleep 30\r")?;
    thread::sleep(Duration::from_millis(250));
    shell.send(&key_bytes(b'c' as u32, true, false))?;
    shell.send(b"printf 'WIN31_%s\\n' 'INTERRUPTED'\r")?;
    wait_marker(&mut shell, &mut output, b"WIN31_INTERRUPTED")?;
    println!("TERMINAL_PTY_PASS actual Bash, controlling PTY, output parser, Ctrl+C");
    Ok(())
}

fn main() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        proof();
        return Ok(());
    }
    if args == ["--pty-proof"] {
        return pty_proof();
    }
    if args.is_empty()
        || args.len() > 2
        || args.len() == 2
            && !matches!(args[1].as_str(), "--smoke" | "--scratch" | "--pty-x11-test")
    {
        return Err("usage: terminal-native DYNACOMM.RC [--scratch|--smoke|--pty-x11-test]".into());
    }
    let smoke = args.get(1).is_some_and(|a| a == "--smoke");
    let test_screen = args.get(1).is_some_and(|a| a == "--pty-x11-test");
    let live = !smoke && args.get(1).is_none_or(|a| a != "--scratch");
    let mut menu = read_menu(&args[0], "Terminal")?;
    mark(&mut menu.entries);
    let mut state = State::new(menu);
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
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
    )?
    .check()?;
    viewport::hints(&c, w, (240, 152), None)?;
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
    let test_atom = if test_screen {
        Some(
            c.intern_atom(false, b"_WIN31_TERMINAL_TEST_SCREEN")?
                .reply()?
                .atom,
        )
    } else {
        None
    };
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
    let (mut width, mut height) = (500, 440);
    let (mut rows, mut cols) = grid(width, height);
    let mut shell = if live {
        host::reset();
        host::resize(rows, cols);
        Some(pty::Shell::start()?)
    } else {
        demo(rows, cols);
        None
    };
    let mut output = pty::Output::default();
    draw(&p, &state, live, width, height)?;
    if smoke {
        assert_eq!(host::row(5)[2], b'C');
        host::feed(b"Test");
        draw(&p, &state, false, width, height)?;
        assert_eq!(c.get_geometry(w)?.reply()?.width, 500);
        println!("TERMINAL_ORIGINAL_X11_PASS");
        return Ok(());
    }
    'event_loop: loop {
        let mut dirty = false;
        if let Some(pty) = &mut shell {
            let (changed, ended) = pty.pump(&mut output)?;
            dirty |= changed;
            if ended {
                break;
            }
        }
        // Never block on X11 while the child has terminal output.
        for _ in 0..32 {
            let Some(event) = c.poll_for_event()? else {
                break;
            };
            dirty = true;
            match event {
                Event::ConfigureNotify(e) if e.window == w => {
                    width = e.width;
                    height = e.height;
                    let new = grid(width, height);
                    if new != (rows, cols) {
                        (rows, cols) = new;
                        host::resize(rows, cols);
                        if let Some(pty) = &shell {
                            pty.resize(rows, cols, width, height)?;
                        }
                    }
                }
                Event::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                    if !state.is_open() {
                        host::scroll(if e.detail == 4 { 3 } else { -3 });
                    }
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    if let Action::Command(id) = state.click(e.event_x, e.event_y) {
                        match id.as_str() {
                            "FMEXIT" => break 'event_loop,
                            "FMNEW" => {
                                if live {
                                    drop(shell.take());
                                    host::reset();
                                    host::resize(rows, cols);
                                    output = pty::Output::default();
                                    shell = Some(pty::Shell::start()?);
                                } else {
                                    demo(rows, cols);
                                }
                            }
                            "EMCLEAR" => host::clear(),
                            _ => {}
                        }
                    }
                }
                Event::KeyPress(e) => {
                    use x11rb::protocol::xproto::KeyButMask;
                    let keys = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    let base = keys.first().copied().unwrap_or(0);
                    let shift = e.state.contains(KeyButMask::SHIFT);
                    let caps = e.state.contains(KeyButMask::LOCK)
                        && (b'a' as u32..=b'z' as u32).contains(&base);
                    let k = keys
                        .get(usize::from(shift ^ caps))
                        .copied()
                        .filter(|k| *k != 0)
                        .unwrap_or(base);
                    if k == 0xff1b && state.is_open() {
                        state.close();
                    } else if let Some(pty) = &mut shell {
                        host::follow();
                        pty.send(&key_bytes(
                            k,
                            e.state.contains(KeyButMask::CONTROL),
                            e.state.contains(KeyButMask::MOD1),
                        ))?;
                    } else {
                        host::follow();
                        match k {
                            0xff1b => break 'event_loop,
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
                }
                Event::ClientMessage(e) if e.type_ == proto && e.data.as_data32()[0] == delete => {
                    break 'event_loop
                }
                _ => {}
            }
        }
        if dirty {
            draw(&p, &state, live, width, height)?;
            // Opt-in test instrumentation limited to isolated Xvfb testing.
            // A normal shell window never publishes its terminal contents.
            if let Some(atom) = test_atom {
                c.change_property8(PropMode::REPLACE, w, atom, AtomEnum::STRING, &screen_text())?
                    .check()?;
                c.flush()?;
            }
        } else {
            thread::sleep(Duration::from_millis(10));
        }
    }
    Ok(())
}
