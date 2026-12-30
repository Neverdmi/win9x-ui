//! Native Notepad document and search operations, independent of Win16 code.
use std::{error::Error, path::Path};
#[path = "file_edit_viewport.rs"]
mod viewport;
const MAX: usize = 65535;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Session {
    text: Vec<u8>,
    sel: (usize, usize),
    title: String,
    modified: bool,
    time: String,
    date: String,
}
impl Session {
    pub fn new(mut input: Vec<u8>, title: &str, time: &str, date: &str) -> Result<Self> {
        if input.len() > MAX
            || title.len() > 120
            || time.len() >= 12
            || date.len() >= 11
            || title.contains('\0')
            || time.contains('\0')
            || date.contains('\0')
        {
            return Err("Notepad limits exceeded".into());
        }
        for b in &mut input {
            if *b == 0 {
                *b = b' ';
            }
        }
        let log = input.starts_with(b".LOG");
        let mut session = Self {
            text: input,
            sel: (0, 0),
            title: title.to_owned(),
            modified: false,
            time: time.to_owned(),
            date: date.to_owned(),
        };
        if log {
            let end = session.text.len();
            session.sel = (end, end);
            session.replace(b"\r\n");
            session.date();
            session.replace(b"\r\n");
        }
        Ok(session)
    }
    pub fn text(&self) -> Vec<u8> {
        self.text.clone()
    }
    pub fn selection(&self) -> (usize, usize) {
        self.sel
    }
    pub fn title(&self) -> String {
        self.title.clone()
    }
    pub fn modify(&self) -> bool {
        self.modified
    }
    pub fn set_selection(&mut self, a: usize, b: usize) {
        let n = self.text.len();
        self.sel = (a.min(b).min(n), a.max(b).min(n));
    }
    pub fn search(&mut self, key: &str, case: bool, reverse: bool) -> Result<bool> {
        if key.len() > 31 || key.is_empty() || !key.is_ascii() || key.contains('\0') {
            return Err("search key must be 1..31 ASCII bytes".into());
        }
        let key = key.as_bytes();
        let mut candidates = self.text.windows(key.len()).enumerate().filter(|(i, w)| {
            (if reverse {
                *i < self.sel.0
            } else {
                *i >= self.sel.1
            }) && if case {
                *w == key
            } else {
                w.eq_ignore_ascii_case(key)
            }
        });
        let hit = if reverse {
            candidates.next_back()
        } else {
            candidates.next()
        };
        if let Some((i, _)) = hit {
            self.sel = (i, i + key.len());
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn replace(&mut self, bytes: &[u8]) {
        let (a, b) = self.sel;
        if self.text.len() - (b - a) + bytes.len() > MAX || bytes.contains(&0) {
            return;
        }
        self.text.splice(a..b, bytes.iter().copied());
        self.sel = (a + bytes.len(), a + bytes.len());
        self.modified = true;
    }
    pub fn new_doc(&mut self) -> bool {
        if self.modified {
            return false;
        }
        self.text.clear();
        self.sel = (0, 0);
        self.title = "Untitled".into();
        true
    }
    pub fn date(&mut self) {
        let stamp = format!("{}  {}", self.time, self.date);
        self.replace(stamp.as_bytes());
    }
    pub fn original_save(&mut self, name: &str) -> Result<Vec<u8>> {
        if name.len() > 120 || name.contains('\0') {
            return Err("filename too long or invalid".into());
        }
        self.modified = false;
        self.title = name.to_owned();
        Ok(self.text.clone())
    }
}
pub fn add_extension(name: &str) -> Result<String> {
    if name.len() > 120 || !name.is_ascii() || name.contains('\0') {
        return Err("filename limit".into());
    }
    let base = name.rsplit(['/', '\\', ':']).next().unwrap_or(name);
    Ok(if base.contains('.') {
        name.to_owned()
    } else {
        format!("{name}.TXT")
    })
}
pub fn proof() -> Result<()> {
    let mut session = Session::new(
        b"One\0two\r\nthree TWO\r\n".to_vec(),
        "scratch.txt",
        "12:34PM",
        "1/2/92",
    )?;
    assert_eq!(session.text(), b"One two\r\nthree TWO\r\n");
    assert!(session.search("TWO", false, false)?);
    assert_eq!(session.selection(), (4, 7));
    assert!(session.search("TWO", true, false)?);
    assert_eq!(session.selection(), (15, 18));
    assert!(session.search("two", false, true)?);
    assert_eq!(session.selection(), (4, 7));
    assert!(!session.search("absent", false, false)?);
    session.set_selection(4, 7);
    session.replace(b"four");
    let saved = session.original_save("out.txt")?;
    assert_eq!(saved, b"One four\r\nthree TWO\r\n");
    assert!(!session.modify());
    assert!(session.new_doc());
    assert!(session.text().is_empty());
    drop(session);
    let mut log = Session::new(b".LOG".to_vec(), "journal.txt", "12:34PM", "1/2/92")?;
    assert_eq!(log.text(), b".LOG\r\n12:34PM  1/2/92\r\n");
    log.date();
    assert!(log.text().ends_with(b"12:34PM  1/2/92"));
    assert_eq!(add_extension("scratch")?, "scratch.TXT");
    assert_eq!(add_extension("scratch.txt")?, "scratch.txt");
    println!("NOTEPAD_ORIGINAL_FILE_SEARCH_OK cases=9");
    Ok(())
}
pub fn read_input(path: &Path) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX as u64 {
        return Err("original Notepad file limit".into());
    }
    Ok(std::fs::read(path)?)
}
pub fn save_new(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

// Keep the editor's byte-offset selection compatible with the original edit
// control. CRLF is one visible line break, not an extra clickable glyph.
fn notepad_lines(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut offset = 0;
    bytes
        .split(|b| *b == b'\n')
        .map(|line| {
            let start = offset;
            offset += line.len() + 1;
            (
                start,
                start + line.strip_suffix(b"\r").unwrap_or(line).len(),
            )
        })
        .collect()
}

fn notepad_hit(bytes: &[u8], row: usize, column: usize) -> usize {
    notepad_lines(bytes)
        .get(row)
        .map_or(bytes.len(), |&(start, end)| (start + column).min(end))
}

pub fn run_x11(
    mut session: Session,
    menu: win31_linux::resource::Menu,
    output: Option<&Path>,
    smoke: bool,
) -> Result<()> {
    use win31_linux::model::{Action, State, BAR_H};
    use x11rb::{
        connection::Connection,
        protocol::{xproto::*, Event},
        wrapper::ConnectionExt as _,
    };
    let (c, n) = x11rb::connect(None)?;
    let screen = &c.setup().roots[n];
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let font = c.generate_id()?;
    let mut w = 640u16;
    let mut h = 420u16;
    let bg = screen.white_pixel;
    let ink = screen.black_pixel;
    let gray = c
        .alloc_color(screen.default_colormap, 0xd000, 0xd000, 0xd000)?
        .reply()?
        .pixel;
    let hi = c
        .alloc_color(screen.default_colormap, 0x0000, 0x0000, 0x8000)?
        .reply()?
        .pixel;
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        screen.root,
        0,
        0,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(bg).event_mask(
            EventMask::EXPOSURE
                | EventMask::KEY_PRESS
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::BUTTON_MOTION
                | EventMask::STRUCTURE_NOTIFY,
        ),
    )?
    .check()?;
    c.open_font(font, b"fixed")?.check()?;
    c.create_gc(
        gc,
        win,
        &CreateGCAux::new().font(font).foreground(ink).background(bg),
    )?
    .check()?;
    let protocols = c.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = c.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    c.change_property32(PropMode::REPLACE, win, protocols, AtomEnum::ATOM, &[delete])?
        .check()?;
    viewport::hints(&c, win, (240, 144), None)?;
    c.map_window(win)?.check()?;
    let mut state = State::new(menu);
    let mut query = String::new();
    let mut finding = false;
    let mut status = String::new();
    let mut top_line = 0usize;
    let mut left_column = 0usize;
    let mut drag_anchor = None;
    let draw = |w: u16,
                h: u16,
                session: &Session,
                state: &State,
                query: &str,
                finding: bool,
                status: &str,
                top_line: usize,
                left_column: usize|
     -> Result<()> {
        c.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            session.title().as_bytes(),
        )?;
        c.change_gc(gc, &ChangeGCAux::new().foreground(bg))?;
        c.poly_fill_rectangle(
            win,
            gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width: w,
                height: h,
            }],
        )?;
        let fill = |x: i16, y: i16, w: u16, h: u16, col: u32| -> Result<()> {
            c.change_gc(gc, &ChangeGCAux::new().foreground(col))?;
            c.poly_fill_rectangle(
                win,
                gc,
                &[Rectangle {
                    x,
                    y,
                    width: w,
                    height: h,
                }],
            )?;
            Ok(())
        };
        let txt = |x: i16, y: i16, s: &[u8], fg: u32, bg: u32| -> Result<()> {
            if x < 0 || y < 0 || x as u16 >= w || y as u16 >= h {
                return Ok(());
            }
            let t: Vec<_> = s
                .iter()
                .take(w.saturating_sub(x as u16) as usize / 6)
                .map(|b| if (32..=126).contains(b) { *b } else { b'?' })
                .collect();
            c.change_gc(gc, &ChangeGCAux::new().foreground(fg).background(bg))?;
            for (i, chunk) in t.chunks(250).enumerate() {
                c.image_text8(win, gc, x + (i * 250 * 6) as i16, y, chunk)?;
            }
            Ok(())
        };
        let bytes = session.text();
        let (sel_a, sel_b) = session.selection();
        let cols = (w.saturating_sub(12) / 6).max(1) as usize;
        let rows = (h.saturating_sub(BAR_H + 38) / 16).max(1) as usize;
        let mut offset = 0usize;
        let mut row = 0usize;
        for (line_number, line) in bytes.split(|b| *b == b'\n').enumerate() {
            if line_number < top_line {
                offset += line.len() + 1;
                continue;
            }
            if row >= rows {
                break;
            }
            let len = line.len();
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let y = BAR_H as i16 + 18 + (row as i16 * 16);
            let start = left_column.min(line.len());
            let visible = &line[start..line.len().min(start + cols)];
            let visible_offset = offset + start;
            txt(6, y, visible, ink, bg)?;
            let a = sel_a.saturating_sub(visible_offset).min(visible.len());
            let b = sel_b.saturating_sub(visible_offset).min(visible.len());
            if a < b {
                txt(6 + a as i16 * 6, y, &visible[a..b], bg, hi)?;
            }
            if sel_a == sel_b && sel_a >= visible_offset && sel_a <= visible_offset + visible.len()
            {
                fill(6 + (sel_a - visible_offset) as i16 * 6, y - 12, 1, 14, ink)?;
            }
            offset += len + 1;
            row += 1;
        }
        fill(0, 0, w, BAR_H, gray)?;
        for r in state.bars() {
            txt(r.area.x + 4, 17, r.label.as_bytes(), ink, gray)?;
        }
        for menu in state.panels() {
            for r in menu {
                fill(r.area.x, r.area.y, r.area.w, r.area.h, gray)?;
                if r.separator {
                    fill(
                        r.area.x + 4,
                        r.area.y + 3,
                        r.area.w.saturating_sub(8),
                        1,
                        ink,
                    )?;
                } else {
                    txt(r.area.x + 4, r.area.y + 17, r.label.as_bytes(), ink, gray)?;
                }
            }
        }
        fill(0, h.saturating_sub(24) as i16, w, 24, gray)?;
        let msg = if finding {
            format!("Find: {query}")
        } else {
            status.to_string()
        };
        txt(6, h.saturating_sub(7) as i16, msg.as_bytes(), ink, gray)?;
        c.flush()?;
        Ok(())
    };
    if smoke {
        session.search("TWO", false, false)?;
        draw(w, h, &session, &state, "", false, "", 0, 0)?;
        let pic = c
            .get_image(ImageFormat::Z_PIXMAP, win, 0, 0, w, h, u32::MAX)?
            .reply()?
            .data;
        if pic.windows(4).all(|x| x == &pic[..4]) {
            return Err("empty Notepad display".into());
        }
        println!(
            "NOTEPAD_ORIGINAL_X11_OK selection={:?} bytes={}",
            session.selection(),
            session.text().len()
        );
        c.destroy_window(win)?.check()?;
        return Ok(());
    }
    loop {
        let lines = notepad_lines(&session.text());
        top_line = top_line.min(
            lines
                .len()
                .saturating_sub((h.saturating_sub(BAR_H + 38) / 16).max(1) as usize),
        );
        draw(
            w,
            h,
            &session,
            &state,
            &query,
            finding,
            &status,
            top_line,
            left_column,
        )?;
        match c.wait_for_event()? {
            Event::Expose(_) => {}
            Event::ConfigureNotify(e) => {
                w = e.width;
                h = e.height;
                let lines = notepad_lines(&session.text());
                let caret = session.selection().1;
                let row = lines.iter().rposition(|&(a, _)| a <= caret).unwrap_or(0);
                let col = caret - lines[row].0;
                let rows = (h.saturating_sub(BAR_H + 38) / 16).max(1) as usize;
                let cols = (w.saturating_sub(12) / 6).max(1) as usize;
                if row < top_line {
                    top_line = row;
                }
                if row >= top_line + rows {
                    top_line = row + 1 - rows;
                }
                if col < left_column {
                    left_column = col;
                }
                if col >= left_column + cols {
                    left_column = col + 1 - cols;
                }
                left_column = left_column.min(col.saturating_sub(cols - 1));
            }
            Event::ClientMessage(e) if e.type_ == protocols && e.data.as_data32()[0] == delete => {
                return Ok(())
            }
            Event::DestroyNotify(_) => return Ok(()),
            Event::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                if !state.is_open() {
                    let count = notepad_lines(&session.text()).len();
                    let rows = (h.saturating_sub(BAR_H + 38) / 16).max(1) as usize;
                    top_line = if e.detail == 4 {
                        top_line.saturating_sub(3)
                    } else {
                        (top_line + 3).min(count.saturating_sub(rows))
                    };
                }
            }
            Event::ButtonPress(e)
                if e.detail == 1
                    && !state.is_open()
                    && e.event_y >= BAR_H as i16
                    && e.event_y < h.saturating_sub(24) as i16 =>
            {
                let row = top_line + ((e.event_y - BAR_H as i16 - 5).max(0) / 16) as usize;
                let col = left_column + ((e.event_x - 3).max(0) / 6) as usize;
                let pos = notepad_hit(&session.text(), row, col);
                let anchor = if e.state.contains(KeyButMask::SHIFT) {
                    session.selection().0
                } else {
                    pos
                };
                drag_anchor = Some(anchor);
                session.set_selection(anchor, pos);
            }
            Event::MotionNotify(e) if drag_anchor.is_some() => {
                let row = top_line + ((e.event_y - BAR_H as i16 - 5).max(0) / 16) as usize;
                let col = left_column + ((e.event_x - 3).max(0) / 6) as usize;
                let pos = notepad_hit(&session.text(), row, col);
                session.set_selection(drag_anchor.unwrap(), pos);
            }
            Event::ButtonRelease(e) if e.detail == 1 => {
                drag_anchor = None;
            }
            Event::ButtonPress(e) if e.detail == 1 => match state.click(e.event_x, e.event_y) {
                Action::Command(cmd) => match cmd.as_str() {
                    "M_NEW" => {
                        status = if session.new_doc() {
                            "New document".into()
                        } else {
                            "Save changes first".into()
                        };
                    }
                    "M_SAVE" | "M_SAVEAS" => {
                        status = if let Some(path) = output {
                            match session
                                .original_save("scratch.txt")
                                .and_then(|d| save_new(path, &d))
                            {
                                Ok(()) => "Saved new file".into(),
                                Err(e) => {
                                    session.modified = true;
                                    format!("Save: {e}")
                                }
                            }
                        } else {
                            "Use --out to select a new file".into()
                        };
                    }
                    "M_EXIT" => return Ok(()),
                    "M_FIND" => {
                        finding = true;
                        query.clear();
                    }
                    "M_FINDNEXT" => {
                        status = if query.is_empty() {
                            finding = true;
                            "Enter search".into()
                        } else if session.search(&query, false, false)? {
                            "Found".into()
                        } else {
                            "Not found".into()
                        };
                    }
                    "M_SELECTALL" => session.set_selection(0, session.text().len()),
                    "M_CLEAR" => session.replace(b""),
                    "M_DATETIME" => session.date(),
                    _ => {
                        status = format!("{cmd}: not ported");
                    }
                },
                _ => {}
            },
            Event::KeyPress(e) => {
                let keys = c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms;
                let idx = if e.state.contains(KeyButMask::SHIFT) {
                    1
                } else {
                    0
                };
                let mut key = *keys.get(idx).unwrap_or(&0);
                if key == 0 {
                    key = *keys.first().unwrap_or(&0);
                }
                if key == 0xff1b {
                    finding = false;
                    state.close();
                    continue;
                }
                if finding {
                    if key == 0xff0d {
                        finding = false;
                        status = if session.search(&query, false, false).unwrap_or(false) {
                            "Found".into()
                        } else {
                            "Not found".into()
                        };
                    } else if key == 0xff08 {
                        query.pop();
                    } else if (32..=126).contains(&key) && query.len() < 31 {
                        query.push(key as u8 as char);
                    }
                    continue;
                }
                let (a, b) = session.selection();
                let bytes = session.text();
                let len = bytes.len();
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                if ctrl {
                    match key {
                        0x61 | 0x41 => session.set_selection(0, len),
                        0x66 | 0x46 => {
                            finding = true;
                            query.clear();
                        }
                        0x73 | 0x53 => {
                            status = if let Some(path) = output {
                                match session
                                    .original_save("scratch.txt")
                                    .and_then(|d| save_new(path, &d))
                                {
                                    Ok(()) => "Saved new file".into(),
                                    Err(e) => {
                                        session.modified = true;
                                        format!("Save: {e}")
                                    }
                                }
                            } else {
                                "Use --out to select a new file".into()
                            };
                        }
                        _ => {}
                    }
                    continue;
                }
                match key {
                    0xff08 => {
                        if a == b && a > 0 {
                            let start = if a >= 2 && &bytes[a - 2..a] == b"\r\n" {
                                a - 2
                            } else {
                                a - 1
                            };
                            session.set_selection(start, b)
                        }
                        session.replace(b"");
                    }
                    0xffff => {
                        if a == b && b < len {
                            let end = if bytes.get(b..b.saturating_add(2)) == Some(b"\r\n") {
                                b + 2
                            } else {
                                b + 1
                            };
                            session.set_selection(a, end)
                        }
                        session.replace(b"");
                    }
                    0xff51 => {
                        let pos = if a != b {
                            a
                        } else if a >= 2 && &bytes[a - 2..a] == b"\r\n" {
                            a - 2
                        } else {
                            a.saturating_sub(1)
                        };
                        session.set_selection(pos, pos);
                    }
                    0xff53 => {
                        let pos = if a != b {
                            b
                        } else if bytes.get(b..b.saturating_add(2)) == Some(b"\r\n") {
                            b + 2
                        } else {
                            (b + 1).min(len)
                        };
                        session.set_selection(pos, pos);
                    }
                    0xff52 | 0xff54 | 0xff50 | 0xff57 | 0xff55 | 0xff56 => {
                        let lines = notepad_lines(&bytes);
                        let row = lines
                            .iter()
                            .rposition(|&(start, _)| start <= b)
                            .unwrap_or(0);
                        let (start, end) = lines[row];
                        let column = b.saturating_sub(start);
                        let page = (h.saturating_sub(BAR_H + 38) / 16).max(1) as usize;
                        let dest = match key {
                            0xff50 => start,
                            0xff57 => end,
                            0xff52 => notepad_hit(&bytes, row.saturating_sub(1), column),
                            0xff54 => notepad_hit(&bytes, (row + 1).min(lines.len() - 1), column),
                            0xff55 => notepad_hit(&bytes, row.saturating_sub(page), column),
                            _ => notepad_hit(&bytes, (row + page).min(lines.len() - 1), column),
                        };
                        session.set_selection(dest, dest);
                    }
                    0xff0d => session.replace(b"\r\n"),
                    0xffc0 => {
                        if query.is_empty() {
                            finding = true;
                        } else {
                            status = if session.search(&query, false, false)? {
                                "Found".into()
                            } else {
                                "Not found".into()
                            };
                        }
                    }
                    0xffc2 => session.date(),
                    32..=126 => session.replace(&[key as u8]),
                    _ => {}
                }
                let caret = session.selection().1;
                let text = session.text();
                let lines = notepad_lines(&text);
                let row = lines
                    .iter()
                    .rposition(|&(start, _)| start <= caret)
                    .unwrap_or(0);
                let rows = (h.saturating_sub(BAR_H + 38) / 16).max(1) as usize;
                if row < top_line {
                    top_line = row;
                }
                if row >= top_line + rows {
                    top_line = row + 1 - rows;
                }
                let col = caret.saturating_sub(lines[row].0);
                let cols = (w.saturating_sub(12) / 6).max(1) as usize;
                if col < left_column {
                    left_column = col;
                }
                if col >= left_column + cols {
                    left_column = col + 1 - cols;
                }
            }
            _ => {}
        }
    }
}
