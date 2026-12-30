//! SysEdit local scratch-document host. No host system file reads/writes.
#[path = "packager_ui.rs"]
mod ui;
use std::{
    cell::RefCell,
    cmp::Ordering,
    ffi::{c_char, CStr},
    path::Path,
};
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
const FRAME: u16 = 2;
const EDIT: u16 = 1;
const DIALOG: u16 = 3;
const BUFFER: u16 = 4;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static hwndActiveEdit: u16 = EDIT;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static hwndFrame: u16 = FRAME;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static mut fCase: i16 = 0;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static mut fReverse: i16 = 0;
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static mut szSearch: [u8; 160] = [0; 160];
extern "C" {
    fn Search(s: *mut u8);
    fn FindDlgProc(h: u16, msg: u16, wp: u16, lp: i32) -> i16;
}
#[derive(Clone, Copy)]
struct Ids {
    case: u16,
    search: u16,
    prev: u16,
    error: u16,
}
impl Ids {
    fn load(src: &Path) -> R<Self> {
        let d = Defines::read(src.join("SYSEDIT.H"))?;
        let get = |n: &str| -> R<u16> { d.resolve(n).ok_or_else(|| format!("missing {n}").into()) };
        Ok(Self {
            case: get("IDD_CASE")?,
            search: get("IDD_SEARCH")?,
            prev: get("IDD_PREV")?,
            error: get("IDS_CANTFIND")?,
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
    invalid: bool,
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
            invalid: false,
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
    fn text(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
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
std::thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
fn host<T>(default: T, f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with(|v| match v.borrow_mut().as_mut() {
        Some(h) => f(h),
        None => default,
    })
}
#[no_mangle]
extern "C" fn SendMessage(hwnd: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    host(0, |h| {
        if hwnd != EDIT {
            h.invalid = true;
            return 0;
        }
        match msg {
            0xb0 => ((h.sel.1 as u32) << 16 | h.sel.0 as u32) as i32,
            0xbd => BUFFER as i32,
            0xc9 => h.line_at(wp as usize) as i32,
            0xbb => match h.line_starts().get(wp as usize) {
                Some(v) => *v as i32,
                None => {
                    h.invalid = true;
                    -1
                }
            },
            0xb1 => {
                let s = lp as u32 as u16 as usize;
                let e = ((lp as u32) >> 16) as usize;
                if s <= e && e <= h.len {
                    h.sel = (s, e);
                    1
                } else {
                    h.invalid = true;
                    0
                }
            }
            _ => {
                h.invalid = true;
                0
            }
        }
    })
}
#[no_mangle]
extern "C" fn LocalLock(h: u16) -> *mut u8 {
    host(std::ptr::null_mut(), |s| {
        if h == BUFFER {
            s.buf.as_mut_ptr()
        } else {
            s.invalid = true;
            std::ptr::null_mut()
        }
    })
}
#[no_mangle]
extern "C" fn LocalUnlock(h: u16) -> i32 {
    host(0, |s| {
        if h != BUFFER {
            s.invalid = true;
        }
        0
    })
}
#[no_mangle]
extern "C" fn MPError(hwnd: u16, style: u16, id: u16, _: *const c_char) {
    host((), |s| {
        if hwnd == FRAME && style == 0x30 && id == s.ids.error {
            s.alerts += 1;
        } else {
            s.invalid = true;
        }
    })
}
#[no_mangle]
extern "C" fn PostMessage(hwnd: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    host(0, |s| {
        if hwnd == FRAME && msg == 7 && wp == 0 && lp == 0 {
            s.focus = true;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn CheckDlgButton(hwnd: u16, id: u16, value: u16) -> i32 {
    host(0, |s| {
        if hwnd == DIALOG && id == s.ids.case {
            s.edit.checked = value != 0;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn SetDlgItemText(hwnd: u16, id: u16, p: *const c_char) -> i32 {
    host(0, |s| {
        if hwnd == DIALOG
            && id == s.ids.search
            && p.cast::<u8>() == std::ptr::addr_of!(szSearch).cast()
        {
            s.edit.text = CStr::from_ptr(p).to_string_lossy().into_owned();
            s.edit.selected_all = true;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn GetDlgItem(hwnd: u16, id: u16) -> u16 {
    host(0, |s| {
        if hwnd == DIALOG && (id == 1 || id == s.ids.prev) {
            id
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn EnableWindow(id: u16, enable: i16) -> i32 {
    host(0, |s| {
        if id == 1 {
            s.next_enabled = enable != 0;
            1
        } else if id == s.ids.prev {
            s.prev_enabled = enable != 0;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn SendDlgItemMessage(hwnd: u16, id: u16, msg: u16, wp: u16, lp: i32) -> i32 {
    host(0, |s| {
        if hwnd == DIALOG && id == s.ids.search && msg == 0xe && wp == 0 && lp == 0 {
            s.edit.text.len() as i32
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
extern "C" fn IsDlgButtonChecked(hwnd: u16, id: u16) -> u16 {
    host(0, |s| {
        if hwnd == DIALOG && id == s.ids.case {
            u16::from(s.edit.checked)
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn GetDlgItemText(hwnd: u16, id: u16, p: *mut u8, max: i32) -> u16 {
    host(0, |s| {
        if hwnd != DIALOG
            || id != s.ids.search
            || p != std::ptr::addr_of_mut!(szSearch).cast()
            || !(1..=160).contains(&max)
        {
            s.invalid = true;
            return 0;
        }
        let n = s.edit.text.len().min(max as usize - 1);
        std::ptr::write_bytes(p, 0, 160);
        std::ptr::copy_nonoverlapping(s.edit.text.as_ptr(), p, n);
        n as u16
    })
}
#[no_mangle]
extern "C" fn EndDialog(hwnd: u16, result: i32) -> i16 {
    host(0, |s| {
        if hwnd == DIALOG && result == 0 {
            s.done = true;
            1
        } else {
            s.invalid = true;
            0
        }
    })
}
#[no_mangle]
unsafe extern "C" fn lstrlen(p: *const c_char) -> i32 {
    CStr::from_ptr(p).to_bytes().len() as i32
}
fn order(o: Ordering) -> i32 {
    match o {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}
#[no_mangle]
unsafe extern "C" fn lstrcmp(a: *const c_char, b: *const c_char) -> i32 {
    order(
        CStr::from_ptr(a)
            .to_bytes()
            .cmp(CStr::from_ptr(b).to_bytes()),
    )
}
#[no_mangle]
unsafe extern "C" fn lstrcmpi(a: *const c_char, b: *const c_char) -> i32 {
    order(
        CStr::from_ptr(a)
            .to_bytes()
            .iter()
            .map(u8::to_ascii_uppercase)
            .cmp(
                CStr::from_ptr(b)
                    .to_bytes()
                    .iter()
                    .map(u8::to_ascii_uppercase),
            ),
    )
}
// Host replacement for original segmented x86 assembly ReverseScan. C shared
// search routines above are independently compiled and use flat bounded memory.
#[no_mangle]
unsafe extern "C" fn ReverseScan(last: *mut u8, count: u16, needle: u8) -> *mut u8 {
    host(std::ptr::null_mut(), |s| {
        let start = s.buf.as_ptr() as usize;
        let end = start + s.len;
        let p = last as usize;
        if count == 0 {
            return std::ptr::null_mut();
        }
        if p < start || p >= end || count as usize > p - start + 1 {
            s.invalid = true;
            return std::ptr::null_mut();
        }
        for i in 0..count as usize {
            if *last.sub(i) == needle {
                return last.sub(i);
            }
        }
        std::ptr::null_mut()
    })
}
struct Session(Option<Host>);
impl Session {
    fn new(ids: Ids, seed: &str) -> R<Self> {
        unsafe {
            fCase = 0;
            fReverse = 0;
            std::ptr::write_bytes(std::ptr::addr_of_mut!(szSearch).cast::<u8>(), 0, 160);
        }
        Ok(Self(Some(Host::new(ids, seed)?)))
    }
    fn state(&self) -> &Host {
        self.0.as_ref().unwrap()
    }
    fn state_mut(&mut self) -> &mut Host {
        self.0.as_mut().unwrap()
    }
    fn invoke(&mut self, call: impl FnOnce()) -> R<()> {
        HOST.with(|b| {
            if b.borrow().is_some() {
                return Err("SysEdit host reentrant call".into());
            }
            *b.borrow_mut() = self.0.take();
            call();
            self.0 = b.borrow_mut().take();
            if self.state().invalid {
                return Err("unexpected SysEdit callback".into());
            }
            if self.state().buf[self.state().len..].iter().any(|&x| x != 0) {
                return Err("scratch padding corrupted".into());
            }
            Ok(())
        })
    }
    fn dlg(&mut self, msg: u16, wp: u16, lp: i32) -> R<()> {
        self.invoke(|| unsafe {
            FindDlgProc(DIALOG, msg, wp, lp);
        })
    }
    fn init_dialog(&mut self) -> R<()> {
        let h = self.state_mut();
        h.done = false;
        h.next_enabled = true;
        h.prev_enabled = true;
        self.dlg(0x110, 0, 0)
    }
    fn change(&mut self) -> R<()> {
        let id = self.state().ids.search;
        self.dlg(0x111, id, 0x3000000)
    }
    fn repeat(&mut self, reverse: bool) -> R<()> {
        self.invoke(|| unsafe {
            fReverse = i16::from(reverse);
            Search(std::ptr::addr_of_mut!(szSearch).cast());
        })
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
    if unsafe { CStr::from_ptr(std::ptr::addr_of!(szSearch).cast()) }.to_bytes() != b"beta" {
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
