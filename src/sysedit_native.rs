//! SysEdit local scratch-document host. No host system file reads/writes.
#[path = "packager_ui.rs"]
mod ui;
use std::path::Path;
use ui::{bounds, control_id, draw_dialog, validate_dialog, Edit, Window, R};
use win31_linux::{
    abi::Defines,
    dialog::read_dialog,
    model::{Action, Rect, State},
    resource::read_menu,
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{ConnectionExt, KeyButMask},
        Event,
    },
};

const CAP: usize = 16_384;
const PAD: usize = 162;
#[derive(Clone, Copy)]
struct Ids {
    case: u16,
    search: u16,
    prev: u16,
}
impl Ids {
    fn load(src: &Path) -> R<Self> {
        let d = Defines::read(src.join("SYSEDIT.H"))?;
        let get = |n: &str| -> R<u16> { d.resolve(n).ok_or_else(|| format!("missing {n}").into()) };
        Ok(Self {
            case: get("IDD_CASE")?,
            search: get("IDD_SEARCH")?,
            prev: get("IDD_PREV")?,
        })
    }
}
struct Host {
    ids: Ids,
    buf: Box<[u8]>,
    len: usize,
    sel: (usize, usize),
    edit: Edit,
    next_enabled: bool,
    prev_enabled: bool,
    done: bool,
    alerts: u32,
    focus: bool,
    query: Vec<u8>,
    match_case: bool,
}
impl Host {
    fn new(ids: Ids, seed: &str) -> R<Self> {
        if seed.len() > CAP || !seed.is_ascii() || seed.as_bytes().contains(&0) {
            return Err("scratch fixture limit".into());
        }
        let mut buf = vec![0; CAP + PAD].into_boxed_slice();
        buf[..seed.len()].copy_from_slice(seed.as_bytes());
        Ok(Self {
            ids,
            buf,
            len: seed.len(),
            sel: (0, 0),
            edit: Edit {
                text: String::new(),
                limit: 159,
                selected_all: false,
                checked: false,
                enabled: true,
            },
            next_enabled: true,
            prev_enabled: true,
            done: false,
            alerts: 0,
            focus: false,
            query: vec![],
            match_case: false,
        })
    }
    fn line_starts(&self) -> Vec<usize> {
        let mut starts = vec![0];
        for (i, &b) in self.buf[..self.len].iter().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        starts
    }
    fn line_at(&self, i: usize) -> usize {
        self.buf[..i.min(self.len)]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
    }
    fn replace(&mut self, b: Option<u8>) {
        let (s, e) = self.sel;
        let mut start = s;
        let end = e;
        if b.is_none() && s == e && s > 0 {
            start -= 1;
        }
        let n = usize::from(b.is_some());
        let len = self.len - (end - start) + n;
        if len > CAP {
            return;
        }
        self.buf.copy_within(end..self.len, start + n);
        if let Some(b) = b {
            self.buf[start] = b;
        }
        self.buf[len..].fill(0);
        self.len = len;
        self.sel = (start + n, start + n);
    }
    fn enabled(&self, id: u16) -> bool {
        if id == 1 {
            self.next_enabled
        } else if id == self.ids.prev {
            self.prev_enabled
        } else {
            true
        }
    }
}
struct Session(Host);
impl Session {
    fn new(ids: Ids, seed: &str) -> R<Self> {
        Ok(Self(Host::new(ids, seed)?))
    }
    fn state(&self) -> &Host {
        &self.0
    }
    fn state_mut(&mut self) -> &mut Host {
        &mut self.0
    }
    fn dlg(&mut self, msg: u16, wp: u16, lp: i32) -> R<()> {
        if msg != 0x111 {
            return Err("unsupported Find event".into());
        }
        let h = self.state_mut();
        if wp == 2 {
            h.done = true;
            return Ok(());
        }
        if wp == h.ids.case {
            h.edit.checked = !h.edit.checked;
            return Ok(());
        }
        if wp == h.ids.search && lp == 0x3000000 {
            return self.change();
        }
        if wp == 1 || wp == h.ids.prev {
            let reverse = wp == h.ids.prev;
            if h.edit.text.is_empty() {
                return Ok(());
            }
            h.query = h.edit.text.as_bytes().to_vec();
            h.match_case = h.edit.checked;
            h.done = true;
            return self.repeat(reverse);
        }
        Ok(())
    }
    fn init_dialog(&mut self) -> R<()> {
        let h = self.state_mut();
        h.done = false;
        h.edit.text = String::from_utf8_lossy(&h.query).into_owned();
        h.edit.checked = h.match_case;
        h.edit.selected_all = true;
        self.change()
    }
    fn change(&mut self) -> R<()> {
        let h = self.state_mut();
        let enabled = !h.edit.text.is_empty();
        h.next_enabled = enabled;
        h.prev_enabled = enabled;
        Ok(())
    }
    fn repeat(&mut self, reverse: bool) -> R<()> {
        let h = self.state_mut();
        let key = &h.query;
        if key.is_empty() {
            return Ok(());
        }
        let mut candidates = h.buf[..h.len]
            .windows(key.len())
            .enumerate()
            .filter(|(i, w)| {
                (if reverse { *i < h.sel.0 } else { *i >= h.sel.1 })
                    && if h.match_case {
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
            h.sel = (i, i + key.len());
        } else {
            h.alerts += 1;
        }
        h.focus = true;
        Ok(())
    }
    fn report(&self) {
        let h = self.state();
        println!(
            "SYSEDIT_SELECTION {} {} alerts={}",
            h.sel.0, h.sel.1, h.alerts
        );
    }
}
fn proof(ids: Ids) -> R<()> {
    let mut s = Session::new(ids, "alpha BETA\nbeta alpha\nend")?;
    s.init_dialog()?;
    if s.state().next_enabled || s.state().prev_enabled {
        return Err("original empty-search buttons should be disabled".into());
    }
    s.state_mut().edit.text = "beta".into();
    s.change()?;
    if !s.state().next_enabled || !s.state().prev_enabled {
        return Err("original search change enable mismatch".into());
    }
    s.dlg(0x111, 1, 0)?;
    if s.state().sel != (6, 10) || !s.state().done {
        return Err("original first insensitive search mismatch".into());
    }
    s.repeat(false)?;
    if s.state().sel != (11, 15) {
        return Err("original next search mismatch".into());
    }
    s.repeat(true)?;
    if s.state().sel != (6, 10) {
        return Err("original reverse search mismatch".into());
    }
    s.init_dialog()?;
    s.dlg(0x111, ids.case, 0)?;
    if !s.state().edit.checked {
        return Err("original case toggle mismatch".into());
    }
    s.dlg(0x111, 1, 0)?;
    if s.state().sel != (11, 15) {
        return Err("original case-sensitive next mismatch".into());
    }
    s.repeat(false)?;
    if s.state().alerts != 1 || !s.state().focus {
        return Err("original not-found behavior mismatch".into());
    }
    s.init_dialog()?;
    s.state_mut().edit.text = "discard".into();
    s.change()?;
    s.dlg(0x111, 2, 0)?;
    if s.state().query != b"beta" {
        return Err("original cancel changed search query".into());
    }
    println!(
        "SYSEDIT_ORIGINAL_PROOF_OK forward/reverse/case, enable/disable, not-found and cancel"
    );
    Ok(())
}
fn find_dialog(src: &Path, parent: u32, s: &mut Session) -> R<()> {
    let defs = Defines::read(src.join("SYSEDIT.H"))?;
    let res = read_dialog(src.join("messages/usa/SYSEDIT.RC"), "IDD_FIND")?;
    validate_dialog(&res)?;
    let w = Window::new(&res.caption, (res.rect.w * 2, res.rect.h * 2), Some(parent))?;
    s.init_dialog()?;
    println!("SYSEDIT_FIND_OPEN");
    while !s.state().done {
        let h = s.state();
        draw_dialog(&w, &res, &defs, &h.edit, |id| h.enabled(id))?;
        match w.conn.wait_for_event()? {
            Event::KeyPress(e) => {
                let k = w.keysym(e.detail, e.state.contains(KeyButMask::SHIFT))?;
                if k == 0xff1b {
                    s.dlg(0x111, 2, 0)?;
                } else if k == 0xff0d && s.state().next_enabled {
                    s.dlg(0x111, 1, 0)?;
                } else if s
                    .state_mut()
                    .edit
                    .key(k, e.state.contains(KeyButMask::CONTROL))
                {
                    s.change()?;
                }
            }
            Event::ButtonPress(e) if e.detail == 1 => {
                if let Some(c) = res
                    .controls
                    .iter()
                    .find(|c| bounds(&c.rect).contains(e.event_x, e.event_y))
                {
                    if c.class.eq_ignore_ascii_case("edit") {
                        s.state_mut().edit.selected_all = false;
                    } else if !c.class.eq_ignore_ascii_case("static") {
                        let id = control_id(c, &defs)?;
                        if s.state().enabled(id) {
                            s.dlg(0x111, id, 0)?;
                        }
                    }
                }
            }
            Event::ClientMessage(e) if w.is_close(&e) => s.dlg(0x111, 2, 0)?,
            Event::DestroyNotify(e) if e.window == w.xid => {
                s.dlg(0x111, 2, 0)?;
                break;
            }
            _ => {}
        }
    }
    s.report();
    Ok(())
}
fn draw_main(w: &Window, menu: &State, s: &Session) -> R<()> {
    let h = s.state();
    w.clear()?;
    w.fill(
        Rect {
            x: 4,
            y: 30,
            w: w.w.saturating_sub(8),
            h: w.h.saturating_sub(55),
        },
        w.white,
    )?;
    let lines = h.line_starts();
    let selected_line = h.line_at(h.sel.0);
    let rows = w.h.saturating_sub(60) as usize / 18;
    let offset = selected_line.saturating_sub(rows.saturating_sub(1));
    let shown = w.w.saturating_sub(20) as usize / 6;
    for (row, &start) in lines.iter().skip(offset).take(rows).enumerate() {
        let end = h.buf[start..h.len]
            .iter()
            .position(|&b| b == b'\n')
            .map(|n| start + n)
            .unwrap_or(h.len);
        let end = end.min(start + shown);
        let y = 36 + row as i16 * 18;
        let (s, e) = h.sel;
        let sel_start = s.max(start).min(end);
        let sel_end = e.max(start).min(end);
        let text = |a, b| std::str::from_utf8(&h.buf[a..b]).unwrap_or("");
        w.text(10, y + 12, text(start, sel_start), w.ink, shown)?;
        if sel_end > sel_start {
            let x = 10 + 6 * (sel_start - start) as i16;
            let width = 6 * (sel_end - sel_start) as u16;
            w.fill(
                Rect {
                    x,
                    y,
                    w: width,
                    h: 16,
                },
                w.highlight,
            )?;
            w.text(x, y + 12, text(sel_start, sel_end), w.white, shown)?;
        }
        w.text(
            10 + 6 * (sel_end - start) as i16,
            y + 12,
            text(sel_end, end),
            w.ink,
            shown,
        )?;
    }
    w.text(
        8,
        w.h.saturating_sub(7) as i16,
        &format!(
            "Scratch buffer only | selection {}..{} | search alerts {}",
            h.sel.0, h.sel.1, h.alerts
        ),
        w.ink,
        90,
    )?;
    w.menu(menu)
}
fn gui(src: &Path, ids: Ids, smoke: bool) -> R<()> {
    let mut s = Session::new(ids, "alpha BETA\nbeta alpha\nend")?;
    let mut menu = State::new(read_menu(
        src.join("messages/usa/SYSEDIT.RC"),
        "IDMULTIPAD",
    )?);
    let mut w = Window::new("SysEdit - isolated scratch editor", (640, 360), None)?;
    loop {
        draw_main(&w, &menu, &s)?;
        if smoke {
            w.conn.get_geometry(w.xid)?.reply()?;
            println!("SYSEDIT_X11_SMOKE_OK");
            break;
        }
        match w.conn.wait_for_event()? {
            Event::ConfigureNotify(e) if e.window == w.xid => {
                w.w = e.width;
                w.h = e.height;
            }
            Event::ButtonPress(e) if e.detail == 1 => match menu.click(e.event_x, e.event_y) {
                Action::Command(c) => match c.as_str() {
                    "IDM_SEARCHFIND" => find_dialog(src, w.xid, &mut s)?,
                    "IDM_SEARCHNEXT" => {
                        s.repeat(false)?;
                        s.report();
                    }
                    "IDM_SEARCHPREV" => {
                        s.repeat(true)?;
                        s.report();
                    }
                    "IDM_EDITSELECT" => {
                        let len = s.state().len;
                        s.state_mut().sel = (0, len);
                    }
                    "IDM_FILESAVE" => {
                        println!("SYSEDIT_SCRATCH_SAVE_SKIPPED no system settings touched")
                    }
                    "IDM_FILEEXIT" => break,
                    _ => println!("SYSEDIT_UNPORTED_COMMAND {c}"),
                },
                _ => {}
            },
            Event::KeyPress(e) => {
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                let k = w.keysym(e.detail, e.state.contains(KeyButMask::SHIFT))?;
                match k {
                    0xff1b => {
                        if menu.is_open() {
                            menu.close();
                        } else {
                            break;
                        }
                    }
                    0xffc0 => {
                        s.repeat(false)?;
                        s.report();
                    } // F3
                    0xffc1 => {
                        s.repeat(true)?;
                        s.report();
                    } // F4
                    0xff08 => s.state_mut().replace(None),
                    0xff0d => s.state_mut().replace(Some(b'\n')),
                    0x61 if ctrl => {
                        let len = s.state().len;
                        s.state_mut().sel = (0, len);
                    }
                    0x20..=0x7e if !ctrl => s.state_mut().replace(Some(k as u8)),
                    _ => {}
                }
            }
            Event::ClientMessage(e) if w.is_close(&e) => break,
            Event::DestroyNotify(e) if e.window == w.xid => break,
            _ => {}
        }
    }
    Ok(())
}
pub fn run() -> R<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args.len() > 2 {
        return Err("usage: sysedit-native SOURCE [--proof|--smoke]".into());
    }
    let src = Path::new(&args[0]);
    let ids = Ids::load(src)?;
    proof(ids)?;
    match args.get(1).map(String::as_str) {
        Some("--proof") => Ok(()),
        Some("--smoke") => gui(src, ids, true),
        None => gui(src, ids, false),
        _ => Err("invalid argument".into()),
    }
}
