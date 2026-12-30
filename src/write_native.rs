//! Windows Write local native search/text-view component.
//! Search and replacement are implemented as bounded Rust byte operations.
#[path = "file_edit_viewport.rs"]
mod viewport;
use std::{error::Error, fs, io::Write, path::Path};
use win31_linux::{
    abi::Defines,
    dialog::{self, Dialog},
    model::{Action, Rect, State},
    resource::{parse_menu, Menu},
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT,
};
type R<T> = Result<T, Box<dyn Error>>;
const MAX_DOC: usize = 65536;
#[derive(Clone, Copy)]
enum Token {
    Byte(u8),
    Any,
    Paragraph,
    White,
}
fn tokens(pattern: &[u8]) -> Vec<Token> {
    let mut iter = pattern.iter().copied();
    let mut out = Vec::new();
    while let Some(b) = iter.next() {
        out.push(match b {
            b'?' => Token::Any,
            b'^' => match iter.next() {
                Some(b't' | b'T') => Token::Byte(b'\t'),
                Some(b'p' | b'P') => Token::Paragraph,
                Some(b'w' | b'W') => Token::White,
                Some(c) => Token::Byte(c),
                None => Token::Byte(b'^'),
            },
            c => Token::Byte(c),
        });
    }
    out
}
fn match_at(text: &[u8], mut i: usize, tokens: &[Token], case: bool) -> Option<usize> {
    for token in tokens {
        match token {
            Token::Byte(b) => {
                let got = *text.get(i)?;
                if !(if case {
                    *b == got
                } else {
                    b.eq_ignore_ascii_case(&got)
                }) {
                    return None;
                }
                i += 1;
            }
            Token::Any => {
                let b = *text.get(i)?;
                if b == b'\r' || b == b'\n' {
                    return None;
                }
                i += 1;
            }
            Token::Paragraph => {
                if text.get(i..i + 2) == Some(b"\r\n") {
                    i += 2;
                } else if text.get(i) == Some(&b'\n') {
                    i += 1;
                } else {
                    return None;
                }
            }
            Token::White => {
                let start = i;
                while text.get(i).is_some_and(|b| matches!(*b, b' ' | b'\t')) {
                    i += 1;
                }
                if i == start {
                    return None;
                }
            }
        }
    }
    Some(i)
}
fn find(
    text: &[u8],
    pattern: &[u8],
    start: usize,
    case: bool,
    whole: bool,
) -> R<Option<(usize, usize)>> {
    if text.len() > MAX_DOC
        || pattern.is_empty()
        || pattern.len() > 128
        || start > text.len()
        || pattern.contains(&0)
    {
        return Err("bounded Write search input invalid".into());
    }
    let tokens = tokens(pattern);
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    for a in start..text.len() {
        if whole && a > 0 && word(text[a - 1]) {
            continue;
        }
        if let Some(b) = match_at(text, a, &tokens, case) {
            if !whole || b == text.len() || !word(text[b]) {
                return Ok(Some((a, b)));
            }
        }
    }
    Ok(None)
}
fn replacement(pattern: &[u8]) -> R<Vec<u8>> {
    if pattern.len() > 128 {
        return Err("replacement length".into());
    }
    let mut out = Vec::new();
    let mut iter = pattern.iter().copied();
    while let Some(b) = iter.next() {
        if b == b'^' {
            match iter.next() {
                Some(b't' | b'T') => out.push(b'\t'),
                Some(b'p' | b'P') => out.extend_from_slice(b"\r\n"),
                Some(c) => out.push(c),
                None => out.push(b'^'),
            }
        } else {
            out.push(b);
        }
    }
    Ok(out)
}
fn replace_all(
    text: &[u8],
    pattern: &[u8],
    repl: &[u8],
    case: bool,
    whole: bool,
) -> R<(Vec<u8>, usize)> {
    let mut data = text.to_vec();
    let mut at = 0;
    let mut count = 0;
    while let Some((a, b)) = find(&data, pattern, at, case, whole)? {
        if b == a || count >= 4096 || data.len() - (b - a) + repl.len() > MAX_DOC {
            return Err("bounded replacement limit".into());
        }
        data.splice(a..b, repl.iter().copied());
        at = a + repl.len();
        count += 1;
    }
    Ok((data, count))
}
fn wri_text(raw: &[u8]) -> R<Vec<u8>> {
    if raw.len() < 128
        || raw.len() > 8 * 1024 * 1024
        || u16::from_le_bytes(raw[..2].try_into()?) != 0xbe31
    {
        return Err("unsupported Write file header".into());
    }
    // The Win16 FIB contains seven 16-bit tool-header words before fcMac,
    // with its character stream beginning at the 128-byte sector boundary.
    let end = u32::from_le_bytes(raw[14..18].try_into()?) as usize;
    if !(128..=raw.len()).contains(&end) || end - 128 > MAX_DOC {
        return Err("Write FIB character range invalid".into());
    }
    Ok(raw[128..end].to_vec())
}
fn read_text(p: &Path) -> R<Vec<u8>> {
    if fs::metadata(p)?.len() > 8 * 1024 * 1024 {
        return Err("input file too large".into());
    }
    let b = fs::read(p)?;
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wri")) {
        return wri_text(&b);
    }
    if b.len() > MAX_DOC || b.contains(&0) {
        return Err("only bounded text files or supported WRI character streams".into());
    }
    Ok(b)
}
fn menu(source: &Path) -> R<Menu> {
    let raw = fs::read(source.join("messages/usa/WRITE.RC"))?;
    if raw.len() > 1024 * 1024 {
        return Err("resource limit".into());
    }
    let rc: String = raw.into_iter().map(char::from).collect();
    let mut in_menu = false;
    let mut depth = 0;
    let mut began = false;
    let mut out = String::new();
    let mut cond: Vec<bool> = Vec::new();
    for l in rc.lines() {
        let t = l.trim();
        if !in_menu {
            let fields: Vec<_> = t.split_whitespace().collect();
            if fields.len() >= 2
                && fields[0].eq_ignore_ascii_case("mw_menu")
                && fields[1].eq_ignore_ascii_case("menu")
            {
                in_menu = true;
            } else {
                continue;
            }
        }
        if t.starts_with("#if") {
            // This resource has OLE-enabled and normal help menu branches.
            let yes = match t {
                _ if t.starts_with("#if defined(OLE)") => true,
                _ if t.starts_with("#if !defined(SMALL_OLE_UI)") => true,
                _ if t.starts_with("#ifndef NOHELP") => true,
                _ => return Err(format!("unknown Write menu conditional: {t}").into()),
            };
            cond.push(yes);
            continue;
        }
        if t.starts_with("#else") {
            let q = cond.last_mut().ok_or("menu #else without #if")?;
            *q = !*q;
            continue;
        }
        if t.starts_with("#endif") {
            cond.pop().ok_or("menu #endif without #if")?;
            continue;
        }
        if cond.iter().any(|&x| !x) {
            continue;
        }
        out.push_str(l);
        out.push('\n');
        if t.eq_ignore_ascii_case("begin") {
            depth += 1;
            began = true;
        }
        if t.eq_ignore_ascii_case("end") {
            depth -= 1;
            if began && depth == 0 {
                break;
            }
        }
    }
    if !in_menu || depth != 0 {
        return Err("unknown original Write menu structure".into());
    }
    Ok(parse_menu(&out, "mw_menu")?)
}
fn find_dialog(source: &Path, name: &str) -> R<Dialog> {
    let raw = fs::read(source.join("messages/usa/WRITE.DLG"))?;
    if raw.len() > 1024 * 1024 {
        return Err("resource limit".into());
    }
    let text: String = raw.into_iter().map(char::from).collect();
    let mut inside = false;
    let mut lines: Vec<String> = vec![];
    for l in text.lines() {
        let t = l.trim();
        if !inside {
            if t.starts_with(&format!("{name} DIALOG ")) {
                inside = true;
            } else {
                continue;
            }
        }
        if t.is_empty() {
            continue;
        }
        if t.starts_with(&format!("{name} DIALOG "))
            || t.starts_with("CAPTION ")
            || t.starts_with("STYLE ")
            || t.starts_with("FONT ")
            || t.starts_with("CONTROL ")
            || t == "BEGIN"
            || t == "END"
        {
            lines.push(t.into());
        } else {
            let last = lines.last_mut().ok_or("unsupported dialog continuation")?;
            last.push(' ');
            last.push_str(t);
        }
        if t == "END" {
            break;
        }
    }
    Ok(dialog::parse_dialog(&lines.join("\n"), name)?)
}
fn proof() -> R<()> {
    for (doc, pat, case, expected) in [
        (&b"A dog and Dog"[..], &b"DOG"[..], false, Some((2, 5))),
        (&b"A dog and Dog"[..], &b"DOG"[..], true, None),
        (&b"aXc abc"[..], &b"a?c"[..], true, Some((0, 3))),
        (&b"x\tZ"[..], &b"^t"[..], true, Some((1, 2))),
        (&b"a?z"[..], &b"^?"[..], true, Some((1, 2))),
        (&b"ab\r\nc"[..], &b"^p"[..], true, Some((2, 4))),
        (&b"a  b"[..], &b"a^wb"[..], true, Some((0, 4))),
    ] {
        let result = find(doc, pat, 0, case, false)?;
        if result != expected {
            return Err(format!(
                "original search mismatch {doc:?} {pat:?}: {result:?} expected {expected:?}"
            )
            .into());
        }
    }
    assert_eq!(find(b"doggy dog", b"dog", 0, true, true)?, Some((6, 9)));
    assert_eq!(replacement(b"x^ty^pz")?, b"x\ty\r\nz");
    let (changed, count) = replace_all(b"dog dog", b"dog", &replacement(b"cat")?, true, true)?;
    assert_eq!(changed, b"cat cat");
    assert_eq!(count, 2);
    let mut fixture = vec![0u8; 128];
    fixture[0..2].copy_from_slice(&0xbe31u16.to_le_bytes());
    fixture[14..18].copy_from_slice(&132u32.to_le_bytes());
    fixture.extend_from_slice(b"test");
    assert_eq!(wri_text(&fixture)?, b"test");
    assert!(wri_text(&fixture[..129]).is_err());
    println!("WRITE_ORIGINAL_SEARCH_PASS literal/case/wildcard/escaped/tab/paragraph/whitespace; WRI bounds");
    Ok(())
}
struct Host {
    c: RustConnection,
    win: u32,
    gc: u32,
    white: u32,
    black: u32,
    gray: u32,
    blue: u32,
    protocols: u32,
    delete: u32,
    w: u16,
    h: u16,
    state: State,
    defs: Defines,
    dialog: Dialog,
    change_dialog: Dialog,
    replacing: bool,
    edit_replacement: bool,
    repl_text: Vec<u8>,
    text: Vec<u8>,
    cursor: usize,
    selection: Option<(usize, usize)>,
    pattern: Vec<u8>,
    case: bool,
    whole: bool,
    show_find: bool,
    scroll: usize,
    status: String,
    out: Option<std::path::PathBuf>,
}
impl Host {
    fn new(source: &Path, text: Vec<u8>, out: Option<std::path::PathBuf>) -> R<Self> {
        let (c, n) = RustConnection::connect(None)?;
        let s = &c.setup().roots[n];
        let (root, white, black, visual, cmap) = (
            s.root,
            s.white_pixel,
            s.black_pixel,
            s.root_visual,
            s.default_colormap,
        );
        let (w, h) = (
            720u16.min(s.width_in_pixels),
            500u16.min(s.height_in_pixels),
        );
        let gray = c.alloc_color(cmap, 0xc000, 0xc000, 0xc000)?.reply()?.pixel;
        let blue = c.alloc_color(cmap, 0, 0, 0x8888)?.reply()?.pixel;
        let win = c.generate_id()?;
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
            visual,
            &CreateWindowAux::new().background_pixel(white).event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY,
            ),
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
            b"Windows Write - local source port",
        )?
        .check()?;
        let font = c.generate_id()?;
        c.open_font(font, b"fixed")?.check()?;
        let gc = c.generate_id()?;
        c.create_gc(
            gc,
            win,
            &CreateGCAux::new()
                .font(font)
                .foreground(black)
                .background(white),
        )?
        .check()?;
        c.close_font(font)?.check()?;
        viewport::hints(&c, win, (530, 250), None)?;
        c.map_window(win)?.check()?;
        c.flush()?;
        Ok(Self {
            c,
            win,
            gc,
            white,
            black,
            gray,
            blue,
            protocols,
            delete,
            w,
            h,
            state: State::new(menu(source)?),
            defs: Defines::read(source.join("MENUDEFS.H"))?,
            dialog: find_dialog(source, "dlgFind")?,
            change_dialog: find_dialog(source, "dlgChange")?,
            replacing: false,
            edit_replacement: false,
            repl_text: Vec::new(),
            text,
            cursor: 0,
            selection: None,
            pattern: Vec::new(),
            case: false,
            whole: false,
            show_find: false,
            scroll: 0,
            status: "Plain character stream; formatting/OLE not connected".into(),
            out,
        })
    }
    fn rect(&self, r: Rect, color: u32) -> R<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(color))?;
        self.c.poly_fill_rectangle(
            self.win,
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
    fn outline(&self, r: Rect) -> R<()> {
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(self.black))?;
        self.c.poly_rectangle(
            self.win,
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
    fn label(&self, x: i16, y: i16, b: &str, fg: u32) -> R<()> {
        if x < 0 || y < 0 || x as u16 >= self.w || y as u16 >= self.h {
            return Ok(());
        }
        let bytes: Vec<u8> = b
            .chars()
            .take(self.w.saturating_sub(x as u16) as usize / 6)
            .map(|c| {
                if c.is_ascii() && !c.is_ascii_control() {
                    c as u8
                } else {
                    b'?'
                }
            })
            .collect();
        self.c
            .change_gc(self.gc, &ChangeGCAux::new().foreground(fg))?;
        for (i, chunk) in bytes.chunks(250).enumerate() {
            let mut item = vec![chunk.len() as u8, 0];
            item.extend(chunk);
            self.c
                .poly_text8(self.win, self.gc, x + (i * 250 * 6) as i16, y, &item)?;
        }
        Ok(())
    }
    // Shared wrapped line map keeps rendering, pointer hit testing, cursor
    // navigation and scrolling consistent after a resize.
    fn layout(&self) -> Vec<(usize, usize)> {
        let max = (self.w.saturating_sub(40) / 6).max(1) as usize;
        let (mut line, mut col) = (0usize, 0usize);
        let mut layout = Vec::with_capacity(self.text.len() + 1);
        for &ch in &self.text {
            if col >= max && !matches!(ch, b'\r' | b'\n' | 0xb | 0xc) {
                line += 1;
                col = 0;
            }
            layout.push((line, col));
            match ch {
                b'\r' => {}
                b'\n' | 0xb | 0xc => {
                    line += 1;
                    col = 0;
                }
                b'\t' => col += 4 - col % 4,
                _ => col += 1,
            }
        }
        if col >= max {
            line += 1;
            col = 0;
        }
        layout.push((line, col));
        layout
    }
    fn rows(&self) -> usize {
        (self.h.saturating_sub(75) / 14).max(1) as usize
    }
    fn max_scroll(&self) -> usize {
        self.layout()
            .last()
            .map(|v| v.0 + 1)
            .unwrap_or(1)
            .saturating_sub(self.rows())
    }
    fn ensure_cursor(&mut self) {
        let layout = self.layout();
        let row = layout[self.cursor.min(self.text.len())].0;
        let rows = self.rows();
        self.scroll = self.scroll.min(
            layout
                .last()
                .unwrap()
                .0
                .saturating_add(1)
                .saturating_sub(rows),
        );
        if row < self.scroll {
            self.scroll = row;
        }
        if row >= self.scroll + rows {
            self.scroll = row + 1 - rows;
        }
    }
    fn positions(&self) -> Vec<(usize, i16, i16)> {
        self.layout()
            .into_iter()
            .enumerate()
            .filter_map(|(i, (r, c))| {
                if r >= self.scroll && r - self.scroll < self.rows() {
                    let x = 20 + 6 * c as i16;
                    let y = 43 + 14 * (r - self.scroll) as i16;
                    if x >= 0 && x as u16 + 1 < self.w && y as u16 + 3 < self.h.saturating_sub(20) {
                        return Some((i, x, y));
                    }
                }
                None
            })
            .collect()
    }
    fn active_dialog(&self) -> &Dialog {
        if self.replacing {
            &self.change_dialog
        } else {
            &self.dialog
        }
    }
    fn dialog_pos(&self, r: &dialog::DluRect) -> Rect {
        Rect {
            x: ((self.w.saturating_sub(self.active_dialog().rect.w * 2)) / 2) as i16 + r.x * 2,
            y: (self.h.saturating_sub(self.active_dialog().rect.h * 2) / 2) as i16 + r.y * 2,
            w: r.w * 2,
            h: r.h * 2,
        }
    }
    fn draw(&self) -> R<()> {
        self.rect(
            Rect {
                x: 0,
                y: 0,
                w: self.w,
                h: self.h,
            },
            self.white,
        )?;
        for (i, x, y) in self.positions() {
            if let Some(&b) = self.text.get(i) {
                if !matches!(b, b'\r' | b'\n' | 0xb | 0xc) {
                    let selected = self.selection.is_some_and(|(a, z)| i >= a && i < z);
                    if selected {
                        self.rect(
                            Rect {
                                x,
                                y: y - 11,
                                w: 6,
                                h: 14,
                            },
                            self.blue,
                        )?;
                    }
                    let ch = if b == b'\t' {
                        ' '
                    } else if (32..=126).contains(&b) {
                        b as char
                    } else {
                        '?'
                    };
                    self.label(
                        x,
                        y,
                        &ch.to_string(),
                        if selected { self.white } else { self.black },
                    )?;
                }
            }
            if i == self.cursor && !self.show_find {
                self.rect(
                    Rect {
                        x,
                        y: y - 11,
                        w: 1,
                        h: 14,
                    },
                    self.black,
                )?;
            }
        }
        self.rect(
            Rect {
                x: 0,
                y: 0,
                w: self.w,
                h: 26,
            },
            self.gray,
        )?;
        self.rect(
            Rect {
                x: 0,
                y: self.h.saturating_sub(20) as i16,
                w: self.w,
                h: 20,
            },
            self.gray,
        )?;
        self.label(5, self.h.saturating_sub(6) as i16, &self.status, self.black)?;
        for row in self.state.bars() {
            self.outline(row.area)?;
            self.label(row.area.x + 9, 18, &row.label, self.black)?;
        }
        for panel in self.state.panels() {
            for row in panel {
                self.rect(row.area, self.gray)?;
                self.outline(row.area)?;
                if !row.separator {
                    self.label(row.area.x + 6, row.area.y + 16, &row.label, self.black)?;
                }
            }
        }
        if self.show_find {
            let base = self.dialog_pos(&dialog::DluRect {
                x: 0,
                y: 0,
                w: self.active_dialog().rect.w,
                h: self.active_dialog().rect.h,
            });
            self.rect(base, self.gray)?;
            self.outline(base)?;
            for c in &self.active_dialog().controls {
                let r = self.dialog_pos(&c.rect);
                let label = win31_linux::model::label(&c.label);
                if c.class.eq_ignore_ascii_case("edit") {
                    self.rect(r, self.white)?;
                    self.outline(r)?;
                    self.label(
                        r.x + 3,
                        r.y + 14,
                        &{
                            let raw = if c.id == "idiChangeTo" {
                                &self.repl_text
                            } else {
                                &self.pattern
                            };
                            let cols = (r.w.saturating_sub(6) / 6) as usize;
                            String::from_utf8_lossy(&raw[raw.len().saturating_sub(cols)..])
                                .into_owned()
                        },
                        self.black,
                    )?;
                } else if c.style.contains("BS_CHECKBOX") {
                    let square = Rect {
                        x: r.x + 1,
                        y: r.y + 2,
                        w: 12,
                        h: 12,
                    };
                    self.rect(square, self.white)?;
                    self.outline(square)?;
                    if (c.id == "idiMatchCase" && self.case)
                        || (c.id == "idiWholeWord" && self.whole)
                    {
                        self.label(square.x + 3, square.y + 10, "X", self.black)?;
                    }
                    self.label(r.x + 17, r.y + 13, &label, self.black)?;
                } else if c.style.contains("PUSHBUTTON") {
                    self.outline(r)?;
                    self.label(r.x + 3, r.y + 16, &label, self.black)?;
                } else {
                    self.label(r.x, r.y + 12, &label, self.black)?;
                }
            }
        }
        self.c.flush()?;
        Ok(())
    }
    fn do_find(&mut self) -> R<()> {
        if self.pattern.is_empty() {
            self.status = "Enter original Write search pattern".into();
            return Ok(());
        }
        let start = self.selection.map(|(_, b)| b).unwrap_or(self.cursor);
        self.selection = find(&self.text, &self.pattern, start, self.case, self.whole)?;
        if let Some((a, b)) = self.selection {
            self.cursor = a;
            self.scroll = self.layout()[a].0.saturating_sub(3);
            self.ensure_cursor();
            self.status = format!("Original Write search: {a}..{b}");
            println!("WRITE_NATIVE_ORIGINAL_MATCH {a} {b}");
        } else {
            self.status = "No match".into();
        }
        Ok(())
    }
    fn do_replace(&mut self, all: bool) -> R<()> {
        if self.pattern.is_empty() {
            self.status = "Enter search pattern".into();
            return Ok(());
        }
        let repl = replacement(&self.repl_text)?;
        if all {
            let (data, count) =
                replace_all(&self.text, &self.pattern, &repl, self.case, self.whole)?;
            self.text = data;
            self.selection = None;
            self.cursor = 0;
            self.scroll = 0;
            self.status = format!("Replaced {count} matches");
            println!("WRITE_NATIVE_ORIGINAL_REPLACE_ALL {count}");
        } else {
            if self.selection.is_none() {
                self.do_find()?;
            }
            if let Some((a, b)) = self.selection {
                if b == a || self.text.len() - (b - a) + repl.len() > MAX_DOC {
                    return Err("bounded replacement limit".into());
                }
                self.text.splice(a..b, repl.iter().copied());
                self.cursor = a + repl.len();
                self.selection = None;
                self.status = "Replaced current match".into();
                println!("WRITE_NATIVE_ORIGINAL_REPLACE {a} {b}");
                self.do_find()?;
            }
        }
        Ok(())
    }
    fn save(&mut self) -> R<()> {
        if let Some(ref p) = self.out {
            match fs::OpenOptions::new().write(true).create_new(true).open(p) {
                Ok(mut f) => {
                    f.write_all(&self.text)?;
                    self.status = "Saved new plain text file".into();
                }
                Err(e) => self.status = format!("Save refused: {e}"),
            }
        } else {
            self.status = "Specify a new --out path to export plain text".into();
        }
        Ok(())
    }
    fn command(&mut self, c: &str) -> R<bool> {
        let id = self.defs.resolve(c);
        let is = |symbol: &str| c == symbol || (id.is_some() && id == self.defs.resolve(symbol));
        if is("imiFind") {
            self.show_find = true;
            self.replacing = false;
            self.edit_replacement = false;
        } else if is("imiChange") {
            self.show_find = true;
            self.replacing = true;
            self.edit_replacement = false;
        } else if is("imiFindAgain") {
            self.do_find()?;
        } else if is("imiNew") {
            self.text.clear();
            self.cursor = 0;
            self.selection = None;
            self.scroll = 0;
        } else if is("imiSave") || is("imiSaveAs") {
            self.save()?;
        } else if is("imiQuit") {
            return Ok(false);
        } else {
            self.status = format!("Original resource command not yet connected: {c}");
        }
        Ok(true)
    }
    fn press(&mut self, x: i16, y: i16) -> R<bool> {
        if self.show_find {
            if let Some(id) = self
                .active_dialog()
                .controls
                .iter()
                .find(|c| self.dialog_pos(&c.rect).contains(x, y))
                .map(|c| c.id.clone())
            {
                match id.as_str() {
                    "idiFindNext" => self.do_find()?,
                    "idiFind" | "idiChange" => self.edit_replacement = false,
                    "idiChangeTo" => self.edit_replacement = true,
                    "idiChangeThenFind" => self.do_replace(false)?,
                    "idiChangeAll" => self.do_replace(true)?,
                    "idiCancel" => self.show_find = false,
                    "idiMatchCase" => self.case = !self.case,
                    "idiWholeWord" => self.whole = !self.whole,
                    _ => {}
                }
            }
        } else if let Action::Command(c) = self.state.click(x, y) {
            return self.command(&c);
        } else if !self.state.is_open() && y >= 32 && y < (self.h.saturating_sub(20)) as i16 {
            if let Some((i, _, _)) = self
                .positions()
                .into_iter()
                .filter(|(_, _, b)| y >= *b - 11 && y < *b + 3)
                .min_by_key(|(_, a, _)| (*a as i32 - x as i32).abs())
            {
                self.cursor = i;
                self.selection = None;
            }
        }
        Ok(true)
    }
    fn key(&mut self, e: KeyPressEvent) -> R<bool> {
        let m = self.c.get_keyboard_mapping(e.detail, 1)?.reply()?;
        let shift = e.state.contains(KeyButMask::SHIFT);
        let k = *m
            .keysyms
            .get(usize::from(shift))
            .or_else(|| m.keysyms.first())
            .unwrap_or(&0);
        if self.show_find {
            match k {
                0xff1b => self.show_find = false,
                0xff0d => self.do_find()?,
                0xff09 if self.replacing => self.edit_replacement = !self.edit_replacement,
                0xff08 => {
                    if self.edit_replacement {
                        self.repl_text.pop();
                    } else {
                        self.pattern.pop();
                    }
                }
                32..=126 => {
                    let target = if self.edit_replacement {
                        &mut self.repl_text
                    } else {
                        &mut self.pattern
                    };
                    if target.len() < 128 {
                        target.push(k as u8);
                    }
                }
                _ => {}
            }
        } else {
            if k == 0xff1b {
                if self.state.is_open() {
                    self.state.close();
                } else {
                    return Ok(false);
                }
            } else if k == 0xffc0 {
                self.do_find()?;
            } else if e.state.contains(KeyButMask::CONTROL) && matches!(k, 0x66 | 0x46) {
                self.show_find = true;
                self.replacing = false;
                self.edit_replacement = false;
            } else {
                self.selection = None;
                match k {
                    0xff51 => self.cursor = self.cursor.saturating_sub(1),
                    0xff53 => self.cursor = (self.cursor + 1).min(self.text.len()),
                    0xff52 | 0xff54 | 0xff50 | 0xff57 | 0xff55 | 0xff56 => {
                        let layout = self.layout();
                        let (row, col) = layout[self.cursor];
                        let end = layout.last().unwrap().0;
                        let target = match k {
                            0xff52 => row.saturating_sub(1),
                            0xff54 => (row + 1).min(end),
                            0xff55 => row.saturating_sub(self.rows()),
                            0xff56 => (row + self.rows()).min(end),
                            _ => row,
                        };
                        self.cursor = layout
                            .iter()
                            .enumerate()
                            .filter(|(_, v)| v.0 == target)
                            .min_by_key(|(_, v)| {
                                if k == 0xff50 {
                                    v.1
                                } else if k == 0xff57 {
                                    usize::MAX - v.1
                                } else {
                                    v.1.abs_diff(col)
                                }
                            })
                            .map(|(i, _)| i)
                            .unwrap_or(self.cursor);
                    }
                    0xff08 if self.cursor > 0 => {
                        self.cursor -= 1;
                        self.text.remove(self.cursor);
                    }
                    0xffff if self.cursor < self.text.len() => {
                        self.text.remove(self.cursor);
                    }
                    0xff0d if self.text.len() + 2 <= MAX_DOC => {
                        self.text.splice(self.cursor..self.cursor, [b'\r', b'\n']);
                        self.cursor += 2;
                    }
                    32..=126 if self.text.len() < MAX_DOC => {
                        self.text.insert(self.cursor, k as u8);
                        self.cursor += 1;
                    }
                    _ => {}
                }
            }
        }
        Ok(true)
    }
    fn run(mut self, smoke: bool) -> R<()> {
        self.draw()?;
        if smoke {
            self.pattern = b"line".to_vec();
            self.do_find()?;
            self.draw()?;
            let _ = self
                .c
                .get_image(ImageFormat::Z_PIXMAP, self.win, 0, 0, 20, 20, u32::MAX)?
                .reply()?;
            println!(
                "WRITE_NATIVE_X11_OK controls={} selection={:?}",
                self.dialog.controls.len(),
                self.selection
            );
            self.c.destroy_window(self.win)?.check()?;
            return Ok(());
        }
        loop {
            match self.c.wait_for_event()? {
                Event::Expose(e) if e.count == 0 => self.draw()?,
                Event::ConfigureNotify(e) if e.window == self.win => {
                    let old = self
                        .layout()
                        .iter()
                        .position(|v| v.0 >= self.scroll)
                        .unwrap_or(self.text.len());
                    self.w = e.width;
                    self.h = e.height;
                    self.scroll = self.layout()[old].0.min(self.max_scroll());
                    self.ensure_cursor();
                    self.draw()?;
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    if !self.press(e.event_x, e.event_y)? {
                        break;
                    }
                    self.draw()?;
                }
                Event::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                    if e.detail == 4 {
                        self.scroll = self.scroll.saturating_sub(3);
                    } else {
                        self.scroll = (self.scroll + 3).min(self.max_scroll());
                    }
                    self.draw()?;
                }
                Event::KeyPress(e) => {
                    if !self.key(e)? {
                        break;
                    }
                    self.ensure_cursor();
                    self.draw()?;
                }
                Event::ClientMessage(e)
                    if e.type_ == self.protocols && e.data.as_data32()[0] == self.delete =>
                {
                    break
                }
                Event::DestroyNotify(e) if e.window == self.win => return Ok(()),
                _ => {}
            }
        }
        self.c.destroy_window(self.win)?.check()?;
        self.c.flush()?;
        Ok(())
    }
}
pub fn run() -> R<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--proof"] {
        return proof();
    }
    let source = std::path::PathBuf::from(
        args.first()
            .ok_or("usage: write-native SOURCE [--input FILE] [--out NEW_FILE] [--smoke]")?,
    );
    let (mut input, mut out, mut smoke) = (None, None, false);
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--smoke" => smoke = true,
            "--input" if input.is_none() => {
                input = Some(std::path::PathBuf::from(
                    rest.next().ok_or("missing input")?,
                ))
            }
            "--out" if out.is_none() => {
                out = Some(std::path::PathBuf::from(
                    rest.next().ok_or("missing output")?,
                ))
            }
            _ => return Err("unknown option".into()),
        }
    }
    let data = if let Some(ref p) = input {
        read_text(p)?
    } else {
        b"Windows Write native character stream.\r\nSecond line for search.\r\n".to_vec()
    };
    if smoke {
        proof()?;
    }
    Host::new(&source, data, out)?.run(smoke)
}
