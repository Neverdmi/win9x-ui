//! X11 Cardfile text view, with original native sorted index and search.
#[path = "../cardfile_host.rs"]
mod cardfile_host;
#[path = "../classic_resize_hints.rs"]
mod size_hints;
use cardfile_host::{self as cf, Cardfile};
use std::{error::Error, path::PathBuf};
use win31_linux::{
    abi::Defines,
    model::{Action, State},
    resource::parse_menu,
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};
type R<T> = Result<T, Box<dyn Error>>;
const W: i32 = 460;
const H: i32 = 330;
const TOP: i32 = 26;
const MIN_W: u16 = 340;
const MIN_H: u16 = 230;
#[derive(Clone, Copy)]
struct Rect(i32, i32, i32, i32);
impl Rect {
    fn xr(self) -> Rectangle {
        Rectangle {
            x: self.0 as i16,
            y: self.1 as i16,
            width: (self.2 - self.0).max(0) as u16,
            height: (self.3 - self.1).max(0) as u16,
        }
    }
}
struct App {
    conn: x11rb::rust_connection::RustConnection,
    win: u32,
    gc: u32,
    black: u32,
    white: u32,
    grey: u32,
    blue: u32,
    muted: u32,
    protocol: u32,
    delete: u32,
    width: i32,
    height: i32,
    captions: std::collections::BTreeMap<Mode, String>,
}
impl App {
    fn new(captions: std::collections::BTreeMap<Mode, String>) -> R<Self> {
        let (conn, i) = x11rb::connect(None)?;
        let s = &conn.setup().roots[i];
        let (win, gc, font) = (
            conn.generate_id()?,
            conn.generate_id()?,
            conn.generate_id()?,
        );
        conn.open_font(font, b"fixed")?.check()?;
        let pixel = |a: u16, b: u16, c: u16| -> R<u32> {
            Ok(conn
                .alloc_color(s.default_colormap, a, b, c)?
                .reply()?
                .pixel)
        };
        let (black, white, grey, blue, muted) = (
            s.black_pixel,
            s.white_pixel,
            pixel(0xc0c0, 0xc0c0, 0xc0c0)?,
            pixel(0, 0, 0x8888)?,
            pixel(0x7777, 0x7777, 0x7777)?,
        );
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            win,
            s.root,
            0,
            0,
            W as u16,
            H as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(grey).event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        )?
        .check()?;
        let protocol = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let delete = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Cardfile",
        )?
        .check()?;
        conn.change_property32(PropMode::REPLACE, win, protocol, AtomEnum::ATOM, &[delete])?
            .check()?;
        conn.create_gc(
            gc,
            win,
            &CreateGCAux::new()
                .font(font)
                .foreground(black)
                .background(grey),
        )?
        .check()?;
        size_hints::set(&conn, win, (MIN_W, MIN_H), (4096, 4096))?;
        conn.map_window(win)?.check()?;
        conn.flush()?;
        Ok(Self {
            conn,
            win,
            gc,
            black,
            white,
            grey,
            blue,
            muted,
            protocol,
            delete,
            width: W,
            height: H,
            captions,
        })
    }
    fn list_rows(&self) -> usize {
        ((self.height - 82) / 17).max(1) as usize
    }
    fn list_start(&self, selected: usize) -> usize {
        selected.saturating_sub(self.list_rows().saturating_sub(1))
    }
    fn card_bottom(&self) -> i32 {
        (self.height - 54).max(106)
    }
    fn fill(&self, r: Rect, p: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?;
        self.conn
            .poly_fill_rectangle(self.win, self.gc, &[r.xr()])?;
        Ok(())
    }
    fn outline(&self, r: Rect, p: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(p))?;
        self.conn.poly_rectangle(self.win, self.gc, &[r.xr()])?;
        Ok(())
    }
    fn text(&self, x: i32, y: i32, s: &str, fg: u32, bg: u32) -> R<()> {
        self.conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
        let b = s
            .chars()
            .take(250)
            .map(|c| if c as u32 <= 255 { c as u8 } else { b'?' })
            .collect::<Vec<_>>();
        self.conn
            .image_text8(self.win, self.gc, x as i16, y as i16, &b)?;
        Ok(())
    }
    fn menu(&self, m: &State) -> R<()> {
        self.fill(Rect(0, 0, self.width, TOP), self.grey)?;
        for row in m.bars() {
            self.text(row.area.x as i32 + 7, 18, &row.label, self.black, self.grey)?;
        }
        for p in m.panels() {
            for row in p {
                let a = row.area;
                let r = Rect(
                    a.x as i32,
                    a.y as i32,
                    a.x as i32 + a.w as i32,
                    a.y as i32 + a.h as i32,
                );
                self.fill(r, self.grey)?;
                if row.separator {
                    self.fill(Rect(r.0 + 3, r.1 + 3, r.2 - 3, r.1 + 4), self.muted)?;
                } else {
                    self.text(
                        r.0 + 5,
                        r.1 + 16,
                        &row.label,
                        if row.enabled { self.black } else { self.muted },
                        self.grey,
                    )?;
                    if row.submenu {
                        self.text(r.2 - 12, r.1 + 16, ">", self.black, self.grey)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn draw(
        &self,
        c: &Cardfile,
        m: &State,
        list: bool,
        input: &Option<(Mode, String)>,
        status: &str,
    ) -> R<()> {
        self.fill(Rect(0, 0, self.width, self.height), self.grey)?;
        let entries = c.entries();
        let n = entries.len();
        if list {
            self.fill(Rect(12, 40, self.width - 12, self.height - 40), self.white)?;
            self.outline(Rect(12, 40, self.width - 12, self.height - 40), self.black)?;
            let start = self.list_start(c.selected_index());
            for (i, entry) in entries
                .iter()
                .enumerate()
                .skip(start)
                .take(self.list_rows())
            {
                let y = 42 + (i - start) as i32 * 17;
                let selected = i == c.selected_index();
                let (bg, fg) = if selected {
                    (self.blue, self.white)
                } else {
                    (self.white, self.black)
                };
                self.fill(Rect(13, y, self.width - 13, y + 17), bg)?;
                self.text(18, y + 13, &entry.title, fg, bg)?;
            }
        } else if let Some(e) = c.current() {
            // Card stack front is native Rust drawing; the order and selection
            // of headers come from the original locally linked C routines.
            let behind = (n - 1).min(4);
            for j in (1..=behind).rev() {
                let off = j as i32 * 7;
                let r = Rect(
                    24 + off,
                    61 - off,
                    self.width - 44 + off,
                    self.card_bottom() - off,
                );
                self.fill(r, self.white)?;
                self.outline(r, self.black)?;
            }
            self.fill(
                Rect(24, 61, self.width - 44, self.card_bottom()),
                self.white,
            )?;
            self.outline(
                Rect(24, 61, self.width - 44, self.card_bottom()),
                self.black,
            )?;
            self.fill(Rect(25, 62, self.width - 45, 85), self.blue)?;
            let title: String = e
                .title
                .chars()
                .take(((self.width - 82) / 6).max(1) as usize)
                .collect();
            self.text(31, 78, &title, self.white, self.blue)?;
            let (lo, hi) = c.selection();
            let columns = ((self.width - 88) / 6).max(1) as usize;
            let visible_rows = ((self.card_bottom() - 105) / 12 + 1).max(1) as usize;
            let mut glyphs = Vec::new();
            let mut line = 0usize;
            let mut col = 0usize;
            let mut caret_line = 0usize;
            for (i, ch) in e.body.chars().enumerate() {
                if ch == '\r' {
                    continue;
                }
                if ch == '\n' || col >= columns {
                    line += 1;
                    col = 0;
                }
                if i <= usize::from(hi) {
                    caret_line = line;
                }
                if ch == '\n' {
                    continue;
                }
                glyphs.push((i, ch, line, col));
                col += 1;
            }
            let start = caret_line.saturating_sub(visible_rows.saturating_sub(1));
            for (i, ch, line, col) in glyphs
                .into_iter()
                .filter(|g| (start..start + visible_rows).contains(&g.2))
            {
                let selected = (i as u16) >= lo && (i as u16) < hi;
                let (bg, fg) = if selected {
                    (self.blue, self.white)
                } else {
                    (self.white, self.black)
                };
                self.text(
                    32 + col as i32 * 6,
                    100 + (line - start) as i32 * 12,
                    &ch.to_string(),
                    fg,
                    bg,
                )?;
            }
        } else {
            self.text(24, 90, "No card. Add a card (F7).", self.black, self.grey)?;
        }
        self.text(15, self.height - 24, "<", self.black, self.grey)?;
        self.text(
            self.width - 20,
            self.height - 24,
            ">",
            self.black,
            self.grey,
        )?;
        let info = if n == 0 {
            "0 Cards".to_string()
        } else {
            format!("{} / {} Cards", c.selected_index() + 1, n)
        };
        self.text(40, self.height - 24, &info, self.black, self.grey)?;
        if let Some((mode, q)) = input {
            let y = (self.height - 70) / 2 - 14;
            let r = Rect(45, y, self.width - 45, y + 70);
            self.fill(r, self.grey)?;
            self.outline(r, self.black)?;
            self.text(
                r.0 + 8,
                r.1 + 17,
                self.captions
                    .get(mode)
                    .map(String::as_str)
                    .unwrap_or_else(|| mode.label()),
                self.black,
                self.grey,
            )?;
            self.fill(Rect(r.0 + 8, r.1 + 23, r.2 - 8, r.1 + 45), self.white)?;
            let capacity = ((r.2 - r.0 - 24) / 6).max(1) as usize;
            let start = q.chars().count().saturating_sub(capacity);
            let shown: String = q.chars().skip(start).collect();
            self.text(r.0 + 12, r.1 + 38, &shown, self.black, self.white)?;
            self.text(
                r.0 + 8,
                r.3 - 7,
                "Enter: OK   Escape: Cancel",
                self.black,
                self.grey,
            )?;
        }
        self.text(12, self.height - 7, status, self.black, self.grey)?;
        self.menu(m)?;
        self.conn.flush()?;
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mode {
    Add,
    Rename,
    Goto,
    Find,
    Delete,
}
impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Add => "Add card index",
            Self::Rename => "Index",
            Self::Goto => "Go To index",
            Self::Find => "Find text",
            Self::Delete => "Delete selected card?",
        }
    }
}
fn step(c: &mut Cardfile, delta: i32) {
    let n = c.entries().len();
    if n > 0 {
        let i = (c.selected_index() as i32 + delta).rem_euclid(n as i32);
        c.select(i as usize);
    }
}
fn accept(c: &mut Cardfile, mode: Mode, q: &str) -> String {
    match mode {
        Mode::Add => match c.add(q, "") {
            Ok(i) => {
                println!("ORIGINAL_CARDFILE_ADD index={i} title={q:?}");
                "Card added".into()
            }
            Err(e) => e.into(),
        },
        Mode::Rename => match c.rename(q) {
            Ok(()) => "Index updated".into(),
            Err(e) => e.into(),
        },
        Mode::Goto => {
            if c.goto(q) {
                println!("ORIGINAL_CARDFILE_GOTO index={}", c.selected_index());
                "Index matched".into()
            } else {
                "Index not found".into()
            }
        }
        Mode::Find => {
            if c.find(q, false, false, false) {
                println!(
                    "ORIGINAL_CARDFILE_FIND index={} selection={:?}",
                    c.selected_index(),
                    c.selection()
                );
                "Text found".into()
            } else {
                "Text not found".into()
            }
        }
        Mode::Delete => {
            if c.delete() {
                println!("ORIGINAL_CARDFILE_DELETE");
                "Card deleted".into()
            } else {
                "No card".into()
            }
        }
    }
}
fn read_bounded(path: &std::path::Path) -> R<String> {
    use std::io::Read;
    let mut b = Vec::new();
    std::fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut b)?;
    if b.len() > 1024 * 1024 {
        return Err("resource too large".into());
    }
    Ok(b.into_iter().map(char::from).collect())
}
fn original_menu(path: &std::path::Path) -> R<State> {
    // The source RC contains multiline stringtable literals before MTINDEX.
    // Parse only the selected original resource block, not unrelated strings.
    let text = read_bounded(path)?;
    let mut lines = text
        .lines()
        .skip_while(|s| !s.trim_start().starts_with("MTINDEX MENU"));
    let mut block = String::new();
    for line in &mut lines {
        block.push_str(line);
        block.push('\n');
        if line == "END" {
            break;
        }
    }
    Ok(State::new(parse_menu(&block, "MTINDEX")?))
}
fn original_captions(rc: &std::path::Path) -> R<std::collections::BTreeMap<Mode, String>> {
    let text = read_bounded(&rc.with_file_name("CARDFILE.DLG"))?;
    let mut out = std::collections::BTreeMap::new();
    let mut mode = None;
    for line in text.lines() {
        if line.contains(" DIALOG") {
            mode = match line.split_whitespace().next() {
                Some("DTADD") => Some(Mode::Add),
                Some("DTHEADER") => Some(Mode::Rename),
                Some("DTGOTO") => Some(Mode::Goto),
                Some("DTFINDDLG") => Some(Mode::Find),
                _ => None,
            };
        }
        if let Some(c) = line
            .trim_start()
            .strip_prefix("CAPTION \"")
            .and_then(|s| s.split_once('"').map(|p| p.0))
        {
            if let Some(m) = mode.take() {
                out.insert(m, c.to_string());
            }
        }
    }
    if out.len() != 4 {
        return Err("missing original Cardfile dialog captions".into());
    }
    Ok(out)
}
fn main() -> R<()> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a == ["--proof"] {
        cf::proof();
        println!("ORIGINAL_CARDFILE_PROOF_OK sorted add/delete, cyclic index and text find, CRD round-trip");
        return Ok(());
    }
    if a.len() < 2 {
        return Err("usage: accessory-cardfile CARDFILE.RC CARDFILE.H [--open FILE.CRD] [--save-new FILE.CRD] [--smoke]".into());
    }
    let rc = std::path::Path::new(&a[0]);
    let mut menu = original_menu(rc)?;
    let captions = original_captions(rc)?;
    let ids = Defines::read(&a[1])?;
    let mut open = None;
    let mut save: Option<PathBuf> = None;
    let mut smoke = false;
    let mut flags = a[2..].iter();
    while let Some(f) = flags.next() {
        match f.as_str() {
            "--open" => open = Some(flags.next().ok_or("missing input CRD")?),
            "--save-new" => save = Some(PathBuf::from(flags.next().ok_or("missing output CRD")?)),
            "--smoke" => smoke = true,
            _ => return Err("unknown option".into()),
        }
    }
    let mut c = if let Some(p) = open {
        cf::read_crd(p)?
    } else {
        Cardfile::default()
    };
    let synthetic = smoke && c.entries().is_empty();
    if synthetic {
        c.add("Zebra", "Last alpha")?;
        c.add("Apple", "First alpha")?;
        c.add("Mango", "Other card")?;
    }
    let mut app = App::new(captions)?;
    let mut list = false;
    let mut input = None;
    let mut status = String::new();
    app.draw(&c, &menu, list, &input, &status)?;
    if smoke {
        let n = c.entries().len();
        if synthetic {
            c.select(0);
            assert!(c.find("alpha", false, false, false));
            assert_eq!(c.selection(), (6, 11));
        }
        app.draw(&c, &menu, list, &input, &status)?;
        let g = app.conn.get_geometry(app.win)?.reply()?;
        println!(
            "ORIGINAL_CARDFILE_X11_OK geometry={}x{} cards={}",
            g.width, g.height, n
        );
        app.conn.destroy_window(app.win)?.check()?;
        return Ok(());
    }
    loop {
        match app.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => app.draw(&c, &menu, list, &input, &status)?,
            Event::ConfigureNotify(e) if e.window == app.win => {
                app.width = i32::from(e.width).clamp(1, 4096);
                app.height = i32::from(e.height).clamp(1, 4096);
                app.draw(&c, &menu, list, &input, &status)?;
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                let (x, y) = (e.event_x as i32, e.event_y as i32);
                if menu.is_open() || y < TOP {
                    if let Action::Command(sym) = menu.click(e.event_x, e.event_y) {
                        let id = ids.resolve(&sym);
                        if id.is_some() {
                            let cmd = |s: &str| id == ids.resolve(s);
                            if cmd("EXIT") {
                                break;
                            } else if cmd("ADD") {
                                input = Some((Mode::Add, String::new()));
                            } else if cmd("HEADER") {
                                if let Some(e) = c.current() {
                                    input = Some((Mode::Rename, e.title));
                                }
                            } else if cmd("DELETE") {
                                input = Some((Mode::Delete, String::new()));
                            } else if cmd("DUPLICATE") {
                                if let Some(e) = c.current() {
                                    status = c
                                        .add(&e.title, &e.body)
                                        .map(|_| "Card duplicated".into())
                                        .unwrap_or_else(str::to_owned);
                                }
                            } else if cmd("GOTO") {
                                input = Some((Mode::Goto, String::new()));
                            } else if cmd("FIND") {
                                input = Some((Mode::Find, String::new()));
                            } else if cmd("FINDNEXT") {
                                status = if c.repeat(false, false) {
                                    "Text found"
                                } else {
                                    "Text not found"
                                }
                                .into();
                            } else if cmd("CCARDFILE") {
                                list = false;
                            } else if cmd("PHONEBOOK") {
                                list = true;
                            } else if cmd("SAVE") || cmd("SAVEAS") {
                                status = if let Some(p) = save.as_ref() {
                                    match cf::save_new(&c, p) {
                                        Ok(()) => format!("Saved {}", p.display()),
                                        Err(e) => format!("Not saved: {e}"),
                                    }
                                } else {
                                    "No explicit new output path".into()
                                };
                            } else {
                                status = format!("Unsupported original command {sym}");
                            }
                        }
                    }
                } else if input.is_none()
                    && list
                    && (42..42 + (app.list_rows() as i32) * 17).contains(&y)
                    && (12..app.width - 12).contains(&x)
                {
                    let start = app.list_start(c.selected_index());
                    c.select(start + ((y - 42) / 17) as usize);
                } else if input.is_none() && y > app.height - 40 {
                    if x < 30 {
                        step(&mut c, -1);
                    } else if x > app.width - 30 {
                        step(&mut c, 1);
                    }
                } else if input.is_none()
                    && !list
                    && (85..app.card_bottom()).contains(&y)
                    && (24..app.width - 44).contains(&x)
                {
                    c.caret_end();
                }
                app.draw(&c, &menu, list, &input, &status)?;
            }
            Event::KeyPress(e) => {
                let map = app.conn.get_keyboard_mapping(e.detail, 1)?.reply()?;
                let shift = u16::from(e.state) & 1 != 0;
                let k = map
                    .keysyms
                    .get(usize::from(shift))
                    .copied()
                    .filter(|v| *v != 0)
                    .unwrap_or_else(|| map.keysyms.first().copied().unwrap_or(0));
                if let Some((mode, q)) = input.as_mut() {
                    match k {
                        0xff1b => input = None,
                        0xff0d => {
                            let m = *mode;
                            let q = q.clone();
                            input = None;
                            status = accept(&mut c, m, &q);
                        }
                        0xff08 => {
                            q.pop();
                        }
                        0x20..=0x7e
                            if q.len()
                                < (if *mode == Mode::Find || *mode == Mode::Goto {
                                    39
                                } else {
                                    40
                                }) =>
                        {
                            q.push(char::from_u32(k).unwrap())
                        }
                        _ => {}
                    }
                } else {
                    match k {
                        0xff1b => {
                            if menu.is_open() {
                                menu.close();
                            } else {
                                break;
                            }
                        }
                        0xffc4 => input = Some((Mode::Add, String::new())),
                        0xffc3 => {
                            if let Some(e) = c.current() {
                                input = Some((Mode::Rename, e.title));
                            }
                        }
                        0xffc1 => input = Some((Mode::Goto, String::new())),
                        0xffc0 => {
                            status = if c.repeat(shift, false) {
                                "Text found"
                            } else {
                                "Text not found"
                            }
                            .into();
                        }
                        0xff55 => step(&mut c, -1),
                        0xff56 => step(&mut c, 1),
                        0xff52 if list => step(&mut c, -1),
                        0xff54 if list => step(&mut c, 1),
                        0xff0d if !list => {
                            c.edit('\n');
                        }
                        0xff08 if !list => {
                            c.edit('\u{8}');
                        }
                        0x20..=0x7e if !list => {
                            c.edit(char::from_u32(k).unwrap());
                        }
                        _ => {}
                    }
                }
                app.draw(&c, &menu, list, &input, &status)?;
            }
            Event::ClientMessage(e)
                if e.type_ == app.protocol && e.data.as_data32()[0] == app.delete =>
            {
                break
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::Error(e) => return Err(format!("X11 error {e:?}").into()),
            _ => {}
        }
    }
    app.conn.destroy_window(app.win)?.check()?;
    Ok(())
}
