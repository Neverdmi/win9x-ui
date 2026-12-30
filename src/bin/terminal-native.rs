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
    host::feed(b"\x1b[1;96mWinUI Terminal\x1b[0m  \x1b[90m- native Rust / X11\x1b[0m\r\n");
    host::feed(b"\x1b[1;32mANSI colors\x1b[0m  \x1b[31mred\x1b[0m  \x1b[33myellow\x1b[0m  \x1b[34mblue\x1b[0m\r\n");
    host::feed("UTF-8  \x1b[96mПривет, мир!  ┌─┬─┐\x1b[0m\r\n".as_bytes());
    host::feed(b"\x1b[4mUnderline\x1b[0m   \x1b[7m Reverse \x1b[0m   \x1b[1mBold\x1b[0m\r\n");
    host::feed(b"\x1b[6;3HColor gradients: 256 / truecolor\r\n");
    for n in 0..24 {
        let r = 35 + n * 9;
        let g = 75 + n * 5;
        let b = 180 - n * 4;
        host::feed(format!("\x1b[48;2;{r};{g};{b}m  ").as_bytes());
    }
    host::feed(b"\x1b[0m\r\n\r\n\x1b[90mScratch preview (no shell connected)\x1b[0m\r\n\x1b[1;92mnever@linux\x1b[0m:\x1b[94m~\x1b[0m$ ");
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
    host::feed(b"\x1b[2J\x1b[H");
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
    host::reset();
    host::feed(b"\x1b[31;44;1mA\x1b[38;5;196;48;2;10;20;30mB\x1b[7mC\x1b[0mD");
    assert_eq!(host::colors(host::attribute(0, 0)), (0xa40000, 0x1645aa));
    assert_eq!(host::colors(host::attribute(0, 1)), (0xff0000, 0x0a141e));
    assert_eq!(host::colors(host::attribute(0, 2)), (0x0a141e, 0xff0000));
    assert_eq!(
        host::colors(host::attribute(0, 3)),
        (host::DEFAULT_FG, host::DEFAULT_BG)
    );
    assert_eq!(host::attribute(0, 1) & 1, 1);
    host::feed(b"\x1b[?1049h\x1b[?25lALT");
    assert_eq!(&host::row(0)[..3], b"ALT");
    assert!(!host::cursor_visible());
    host::feed(b"\x1b[?1049l");
    assert_eq!(&host::row(0)[..4], b"ABCD");
    assert!(host::cursor_visible());
    host::feed(b"\x1b]52;c;not-printed\x07\x1bPnot-printed\x1b\\");
    assert_eq!(&host::row(0)[..5], b"ABCD ");
    host::feed(b"\x1b[?1h");
    assert_eq!(key_bytes(0xff52, false, false), b"\x1bOA");
    host::feed(b"\x1b[?1l\x1b[5;3H\x1b[6n");
    assert_eq!(host::responses(), b"\x1b[5;3R");
    host::reset();
    for b in "Привет, мир! ┌─┐".bytes() {
        host::feed(&[b]);
    }
    assert!(String::from_utf8(host::row(0))
        .unwrap()
        .starts_with("Привет, мир! ┌─┐"));
    assert_eq!(key_bytes(0x6c1, false, false), "а".as_bytes());
    assert_eq!(key_bytes(0x01000416, false, false), "Ж".as_bytes());
    println!("TERMINAL_UTF8_PASS split Cyrillic, line drawing, Unicode and legacy keysyms");
    println!("TERMINAL_COLORS_VT_PASS truecolor,256-color,inverse,alternate,private modes,DSR");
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
                command,
                enabled,
                label,
                ..
            } => {
                *enabled = matches!(
                    command.as_str(),
                    "FMNEW" | "FMEXIT" | "EMCLEAR" | "EMCOPY" | "EMPASTE" | "EMSELECTALL"
                );
                if command == "EMCOPY" {
                    *label = "&Copy    Ctrl+Shift+C".into();
                }
                if command == "EMPASTE" {
                    *label = "&Paste   Ctrl+Shift+V".into();
                }
            }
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
    masks: (u32, u32, u32),
    text_font: u32,
    bold_font: u32,
    unicode_font: bool,
    ui_font: u32,
}
impl Paint<'_> {
    fn rgb(&self, rgb: u32) -> u32 {
        let scale = |c: u32, m: u32| {
            if m == 0 {
                0
            } else {
                let shift = m.trailing_zeros();
                (((u64::from(c) * u64::from(m >> shift) + 127) / 255) as u32) << shift
            }
        };
        scale(rgb >> 16, self.masks.0)
            | scale((rgb >> 8) & 255, self.masks.1)
            | scale(rgb & 255, self.masks.2)
    }
    fn glyphs(&self, x: i16, y: i16, chars: &[char], fg: u32, bg: u32, bold: bool) -> Res<()> {
        let font = if bold { self.bold_font } else { self.text_font };
        self.c.change_gc(
            self.gc,
            &ChangeGCAux::new().font(font).foreground(fg).background(bg),
        )?;
        if self.unicode_font {
            use x11rb::protocol::xproto::Char2b;
            let glyphs = chars
                .iter()
                .map(|&ch| {
                    let code = if ch as u32 <= 0xffff {
                        ch as u16
                    } else {
                        0x25a1
                    };
                    Char2b {
                        byte1: (code >> 8) as u8,
                        byte2: code as u8,
                    }
                })
                .collect::<Vec<_>>();
            self.c.image_text16(self.w, self.gc, x, y, &glyphs)?;
        } else {
            let glyphs = chars
                .iter()
                .map(|&ch| if ch.is_ascii() { ch as u8 } else { b'?' })
                .collect::<Vec<_>>();
            self.c.image_text8(self.w, self.gc, x, y, &glyphs)?;
        }
        Ok(())
    }
    fn fill(&self, r: Rect, pixel: u32) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(pixel))?;
        self.c.poly_fill_rectangle(
            self.w,
            self.gc,
            &[Rectangle {
                x: r.x,
                y: r.y,
                width: r.w,
                height: r.h,
            }],
        )?;
        Ok(())
    }
    fn frame(&self, r: Rect) -> Res<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.black))?;
        self.c.poly_rectangle(
            self.w,
            self.gc,
            &[Rectangle {
                x: r.x,
                y: r.y,
                width: r.w.saturating_sub(1),
                height: r.h.saturating_sub(1),
            }],
        )?;
        Ok(())
    }
    fn text(&self, x: i16, y: i16, b: &[u8], fg: u32, bg: u32) -> Res<()> {
        self.c.change_gc(
            self.gc,
            &ChangeGCAux::new()
                .font(self.ui_font)
                .foreground(fg)
                .background(bg),
        )?;
        self.c.image_text8(self.w, self.gc, x, y, b)?;
        Ok(())
    }
}
fn grid(width: u16, height: u16) -> (usize, usize) {
    (
        (height.saturating_sub(56) as usize / 16).clamp(1, 250),
        (width.saturating_sub(16) as usize / 6).clamp(1, 700),
    )
}
fn draw(
    p: &Paint<'_>,
    state: &State,
    live: bool,
    width: u16,
    height: u16,
    selection: Option<(usize, usize)>,
) -> Res<()> {
    let (rows, cols) = host::dimensions();
    p.fill(
        Rect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        },
        p.rgb(host::DEFAULT_BG),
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
        let row = host::characters(r);
        let styles = host::styles(r);
        let y = 40 + r as i16 * 16;
        // Consecutive equal attributes form render runs. Text cells and
        // attributes are not reconstructed from a screenshot.
        let mut col = 0usize;
        while col < cols {
            let is_selected =
                |c| selection.is_some_and(|(a, b)| (a.min(b)..=a.max(b)).contains(&(r * cols + c)));
            let a = styles[col];
            let selected = is_selected(col);
            let mut end = col + 1;
            while end < cols && end - col < 250 && styles[end] == a && is_selected(end) == selected
            {
                end += 1;
            }
            let (fg, bg) = if selected {
                (0xffffff, 0x000080)
            } else {
                host::colors(a)
            };
            let (fg, bg) = (p.rgb(fg), p.rgb(bg));
            let x = 8 + 6 * col as i16;
            p.fill(
                Rect {
                    x,
                    y: y - 12,
                    w: ((end - col) * 6) as u16,
                    h: 16,
                },
                bg,
            )?;
            if row[col..end].iter().any(|&b| b != ' ') {
                p.glyphs(x, y, &row[col..end], fg, bg, a & 1 != 0)?;
            }
            if a & 8 != 0 {
                p.fill(
                    Rect {
                        x,
                        y: y + 1,
                        w: ((end - col) * 6) as u16,
                        h: 1,
                    },
                    fg,
                )?;
            }
            col = end;
        }
    }
    let (r, c) = host::cursor();
    if host::at_bottom() && host::cursor_visible() {
        let (_, bg) = host::colors(host::attribute(r, c));
        let luma = 299 * ((bg >> 16) & 255) + 587 * ((bg >> 8) & 255) + 114 * (bg & 255);
        let cursor_color = if luma >= 128_000 { 0x000000 } else { 0xffffff };
        p.fill(
            Rect {
                x: 8 + c as i16 * 6,
                y: 42 + r as i16 * 16,
                w: 6,
                h: 2,
            },
            p.rgb(cursor_color),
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
            b"Bash | Ctrl+Shift+C/V | Shift+PgUp/PgDn"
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

fn keysym_char(k: u32) -> Option<char> {
    match k {
        0x01000000..=0x0110ffff => char::from_u32(k & 0x00ffffff),
        0xa0..=0xff => char::from_u32(k),
        0x6a3 => Some('ё'),
        0x6b3 => Some('Ё'),
        0x6c0..=0x6df => "юабцдефгхийклмнопярстужвьызшэщчъ"
            .chars()
            .nth((k - 0x6c0) as usize),
        0x6e0..=0x6ff => "ЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ"
            .chars()
            .nth((k - 0x6e0) as usize),
        _ => None,
    }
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
            0xff51 => {
                if host::application_cursor() {
                    b"\x1bOD".to_vec()
                } else {
                    b"\x1b[D".to_vec()
                }
            }
            0xff52 => {
                if host::application_cursor() {
                    b"\x1bOA".to_vec()
                } else {
                    b"\x1b[A".to_vec()
                }
            }
            0xff53 => {
                if host::application_cursor() {
                    b"\x1bOC".to_vec()
                } else {
                    b"\x1b[C".to_vec()
                }
            }
            0xff54 => {
                if host::application_cursor() {
                    b"\x1bOB".to_vec()
                } else {
                    b"\x1b[B".to_vec()
                }
            }
            0xff50 => b"\x1b[H".to_vec(),
            0xff57 => b"\x1b[F".to_vec(),
            0xff63 => b"\x1b[2~".to_vec(),
            0xffff => b"\x1b[3~".to_vec(),
            0xff55 => b"\x1b[5~".to_vec(),
            0xff56 => b"\x1b[6~".to_vec(),
            0xffbe..=0xffc1 => vec![27, b'O', b'P' + (k - 0xffbe) as u8],
            0xffc2..=0xffc9 => format!(
                "\x1b[{}~",
                [15, 17, 18, 19, 20, 21, 23, 24][(k - 0xffc2) as usize]
            )
            .into_bytes(),
            32..=126 => vec![k as u8],
            _ => keysym_char(k)
                .map(|ch| ch.to_string().into_bytes())
                .unwrap_or_default(),
        }
    };
    if alt && !result.is_empty() && result[0] != 27 {
        result.insert(0, 27);
    }
    result
}
fn cell_at(x: i16, y: i16, rows: usize, cols: usize) -> usize {
    let r = (y.saturating_sub(28).max(0) as usize / 16).min(rows - 1);
    let c = (x.saturating_sub(8).max(0) as usize / 6).min(cols - 1);
    r * cols + c
}
struct Clipboard {
    clipboard: u32,
    utf8: u32,
    targets: u32,
    property: u32,
}
impl Clipboard {
    fn new(c: &RustConnection, _w: u32) -> Res<Self> {
        let atom = |name: &[u8]| -> Res<u32> { Ok(c.intern_atom(false, name)?.reply()?.atom) };
        Ok(Self {
            clipboard: atom(b"CLIPBOARD")?,
            utf8: atom(b"UTF8_STRING")?,
            targets: atom(b"TARGETS")?,
            property: atom(b"_WINUI_TERMINAL_CLIPBOARD")?,
        })
    }
    fn request(&self, c: &RustConnection, w: u32) -> Res<()> {
        c.convert_selection(w, self.clipboard, self.utf8, self.property, 0u32)?
            .check()?;
        c.flush()?;
        Ok(())
    }
    fn respond(
        &self,
        c: &RustConnection,
        e: x11rb::protocol::xproto::SelectionRequestEvent,
        text: &[u8],
    ) -> Res<()> {
        use x11rb::protocol::xproto::SelectionNotifyEvent;
        let prop = if e.property == 0 {
            e.target
        } else {
            e.property
        };
        let result = if e.target == self.targets {
            c.change_property32(
                PropMode::REPLACE,
                e.requestor,
                prop,
                AtomEnum::ATOM,
                &[self.targets, self.utf8, AtomEnum::STRING.into()],
            )?
            .check()
            .is_ok()
        } else if e.target == self.utf8 || e.target == u32::from(AtomEnum::STRING) {
            c.change_property8(PropMode::REPLACE, e.requestor, prop, e.target, text)?
                .check()
                .is_ok()
        } else {
            false
        };
        c.send_event(
            false,
            e.requestor,
            EventMask::NO_EVENT,
            SelectionNotifyEvent {
                response_type: x11rb::protocol::xproto::SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: e.time,
                requestor: e.requestor,
                selection: e.selection,
                target: e.target,
                property: if result { prop } else { 0 },
            },
        )?;
        c.flush()?;
        Ok(())
    }
}
fn copy_selection(
    c: &RustConnection,
    w: u32,
    clipboard: &Clipboard,
    selection: Option<(usize, usize)>,
    text: &mut Vec<u8>,
) -> Res<()> {
    let Some((a, b)) = selection else {
        return Ok(());
    };
    let start = a.min(b);
    let end = a.max(b);
    let (_, cols) = host::dimensions();
    text.clear();
    for r in start / cols..=end / cols {
        let row = host::characters(r);
        let first = if r == start / cols { start % cols } else { 0 };
        let last = if r == end / cols {
            end % cols + 1
        } else {
            cols
        };
        let bytes = &row[first..last];
        let used = bytes.iter().rposition(|b| *b != ' ').map_or(0, |i| i + 1);
        let line = bytes[..used].iter().collect::<String>();
        if text.len() + line.len() + 1 > 16384 {
            break;
        }
        text.extend_from_slice(line.as_bytes());
        if r != end / cols {
            text.push(b'\n');
        }
    }
    c.set_selection_owner(w, clipboard.clipboard, 0u32)?
        .check()?;
    c.flush()?;
    Ok(())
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
                    | EventMask::BUTTON_RELEASE
                    | EventMask::BUTTON1_MOTION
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
    let text_font_id = c.generate_id()?;
    let unicode_font = c
        .open_font(
            text_font_id,
            b"-misc-fixed-medium-r-semicondensed--13-120-75-75-c-60-iso10646-1",
        )?
        .check()
        .is_ok();
    let text_font = if unicode_font { text_font_id } else { font };
    let bold_font_id = c.generate_id()?;
    let bold_font = if unicode_font
        && c.open_font(
            bold_font_id,
            b"-misc-fixed-bold-r-semicondensed--13-120-75-75-c-60-iso10646-1",
        )?
        .check()
        .is_ok()
    {
        bold_font_id
    } else {
        text_font
    };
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
        ui_font: font,
        text_font,
        bold_font,
        unicode_font,
        masks: s
            .allowed_depths
            .iter()
            .flat_map(|d| &d.visuals)
            .find(|v| v.visual_id == s.root_visual)
            .map(|v| (v.red_mask, v.green_mask, v.blue_mask))
            .filter(|(r, g, b)| *r != 0 && *g != 0 && *b != 0)
            .ok_or("terminal requires a TrueColor X11 visual")?,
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
    let mut selection = None;
    let mut dragging = false;
    let clipboard = Clipboard::new(&c, w)?;
    let mut clipboard_text = Vec::new();
    let mut paste_pending: Option<Instant> = None;
    draw(&p, &state, live, width, height, selection)?;
    if smoke {
        assert_eq!(host::row(5)[2], b'C');
        host::feed(b"Test");
        draw(&p, &state, false, width, height, selection)?;
        assert_eq!(c.get_geometry(w)?.reply()?.width, 500);
        println!("TERMINAL_ORIGINAL_X11_PASS");
        return Ok(());
    }
    'event_loop: loop {
        let mut dirty = false;
        if let Some(pty) = &mut shell {
            let (changed, ended) = pty.pump(&mut output)?;
            dirty |= changed;
            if changed {
                selection = None;
                dragging = false;
            }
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
                    selection = None;
                    dragging = false;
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
                        selection = None;
                        host::scroll(if e.detail == 4 { 3 } else { -3 });
                    }
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    if !state.is_open()
                        && e.event_y >= 28
                        && e.event_y < height.saturating_sub(20) as i16
                    {
                        let pos = cell_at(e.event_x, e.event_y, rows, cols);
                        selection = Some((pos, pos));
                        dragging = true;
                    } else if let Action::Command(id) = state.click(e.event_x, e.event_y) {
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
                            "EMCLEAR" => {
                                host::clear();
                                selection = None;
                            }
                            "EMSELECTALL" => selection = Some((0, rows * cols - 1)),
                            "EMCOPY" => {
                                copy_selection(&c, w, &clipboard, selection, &mut clipboard_text)?
                            }
                            "EMPASTE" => {
                                paste_pending = Some(Instant::now());
                                clipboard.request(&c, w)?;
                            }

                            _ => {}
                        }
                    }
                }
                Event::MotionNotify(e) if dragging => {
                    if let Some((start, _)) = selection {
                        selection = Some((start, cell_at(e.event_x, e.event_y, rows, cols)));
                    }
                }
                Event::ButtonRelease(e) if e.detail == 1 => dragging = false,
                Event::SelectionRequest(e) if e.selection == clipboard.clipboard => {
                    clipboard.respond(&c, e, &clipboard_text)?;
                }
                Event::SelectionClear(e) if e.selection == clipboard.clipboard => {
                    clipboard_text.clear()
                }
                Event::SelectionNotify(e)
                    if e.selection == clipboard.clipboard
                        && paste_pending.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) =>
                {
                    paste_pending = None;
                    if e.property == clipboard.property && e.target == clipboard.utf8 {
                        let reply = c
                            .get_property(true, w, e.property, AtomEnum::ANY, 0, 4096)?
                            .reply()?;
                        if reply.type_ == clipboard.utf8
                            && reply.format == 8
                            && reply.bytes_after == 0
                        {
                            // Strip control characters other than tab/newline; refuse oversized pastes.
                            let bytes = reply
                                .value
                                .into_iter()
                                .filter(|b| *b >= 32 && *b != 127 || matches!(*b, 9 | 10 | 13))
                                .collect::<Vec<_>>();
                            if let Some(pty) = &mut shell {
                                host::follow();
                                selection = None;
                                if host::bracketed_paste() {
                                    pty.send(b"\x1b[200~")?;
                                }
                                pty.send(&bytes)?;
                                if host::bracketed_paste() {
                                    pty.send(b"\x1b[201~")?;
                                }
                            }
                        }
                    }
                }
                Event::KeyPress(e) => {
                    use x11rb::protocol::xproto::KeyButMask;
                    let keys = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                    let group = (u16::from(e.state) >> 13) as usize & 3;
                    let group = if keys.get(group * 2).is_some_and(|k| *k != 0) {
                        group * 2
                    } else {
                        0
                    };
                    let base = keys.get(group).copied().unwrap_or(0);
                    let shift = e.state.contains(KeyButMask::SHIFT);
                    let caps = e.state.contains(KeyButMask::LOCK)
                        && (b'a' as u32..=b'z' as u32).contains(&base);
                    let k = keys
                        .get(group + usize::from(shift ^ caps))
                        .copied()
                        .filter(|k| *k != 0)
                        .unwrap_or(base);
                    let ctrl = e.state.contains(KeyButMask::CONTROL);
                    if shift && ctrl && matches!(k, 0x43 | 0x63) {
                        copy_selection(&c, w, &clipboard, selection, &mut clipboard_text)?;
                    } else if shift && ctrl && matches!(k, 0x56 | 0x76) {
                        paste_pending = Some(Instant::now());
                        clipboard.request(&c, w)?;
                    } else if shift && matches!(k, 0xff55 | 0xff56) {
                        selection = None;
                        host::scroll(if k == 0xff55 {
                            rows as isize
                        } else {
                            -(rows as isize)
                        });
                    } else if k == 0xff1b && state.is_open() {
                        state.close();
                    } else if let Some(pty) = &mut shell {
                        let bytes = key_bytes(
                            k,
                            e.state.contains(KeyButMask::CONTROL),
                            e.state.contains(KeyButMask::MOD1),
                        );
                        if !bytes.is_empty() {
                            selection = None;
                            host::follow();
                            pty.send(&bytes)?;
                        }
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
            draw(&p, &state, live, width, height, selection)?;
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
